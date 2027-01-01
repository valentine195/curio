use crate::models::{
    FacetBucket, IngestionRunRow, MakerDto, MediaDto, MediaLookupRow, ObjectDetail, ObjectSummary,
    SearchFacets, SearchResponse, SourceIngestionStatus, SuggestItem, TagDto,
};
use base64::Engine;
use curio_core::{format_attribution, CanonicalMaker, LicenseType};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, QueryBuilder, Row};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub sources: Vec<String>,
    pub object_type: Option<String>,
    pub license: Option<String>,
    pub public_domain: Option<bool>,
    pub has_3d: Option<bool>,
    pub year_min: Option<i32>,
    pub year_max: Option<i32>,
    pub maker: Option<String>,
    pub tag: Option<String>,
    pub color: Option<String>,
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: i64,
    /// Optional 384-dim pgvector literal (`[0.12,...]`) for hybrid semantic search.
    pub query_embedding: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OffsetCursor {
    offset: i64,
}

fn encode_cursor(offset: i64) -> String {
    let json = serde_json::to_vec(&OffsetCursor { offset }).unwrap();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
}

fn decode_cursor(cursor: &str) -> i64 {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(cursor)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<OffsetCursor>(&bytes).ok())
        .map(|c| c.offset.max(0))
        .unwrap_or(0)
}

fn apply_filters<'a>(qb: &mut QueryBuilder<'a, Postgres>, query: &'a SearchQuery) {
    qb.push(" WHERE o.is_archived = false");

    if let Some(ref q) = query.q {
        let trimmed = q.trim();
        if !trimmed.is_empty() {
            qb.push(" AND (o.search_vector @@ websearch_to_tsquery('english', ");
            qb.push_bind(trimmed);
            qb.push(") OR o.title ILIKE ");
            qb.push_bind(format!("%{trimmed}%"));
            if trimmed.chars().count() >= 3 {
                qb.push(" OR o.title % ");
                qb.push_bind(trimmed);
                qb.push(" OR word_similarity(");
                qb.push_bind(trimmed);
                qb.push(", o.title) >= 0.42");
                qb.push(" OR EXISTS (SELECT 1 FROM object_makers m WHERE m.object_id = o.id AND (m.name % ");
                qb.push_bind(trimmed);
                qb.push(" OR word_similarity(");
                qb.push_bind(trimmed);
                qb.push(", m.name) >= 0.45))");
            }
            if let Some(ref emb) = query.query_embedding {
                qb.push(" OR (o.embedding IS NOT NULL AND (o.embedding <=> ");
                qb.push_bind(emb);
                qb.push("::vector) <= 0.34)");
            }
            qb.push(")");
        }
    }

    if !query.sources.is_empty() {
        qb.push(" AND o.source_id = ANY(");
        qb.push_bind(&query.sources);
        qb.push(")");
    }

    if let Some(ref ot) = query.object_type {
        let trimmed = ot.trim();
        if !trimmed.is_empty() {
            qb.push(" AND lower(o.object_type) = lower(");
            qb.push_bind(trimmed);
            qb.push(")");
        }
    }

    if let Some(ref color) = query.color {
        let trimmed = color.trim();
        if !trimmed.is_empty() {
            qb.push(" AND o.color_family = lower(");
            qb.push_bind(trimmed);
            qb.push(")");
        }
    }

    if let Some(ref lic) = query.license
        && let Some(parsed) = LicenseType::parse_str(lic)
    {
        qb.push(" AND o.license = ");
        qb.push_bind(parsed.as_str());
        qb.push("::license_type");
    }

    if let Some(pd) = query.public_domain {
        qb.push(" AND o.is_public_domain = ");
        qb.push_bind(pd);
    }

    if let Some(has_3d) = query.has_3d {
        qb.push(" AND o.has_3d_model = ");
        qb.push_bind(has_3d);
    }

    if let Some(ymin) = query.year_min {
        qb.push(" AND COALESCE(o.year_end, o.year_start) >= ");
        qb.push_bind(ymin);
    }

    if let Some(ymax) = query.year_max {
        qb.push(" AND COALESCE(o.year_start, o.year_end) <= ");
        qb.push_bind(ymax);
    }

    if let Some(ref maker) = query.maker {
        let trimmed = maker.trim();
        if !trimmed.is_empty() {
            qb.push(" AND EXISTS (SELECT 1 FROM object_makers m WHERE m.object_id = o.id AND m.name ILIKE ");
            qb.push_bind(format!("%{trimmed}%"));
            qb.push(")");
        }
    }

    if let Some(ref tag) = query.tag {
        let trimmed = tag.trim().to_ascii_lowercase();
        if !trimmed.is_empty() {
            qb.push(" AND EXISTS (SELECT 1 FROM object_tags t WHERE t.object_id = o.id AND t.tag = ");
            qb.push_bind(trimmed);
            qb.push(")");
        }
    }
}

pub async fn search_objects(
    pool: &PgPool,
    query: &SearchQuery,
) -> Result<SearchResponse, sqlx::Error> {
    let limit = query.limit.clamp(1, 100);
    let offset = query.cursor.as_deref().map(decode_cursor).unwrap_or(0);
    let has_q = query.q.as_deref().is_some_and(|s| !s.trim().is_empty());

    let sort_mode = query
        .sort
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(if has_q { "relevance" } else { "discovery" });

    let mut qb = QueryBuilder::<Postgres>::new(
        r#"
        SELECT
            o.id,
            o.source_id,
            s.display_name AS source_name,
            o.external_id,
            o.title,
            o.object_type,
            o.display_date,
            o.year_start,
            o.year_end,
            o.license::text AS license,
            o.is_public_domain,
            o.has_primary_image,
            o.has_3d_model,
            o.quality_score,
            (
                SELECT m.name
                FROM object_makers m
                WHERE m.object_id = o.id
                ORDER BY m.position ASC
                LIMIT 1
            ) AS primary_maker,
            pm.id AS primary_media_id,
            pm.alt_text AS primary_alt_text
        FROM objects o
        JOIN sources s ON s.id = o.source_id
        LEFT JOIN LATERAL (
            SELECT id, alt_text
            FROM object_media
            WHERE object_id = o.id
              AND kind IN ('iiif', 'direct_image')
              AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC
            LIMIT 1
        ) pm ON true
        "#,
    );

    apply_filters(&mut qb, query);

    match sort_mode {
        "relevance" if has_q => {
            let q_trimmed = query.q.as_deref().unwrap_or("").trim();
            qb.push(" ORDER BY (CASE WHEN o.search_vector @@ websearch_to_tsquery('english', ");
            qb.push_bind(q_trimmed);
            qb.push(") THEN 1.6 ELSE 0.0 END + ts_rank_cd(o.search_vector, websearch_to_tsquery('english', ");
            qb.push_bind(q_trimmed);
            qb.push(")) + word_similarity(");
            qb.push_bind(q_trimmed);
            qb.push(", o.title)");
            if let Some(ref emb) = query.query_embedding {
                qb.push(" + CASE WHEN o.embedding IS NOT NULL THEN GREATEST(0.0, 1.0 - (o.embedding <=> ");
                qb.push_bind(emb);
                qb.push("::vector)) * 2.4 ELSE 0.0 END");
            }
            qb.push(" + CASE WHEN o.has_primary_image THEN 0.35 ELSE 0.0 END");
            qb.push(") DESC, o.has_primary_image DESC, o.quality_score DESC, o.id ASC");
        }
        "date_asc" => {
            qb.push(" ORDER BY o.has_primary_image DESC, o.year_start ASC NULLS LAST, o.quality_score DESC, o.id ASC");
        }
        "date_desc" => {
            qb.push(" ORDER BY o.has_primary_image DESC, o.year_start DESC NULLS LAST, o.quality_score DESC, o.id ASC");
        }
        "newest" => {
            qb.push(" ORDER BY o.has_primary_image DESC, o.created_at DESC, o.id ASC");
        }
        _ => {
            // Default discovery sort: imaged objects first, interleaved across all museums
            // in daily-rotated round-robin order using tiered quality + daily deterministic shuffle.
            qb.push(
                " ORDER BY o.has_primary_image DESC, \
                 ROW_NUMBER() OVER (\
                   PARTITION BY o.source_id \
                   ORDER BY o.has_primary_image DESC, (o.quality_score >= 75) DESC, md5(o.id::text || current_date::text) ASC, o.id ASC\
                 ) ASC, \
                 md5(o.source_id || current_date::text) ASC, \
                 o.id ASC",
            );
        }
    }

    qb.push(" LIMIT ");
    qb.push_bind(limit + 1);
    qb.push(" OFFSET ");
    qb.push_bind(offset);

    let rows = qb.build().fetch_all(pool).await?;
    let has_more = rows.len() as i64 > limit;
    let items: Vec<ObjectSummary> = rows
        .into_iter()
        .take(limit as usize)
        .map(|row| {
            let primary_media_id: Option<Uuid> = row.get("primary_media_id");
            let primary_image_url =
                primary_media_id.map(|mid| format!("/media/{mid}?w=400&fmt=webp"));
            ObjectSummary {
                id: row.get("id"),
                source_id: row.get("source_id"),
                source_name: row.get("source_name"),
                external_id: row.get("external_id"),
                title: row.get("title"),
                object_type: row.get("object_type"),
                display_date: row.get("display_date"),
                year_start: row.get("year_start"),
                year_end: row.get("year_end"),
                license: row.get("license"),
                is_public_domain: row.get("is_public_domain"),
                has_primary_image: row.get("has_primary_image"),
                has_3d_model: row.get("has_3d_model"),
                quality_score: row.get("quality_score"),
                primary_maker: row.get("primary_maker"),
                primary_media_id,
                primary_image_url,
                primary_alt_text: row.get("primary_alt_text"),
            }
        })
        .collect();

    let next_cursor = if has_more {
        Some(encode_cursor(offset + limit))
    } else {
        None
    };

    let facets = compute_facets(pool, query).await?;

    Ok(SearchResponse {
        items,
        next_cursor,
        facets,
    })
}

async fn compute_facets(pool: &PgPool, query: &SearchQuery) -> Result<SearchFacets, sqlx::Error> {
    // Sources facet
    let mut qb_src = QueryBuilder::<Postgres>::new(
        "SELECT o.source_id AS value, s.display_name AS label, COUNT(*)::bigint AS count FROM objects o JOIN sources s ON s.id = o.source_id",
    );
    apply_filters(&mut qb_src, query);
    qb_src.push(" GROUP BY o.source_id, s.display_name ORDER BY count DESC, o.source_id ASC");
    let sources = qb_src
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| FacetBucket {
            value: r.get("value"),
            label: Some(r.get("label")),
            count: r.get("count"),
        })
        .collect();

    // Object types facet (top 20)
    let mut qb_types = QueryBuilder::<Postgres>::new(
        "SELECT o.object_type AS value, COUNT(*)::bigint AS count FROM objects o",
    );
    apply_filters(&mut qb_types, query);
    qb_types.push(" AND o.object_type IS NOT NULL GROUP BY o.object_type ORDER BY count DESC, o.object_type ASC LIMIT 20");
    let object_types = qb_types
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| FacetBucket {
            value: r.get("value"),
            label: None,
            count: r.get("count"),
        })
        .collect();

    // Licenses facet
    let mut qb_lic = QueryBuilder::<Postgres>::new(
        "SELECT o.license::text AS value, COUNT(*)::bigint AS count FROM objects o",
    );
    apply_filters(&mut qb_lic, query);
    qb_lic.push(" GROUP BY o.license ORDER BY count DESC");
    let licenses = qb_lic
        .build()
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| {
            let val: String = r.get("value");
            let label = LicenseType::parse_str(&val).map(|l| l.display_label().to_string());
            FacetBucket {
                value: val,
                label,
                count: r.get("count"),
            }
        })
        .collect();

    // 3D count
    let mut qb_3d =
        QueryBuilder::<Postgres>::new("SELECT COUNT(*)::bigint AS count FROM objects o");
    apply_filters(&mut qb_3d, query);
    qb_3d.push(" AND o.has_3d_model = true");
    let has_3d_count: i64 = qb_3d.build_query_scalar().fetch_one(pool).await?;

    Ok(SearchFacets {
        sources,
        object_types,
        licenses,
        has_3d_count,
    })
}

#[derive(Debug, Clone)]
pub enum ObjectLookupResult {
    Found(Box<ObjectDetail>),
    LegacyRedirect { canonical_id: Uuid },
}

pub async fn get_object_by_id_or_external(
    pool: &PgPool,
    id_or_external: &str,
) -> Result<Option<ObjectLookupResult>, sqlx::Error> {
    if let Ok(uuid) = Uuid::parse_str(id_or_external) {
        if let Some(detail) = fetch_object_detail_by_uuid(pool, uuid).await? {
            return Ok(Some(ObjectLookupResult::Found(Box::new(detail))));
        }
        return Ok(None);
    }

    // Legacy external_id lookup (e.g. Smithsonian EDAN IDs like `ld1-...`)
    let canonical_id: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id
        FROM objects
        WHERE external_id = $1 AND is_archived = false
        LIMIT 1
        "#,
    )
    .bind(id_or_external)
    .fetch_optional(pool)
    .await?;

    Ok(canonical_id.map(|id| ObjectLookupResult::LegacyRedirect { canonical_id: id }))
}

pub async fn fetch_object_detail_by_uuid(
    pool: &PgPool,
    id: Uuid,
) -> Result<Option<ObjectDetail>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT
            o.id, o.source_id, s.display_name AS source_name, o.external_id,
            o.source_url, o.title, o.object_type, o.display_date,
            o.year_start, o.year_end, o.summary, o.medium, o.dimensions_display,
            o.license::text AS license, o.is_public_domain,
            o.has_primary_image, o.has_3d_model, o.quality_score,
            o.dominant_hex, o.color_family, o.attributes
        FROM objects o
        JOIN sources s ON s.id = o.source_id
        WHERE o.id = $1 AND o.is_archived = false
        "#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let makers: Vec<MakerDto> = sqlx::query(
        r#"
        SELECT id, name, sort_name, role, qualifier, position
        FROM object_makers
        WHERE object_id = $1
        ORDER BY position ASC, name ASC
        "#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| MakerDto {
        id: r.get("id"),
        name: r.get("name"),
        sort_name: r.get("sort_name"),
        role: r.get("role"),
        qualifier: r.get("qualifier"),
        position: r.get("position"),
    })
    .collect();

    let media: Vec<MediaDto> = sqlx::query(
        r#"
        SELECT id, kind::text AS kind, url, iiif_base_url, alt_text,
               width, height, license::text AS license, is_primary, position, status::text AS status
        FROM object_media
        WHERE object_id = $1
        ORDER BY is_primary DESC, position ASC
        "#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| {
        let mid: Uuid = r.get("id");
        let kind: String = r.get("kind");
        let is_img = kind == "iiif" || kind == "direct_image";
        MediaDto {
            id: mid,
            kind,
            url: r.get("url"),
            proxy_url: is_img.then(|| format!("/media/{mid}?w=800&fmt=webp")),
            proxy_url_400: is_img.then(|| format!("/media/{mid}?w=400&fmt=webp")),
            proxy_url_800: is_img.then(|| format!("/media/{mid}?w=800&fmt=webp")),
            proxy_url_1600: is_img.then(|| format!("/media/{mid}?w=1600&fmt=webp")),
            iiif_base_url: r.get("iiif_base_url"),
            alt_text: r.get("alt_text"),
            width: r.get("width"),
            height: r.get("height"),
            license: r.get("license"),
            is_primary: r.get("is_primary"),
            position: r.get("position"),
            status: r.get("status"),
        }
    })
    .collect();

    let tags: Vec<TagDto> = sqlx::query(
        r#"
        SELECT tag, vocabulary
        FROM object_tags
        WHERE object_id = $1
        ORDER BY tag ASC
        "#,
    )
    .bind(id)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| TagDto {
        tag: r.get("tag"),
        vocabulary: r.get("vocabulary"),
    })
    .collect();

    let title: String = row.get("title");
    let display_date: Option<String> = row.get("display_date");
    let source_name: String = row.get("source_name");
    let source_url: String = row.get("source_url");
    let license_str: String = row.get("license");
    let license_enum = LicenseType::parse_str(&license_str).unwrap_or(LicenseType::Unknown);

    let canonical_makers: Vec<CanonicalMaker> = makers
        .iter()
        .map(|m| CanonicalMaker {
            name: m.name.clone(),
            sort_name: m.sort_name.clone(),
            role: m.role.clone(),
            qualifier: m.qualifier.clone(),
            position: m.position,
        })
        .collect();

    let attribution_text = format_attribution(
        &title,
        &canonical_makers,
        display_date.as_deref(),
        &source_name,
        license_enum,
        &source_url,
    );

    Ok(Some(ObjectDetail {
        id: row.get("id"),
        source_id: row.get("source_id"),
        source_name,
        external_id: row.get("external_id"),
        source_url,
        title,
        object_type: row.get("object_type"),
        display_date,
        year_start: row.get("year_start"),
        year_end: row.get("year_end"),
        summary: row.get("summary"),
        medium: row.get("medium"),
        dimensions_display: row.get("dimensions_display"),
        license: license_str,
        is_public_domain: row.get("is_public_domain"),
        has_primary_image: row.get("has_primary_image"),
        has_3d_model: row.get("has_3d_model"),
        quality_score: row.get("quality_score"),
        dominant_hex: row.get("dominant_hex"),
        color_family: row.get("color_family"),
        attributes: row.get("attributes"),
        makers,
        media,
        tags,
        attribution_text,
    }))
}

pub async fn suggest(pool: &PgPool, q: &str, limit: i64) -> Result<Vec<SuggestItem>, sqlx::Error> {
    let trimmed = q.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = format!("%{trimmed}%");
    let rows = sqlx::query(
        r#"
        (
            SELECT 'maker' AS kind, name AS text, similarity(name, $1) AS score
            FROM object_makers
            WHERE name ILIKE $2 OR name % $1
            GROUP BY name
            ORDER BY score DESC, name ASC
            LIMIT $3
        )
        UNION ALL
        (
            SELECT 'title' AS kind, title AS text, similarity(title, $1) AS score
            FROM objects
            WHERE is_archived = false AND (title ILIKE $2 OR title % $1)
            ORDER BY score DESC, quality_score DESC
            LIMIT $3
        )
        UNION ALL
        (
            SELECT 'tag' AS kind, tag AS text, similarity(tag, $1) AS score
            FROM object_tags
            WHERE tag ILIKE $2 OR tag % $1
            GROUP BY tag
            ORDER BY score DESC, tag ASC
            LIMIT $3
        )
        ORDER BY score DESC
        LIMIT $3
        "#,
    )
    .bind(trimmed)
    .bind(pattern)
    .bind(limit.clamp(1, 20))
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| SuggestItem {
            kind: r.get("kind"),
            text: r.get("text"),
        })
        .collect())
}

pub async fn get_media_for_proxy(
    pool: &PgPool,
    media_id: Uuid,
) -> Result<Option<MediaLookupRow>, sqlx::Error> {
    sqlx::query_as::<_, MediaLookupRow>(
        r#"
        SELECT
            m.id,
            m.object_id,
            o.source_id,
            m.kind::text AS kind,
            m.url,
            m.iiif_base_url,
            m.status::text AS status,
            s.allowed_media_hosts
        FROM object_media m
        JOIN objects o ON o.id = m.object_id
        JOIN sources s ON s.id = o.source_id
        WHERE m.id = $1
        "#,
    )
    .bind(media_id)
    .fetch_optional(pool)
    .await
}

pub async fn get_ingestion_status(
    pool: &PgPool,
) -> Result<Vec<SourceIngestionStatus>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            s.id AS source_id,
            s.display_name,
            s.enabled,
            COALESCE(oc.object_count, 0)::bigint AS object_count,
            COALESCE(oc.archived_count, 0)::bigint AS archived_count,
            COALESCE(oc.with_image_count, 0)::bigint AS with_image_count,
            COALESCE(oc.with_3d_count, 0)::bigint AS with_3d_count,
            COALESCE(mc.total_media_count, 0)::bigint AS total_media_count,
            COALESCE(mc.broken_media_count, 0)::bigint AS broken_media_count
        FROM sources s
        LEFT JOIN (
            SELECT
                source_id,
                COUNT(*) FILTER (WHERE NOT is_archived) AS object_count,
                COUNT(*) FILTER (WHERE is_archived) AS archived_count,
                COUNT(*) FILTER (WHERE NOT is_archived AND has_primary_image) AS with_image_count,
                COUNT(*) FILTER (WHERE NOT is_archived AND has_3d_model) AS with_3d_count
            FROM objects
            GROUP BY source_id
        ) oc ON oc.source_id = s.id
        LEFT JOIN (
            SELECT
                o.source_id,
                COUNT(m.id) AS total_media_count,
                COUNT(m.id) FILTER (WHERE m.status = 'broken') AS broken_media_count
            FROM objects o
            JOIN object_media m ON m.object_id = o.id
            WHERE NOT o.is_archived
            GROUP BY o.source_id
        ) mc ON mc.source_id = s.id
        ORDER BY s.id ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut result = Vec::with_capacity(rows.len());
    for r in rows {
        let source_id: String = r.get("source_id");
        let total_media_count: i64 = r.get("total_media_count");
        let broken_media_count: i64 = r.get("broken_media_count");
        let broken_media_pct = if total_media_count > 0 {
            (broken_media_count as f64 / total_media_count as f64) * 100.0
        } else {
            0.0
        };

        let latest_run = sqlx::query_as::<_, IngestionRunRow>(
            r#"
            SELECT
                id, source_id, mode::text AS mode, status, started_at, finished_at,
                cursor_state, fetched_count, inserted_count, updated_count,
                unchanged_count, failed_count, archived_count, error_summary
            FROM ingestion_runs
            WHERE source_id = $1
            ORDER BY started_at DESC
            LIMIT 1
            "#,
        )
        .bind(&source_id)
        .fetch_optional(pool)
        .await?;

        result.push(SourceIngestionStatus {
            source_id,
            display_name: r.get("display_name"),
            enabled: r.get("enabled"),
            object_count: r.get("object_count"),
            archived_count: r.get("archived_count"),
            with_image_count: r.get("with_image_count"),
            with_3d_count: r.get("with_3d_count"),
            total_media_count,
            broken_media_count,
            broken_media_pct,
            latest_run,
        });
    }

    Ok(result)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatedScope {
    SameMuseum,
    OtherMuseums,
    All,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupedRelatedObjects {
    pub same_museum: Vec<ObjectSummary>,
    pub other_museums: Vec<ObjectSummary>,
}

/// Finds visually/semantically related works using pgvector cosine similarity (`<=>`).
/// Applies a maximum cosine distance threshold so unrelated objects are not returned
/// just to pad out the result count.
pub async fn find_related_objects_scoped(
    pool: &PgPool,
    object_id: Uuid,
    limit: i64,
    scope: RelatedScope,
    max_distance: f64,
) -> Result<Vec<ObjectSummary>, sqlx::Error> {
    let limit = limit.clamp(1, 24);
    let same_only = scope == RelatedScope::SameMuseum;
    let other_only = scope == RelatedScope::OtherMuseums;
    let max_per_source: i64 = if other_only { 2 } else { limit };

    let rows = sqlx::query(
        r#"
        WITH target AS (
            SELECT id, source_id, embedding
            FROM objects
            WHERE id = $1 AND is_archived = false AND embedding IS NOT NULL
        ),
        ranked AS (
            SELECT
                o.id,
                o.source_id,
                s.display_name AS source_name,
                o.external_id,
                o.title,
                o.object_type,
                o.display_date,
                o.year_start,
                o.year_end,
                o.license::text AS license,
                o.is_public_domain,
                o.has_primary_image,
                o.has_3d_model,
                o.quality_score,
                (
                    SELECT m.name
                    FROM object_makers m
                    WHERE m.object_id = o.id
                    ORDER BY m.position ASC
                    LIMIT 1
                ) AS primary_maker,
                pm.id AS primary_media_id,
                pm.alt_text AS primary_alt_text,
                (o.embedding <=> target.embedding) AS dist,
                ROW_NUMBER() OVER (
                    PARTITION BY o.source_id
                    ORDER BY (o.embedding <=> target.embedding) ASC, o.quality_score DESC
                ) AS rn_in_source
            FROM objects o
            JOIN target ON true
            JOIN sources s ON s.id = o.source_id
            LEFT JOIN LATERAL (
                SELECT id, alt_text
                FROM object_media
                WHERE object_id = o.id
                  AND kind IN ('iiif', 'direct_image')
                  AND status <> 'broken'
                ORDER BY is_primary DESC, position ASC
                LIMIT 1
            ) pm ON true
            WHERE o.is_archived = false
              AND o.id <> target.id
              AND o.embedding IS NOT NULL
              AND o.has_primary_image = true
              AND (o.embedding <=> target.embedding) <= $5
              AND (NOT $3::bool OR o.source_id = target.source_id)
              AND (NOT $4::bool OR o.source_id <> target.source_id)
        )
        SELECT
            id, source_id, source_name, external_id, title, object_type,
            display_date, year_start, year_end, license, is_public_domain,
            has_primary_image, has_3d_model, quality_score, primary_maker,
            primary_media_id, primary_alt_text
        FROM ranked
        WHERE rn_in_source <= $6
        ORDER BY dist ASC, quality_score DESC
        LIMIT $2
        "#,
    )
    .bind(object_id)
    .bind(limit)
    .bind(same_only)
    .bind(other_only)
    .bind(max_distance)
    .bind(max_per_source)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let primary_media_id: Option<Uuid> = row.get("primary_media_id");
            let primary_image_url =
                primary_media_id.map(|mid| format!("/media/{mid}?w=400&fmt=webp"));
            ObjectSummary {
                id: row.get("id"),
                source_id: row.get("source_id"),
                source_name: row.get("source_name"),
                external_id: row.get("external_id"),
                title: row.get("title"),
                object_type: row.get("object_type"),
                display_date: row.get("display_date"),
                year_start: row.get("year_start"),
                year_end: row.get("year_end"),
                license: row.get("license"),
                is_public_domain: row.get("is_public_domain"),
                has_primary_image: row.get("has_primary_image"),
                has_3d_model: row.get("has_3d_model"),
                quality_score: row.get("quality_score"),
                primary_maker: row.get("primary_maker"),
                primary_media_id,
                primary_image_url,
                primary_alt_text: row.get("primary_alt_text"),
            }
        })
        .collect())
}

/// Fetches both same-museum and cross-museum related works in parallel, applying
/// stricter similarity cutoffs to cross-museum results so unrelated collections
/// don't pad out the grid.
pub async fn find_related_grouped(
    pool: &PgPool,
    object_id: Uuid,
    same_limit: i64,
    other_limit: i64,
) -> Result<GroupedRelatedObjects, sqlx::Error> {
    let same_museum =
        find_related_objects_scoped(pool, object_id, same_limit, RelatedScope::SameMuseum, 0.42)
            .await?;
    let other_museums = find_related_objects_scoped(
        pool,
        object_id,
        other_limit,
        RelatedScope::OtherMuseums,
        0.36,
    )
    .await?;
    Ok(GroupedRelatedObjects {
        same_museum,
        other_museums,
    })
}

/// Legacy single-list related objects helper.
pub async fn find_related_objects(
    pool: &PgPool,
    object_id: Uuid,
    limit: i64,
    cross_museum: bool,
) -> Result<Vec<ObjectSummary>, sqlx::Error> {
    let (scope, max_dist) = if cross_museum {
        (RelatedScope::OtherMuseums, 0.36)
    } else {
        (RelatedScope::All, 0.42)
    };
    find_related_objects_scoped(pool, object_id, limit, scope, max_dist).await
}
