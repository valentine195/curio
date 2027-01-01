use crate::models::ObjectSummary;
use chrono::{Datelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, QueryBuilder, Row};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct ExhibitionDefinition {
    pub slug: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub curatorial_note: &'static str,
    pub seed_query: &'static str,
    pub fallback_terms: &'static [&'static str],
    pub year_min: Option<i32>,
    pub year_max: Option<i32>,
    pub has_3d_only: bool,
}

pub const CURATED_EXHIBITIONS: &[ExhibitionDefinition] = &[
    ExhibitionDefinition {
        slug: "flight-and-orbit",
        title: "Flight & Orbit",
        subtitle: "Aircraft, rocketry, and the instruments of human flight",
        curatorial_note: "From early fabric-and-wood gliders to orbital capsules, flight reshaped both engineering and visual culture. These works bring together airframes, flight gear, and aviation imagery across aerospace and design collections.",
        seed_query: "aircraft airplane spacecraft rocket aviation flight wing glider space capsule",
        fallback_terms: &["aircraft", "airplane", "spacecraft", "rocket", "aviation", "balloon", "glider", "flight"],
        year_min: Some(1780),
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "measuring-the-heavens",
        title: "Measuring the Heavens",
        subtitle: "Astrolabes, globes, chronometers, and celestial charts",
        curatorial_note: "Before digital navigation, astronomers and instrument makers translated the night sky into engraved brass, glass lenses, and printed star charts. Compare precision scientific instruments alongside decorative celestial works.",
        seed_query: "astronomy telescope astrolabe celestial globe sundial clock chronometer compass map",
        fallback_terms: &["telescope", "astrolabe", "celestial", "sundial", "chronometer", "compass", "orrery", "globe", "clock"],
        year_min: None,
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "earth-kiln-and-glaze",
        title: "Earth, Kiln & Glaze",
        subtitle: "Porcelain, stoneware, and earthenware vessels across cultures",
        curatorial_note: "Fired clay is among the most enduring records of trade and domestic ritual. This selection traces cobalt-blue porcelain, slip-decorated earthenware, and sculptural vessels across seven institutions.",
        seed_query: "porcelain ceramic stoneware earthenware pottery vase bowl vessel glaze",
        fallback_terms: &["porcelain", "ceramic", "stoneware", "earthenware", "pottery", "vase", "bowl", "jar"],
        year_min: None,
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "stone-bronze-and-antiquity",
        title: "Stone, Bronze & Antiquity",
        subtitle: "Carved marble, cast bronze, and funerary works before 500 CE",
        curatorial_note: "Sculpted figures, ritual bronzes, and carved reliefs from the ancient Mediterranean, East Asia, and the Americas reveal how early civilizations gave permanent form to memory and belief.",
        seed_query: "ancient sculpture marble statue bronze figure relief antiquity classical",
        fallback_terms: &["marble", "bronze", "statue", "sculpture", "relief", "terracotta", "amphora", "figure"],
        year_min: Some(-4000),
        year_max: Some(500),
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "natural-history-and-botanicals",
        title: "Natural History & Botanicals",
        subtitle: "Minerals, fossils, shells, and botanical studies",
        curatorial_note: "Where natural science meets visual craft: crystalline mineral specimens and prehistoric fossils sit beside hand-colored botanical plates and nature-inspired ornament.",
        seed_query: "mineral crystal fossil botanical plant flower shell bird butterfly specimen natural history",
        fallback_terms: &["mineral", "crystal", "fossil", "botanical", "flower", "bird", "shell", "quartz", "insect"],
        year_min: None,
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "woven-printed-and-embroidered",
        title: "Woven, Printed & Embroidered",
        subtitle: "Silks, tapestries, jacquard textiles, and historical dress",
        curatorial_note: "From hand-loomed silk brocades and block-printed cottons to industrial jacquard samples, textiles carry intimate traces of technique, fashion, and global exchange.",
        seed_query: "textile silk embroidery tapestry woven fabric dress garment lace brocade",
        fallback_terms: &["textile", "silk", "embroidery", "tapestry", "woven", "fabric", "dress", "lace", "jacquard"],
        year_min: None,
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "steel-edge-and-heraldry",
        title: "Steel, Edge & Heraldry",
        subtitle: "Blades, helmets, armor, and inlaid metalwork",
        curatorial_note: "Arms and armor were rarely purely utilitarian; chiselled steel, damascened gold, and engraved crests turned defensive equipment into portable works of sculpture and diplomacy.",
        seed_query: "armor helmet sword dagger shield blade steel metalwork knight samurai",
        fallback_terms: &["armor", "helmet", "sword", "dagger", "shield", "blade", "scabbard", "gauntlet"],
        year_min: None,
        year_max: None,
        has_3d_only: false,
    },
    ExhibitionDefinition {
        slug: "in-three-dimensions",
        title: "In Three Dimensions",
        subtitle: "Interactive 3D scans you can orbit and inspect up close",
        curatorial_note: "Photogrammetry and laser scanning allow fragile spacecraft, classical marble, and historic objects to be studied in the round. Every work here includes an interactive 3D viewer.",
        seed_query: "3d model spacecraft sculpture artifact specimen",
        fallback_terms: &[],
        year_min: None,
        year_max: None,
        has_3d_only: true,
    },
];

pub fn find_exhibition(slug: &str) -> Option<&'static ExhibitionDefinition> {
    CURATED_EXHIBITIONS
        .iter()
        .find(|e| e.slug.eq_ignore_ascii_case(slug.trim()))
}

pub fn daily_featured_slug() -> &'static str {
    let day = Utc::now().ordinal0() as usize;
    CURATED_EXHIBITIONS[day % CURATED_EXHIBITIONS.len()].slug
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExhibitionSummaryDto {
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub curatorial_note: String,
    pub is_featured: bool,
    pub object_count: i64,
    pub museum_count: i64,
    pub source_ids: Vec<String>,
    pub cover_items: Vec<ObjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExhibitionMuseumCount {
    pub source_id: String,
    pub source_name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExhibitionDetailDto {
    pub slug: String,
    pub title: String,
    pub subtitle: String,
    pub curatorial_note: String,
    pub is_featured: bool,
    pub museums: Vec<ExhibitionMuseumCount>,
    pub items: Vec<ObjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommunityGalleryDto {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub owner_name: String,
    pub item_count: i64,
    pub preview_items: Vec<ObjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExhibitionsIndexResponse {
    pub featured_slug: String,
    pub exhibitions: Vec<ExhibitionSummaryDto>,
    pub galleries: Vec<CommunityGalleryDto>,
}

fn row_to_summary(r: &sqlx::postgres::PgRow) -> ObjectSummary {
    let primary_media_id: Option<Uuid> = r.get("primary_media_id");
    ObjectSummary {
        id: r.get("id"),
        source_id: r.get("source_id"),
        source_name: r.get("source_name"),
        external_id: r.get("external_id"),
        title: r.get("title"),
        object_type: r.get("object_type"),
        display_date: r.get("display_date"),
        year_start: r.get("year_start"),
        year_end: r.get("year_end"),
        license: r.get("license"),
        is_public_domain: r.get("is_public_domain"),
        has_primary_image: r.get("has_primary_image"),
        has_3d_model: r.get("has_3d_model"),
        quality_score: r.get("quality_score"),
        primary_maker: r.get("primary_maker"),
        primary_media_id,
        primary_image_url: primary_media_id.map(|id| format!("/media/{id}?w=400&fmt=webp")),
        primary_alt_text: r.get("primary_alt_text"),
    }
}

/// Fetches a cross-museum balanced set of artifacts for a curated exhibition.
/// Uses pgvector cosine similarity when `seed_embedding` is available, blended with
/// full-text matching and per-museum diversity caps (`per_museum_cap`).
pub async fn fetch_exhibition_items(
    pool: &PgPool,
    def: &ExhibitionDefinition,
    seed_embedding: Option<&str>,
    per_museum_cap: i64,
    total_limit: i64,
) -> Result<Vec<ObjectSummary>, sqlx::Error> {
    let mut qb = QueryBuilder::<Postgres>::new(
        r#"
        WITH scored AS (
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
        "#,
    );

    if let Some(emb) = seed_embedding
        && !def.has_3d_only
    {
        qb.push(" COALESCE(o.embedding <=> ");
        qb.push_bind(emb);
        qb.push("::vector, 1.0) AS dist ");
    } else {
        qb.push(" (100 - o.quality_score)::double precision / 100.0 AS dist ");
    }

    qb.push(
        r#"
            FROM objects o
            JOIN sources s ON s.id = o.source_id
            WHERE o.is_archived = false
              AND o.has_primary_image = true
              AND EXISTS (
                  SELECT 1 FROM object_media m
                  WHERE m.object_id = o.id
                    AND m.kind IN ('iiif', 'direct_image')
                    AND m.status <> 'broken'
              )
        "#,
    );

    if def.has_3d_only {
        qb.push(" AND o.has_3d_model = true");
    }
    if let Some(ymin) = def.year_min {
        qb.push(" AND o.year_start IS NOT NULL AND o.year_start >= ");
        qb.push_bind(ymin);
    }
    if let Some(ymax) = def.year_max {
        qb.push(" AND o.year_start IS NOT NULL AND o.year_start <= ");
        qb.push_bind(ymax);
    }

    if !def.has_3d_only {
        qb.push(" AND (");
        let mut first = true;
        if let Some(emb) = seed_embedding {
            qb.push("(o.embedding IS NOT NULL AND (o.embedding <=> ");
            qb.push_bind(emb);
            qb.push("::vector) <= 0.38)");
            first = false;
        }
        if !def.fallback_terms.is_empty() {
            let or_query = def.fallback_terms.join(" OR ");
            if !first {
                qb.push(" OR ");
            }
            qb.push("o.search_vector @@ websearch_to_tsquery('english', ");
            qb.push_bind(or_query);
            qb.push(")");
        }
        qb.push(")");
    }

    qb.push(
        r#"
        ),
        ranked AS (
            SELECT
                sc.*,
                ROW_NUMBER() OVER (
                    PARTITION BY sc.source_id
                    ORDER BY sc.dist ASC, sc.quality_score DESC, sc.id ASC
                ) AS museum_rn
            FROM scored sc
        )
        SELECT
            r.id,
            r.source_id,
            r.source_name,
            r.external_id,
            r.title,
            r.object_type,
            r.display_date,
            r.year_start,
            r.year_end,
            r.license,
            r.is_public_domain,
            r.has_primary_image,
            r.has_3d_model,
            r.quality_score,
            mk.name AS primary_maker,
            md.id AS primary_media_id,
            md.alt_text AS primary_alt_text
        FROM ranked r
        LEFT JOIN LATERAL (
            SELECT name FROM object_makers
            WHERE object_id = r.id
            ORDER BY position ASC, name ASC
            LIMIT 1
        ) mk ON true
        LEFT JOIN LATERAL (
            SELECT id, alt_text FROM object_media
            WHERE object_id = r.id
              AND kind IN ('iiif', 'direct_image')
              AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC
            LIMIT 1
        ) md ON true
        WHERE r.museum_rn <= 
        "#,
    );
    qb.push_bind(per_museum_cap);
    qb.push(" ORDER BY r.museum_rn ASC, r.dist ASC, r.quality_score DESC LIMIT ");
    qb.push_bind(total_limit);

    let rows = qb.build().fetch_all(pool).await?;
    Ok(rows.iter().map(row_to_summary).collect())
}

pub async fn get_exhibition_detail(
    pool: &PgPool,
    slug: &str,
    seed_embedding: Option<&str>,
) -> Result<Option<ExhibitionDetailDto>, sqlx::Error> {
    let Some(def) = find_exhibition(slug) else {
        return Ok(None);
    };

    let per_museum = if def.has_3d_only { 12 } else { 4 };
    let items = fetch_exhibition_items(pool, def, seed_embedding, per_museum, 24).await?;

    let mut counts: HashMap<String, (String, i64)> = HashMap::new();
    for item in &items {
        counts
            .entry(item.source_id.clone())
            .and_modify(|e| e.1 += 1)
            .or_insert_with(|| (item.source_name.clone(), 1));
    }
    let mut museums: Vec<ExhibitionMuseumCount> = counts
        .into_iter()
        .map(|(source_id, (source_name, count))| ExhibitionMuseumCount {
            source_id,
            source_name,
            count,
        })
        .collect();
    museums.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.source_id.cmp(&b.source_id)));

    Ok(Some(ExhibitionDetailDto {
        slug: def.slug.to_string(),
        title: def.title.to_string(),
        subtitle: def.subtitle.to_string(),
        curatorial_note: def.curatorial_note.to_string(),
        is_featured: def.slug == daily_featured_slug(),
        museums,
        items,
    }))
}

pub async fn list_community_galleries(
    pool: &PgPool,
    limit: i64,
) -> Result<Vec<CommunityGalleryDto>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            c.id,
            c.name,
            c.slug,
            u.display_name AS owner_name,
            COUNT(ci.object_id)::bigint AS item_count
        FROM user_collections c
        JOIN users u ON u.id = c.user_id
        JOIN user_collection_items ci ON ci.collection_id = c.id
        JOIN objects o ON o.id = ci.object_id AND o.is_archived = false
        WHERE c.is_public = true
        GROUP BY c.id, c.name, c.slug, u.display_name
        HAVING COUNT(ci.object_id) > 0
        ORDER BY c.updated_at DESC
        LIMIT $1
        "#,
    )
    .bind(limit.clamp(1, 50))
    .fetch_all(pool)
    .await?;

    let mut galleries = Vec::with_capacity(rows.len());
    for row in rows {
        let cid: Uuid = row.get("id");
        let item_rows = sqlx::query(
            r#"
            SELECT
                o.id, o.source_id, s.display_name AS source_name, o.external_id,
                o.title, o.object_type, o.display_date, o.year_start, o.year_end,
                o.license::text AS license, o.is_public_domain, o.has_primary_image,
                o.has_3d_model, o.quality_score,
                mk.name AS primary_maker,
                md.id AS primary_media_id,
                md.alt_text AS primary_alt_text
            FROM user_collection_items ci
            JOIN objects o ON o.id = ci.object_id AND o.is_archived = false
            JOIN sources s ON s.id = o.source_id
            LEFT JOIN LATERAL (
                SELECT name FROM object_makers
                WHERE object_id = o.id
                ORDER BY position ASC, name ASC
                LIMIT 1
            ) mk ON true
            LEFT JOIN LATERAL (
                SELECT id, alt_text FROM object_media
                WHERE object_id = o.id
                  AND kind IN ('iiif', 'direct_image')
                  AND status <> 'broken'
                ORDER BY is_primary DESC, position ASC
                LIMIT 1
            ) md ON true
            WHERE ci.collection_id = $1
            ORDER BY ci.added_at DESC
            LIMIT 3
            "#,
        )
        .bind(cid)
        .fetch_all(pool)
        .await?;

        galleries.push(CommunityGalleryDto {
            id: cid,
            name: row.get("name"),
            slug: row.get("slug"),
            owner_name: row.get("owner_name"),
            item_count: row.get("item_count"),
            preview_items: item_rows.iter().map(row_to_summary).collect(),
        });
    }

    Ok(galleries)
}

pub async fn build_exhibition_summary(
    pool: &PgPool,
    def: &ExhibitionDefinition,
    seed_embedding: Option<&str>,
    featured_slug: &str,
) -> Result<ExhibitionSummaryDto, sqlx::Error> {
    let per_museum = if def.has_3d_only { 4 } else { 2 };
    let items = fetch_exhibition_items(pool, def, seed_embedding, per_museum, 12).await?;
    let mut source_set: HashSet<String> = HashSet::new();
    let mut source_ids: Vec<String> = Vec::new();
    for item in &items {
        if source_set.insert(item.source_id.clone()) {
            source_ids.push(item.source_id.clone());
        }
    }
    let cover_items: Vec<ObjectSummary> = items.iter().take(3).cloned().collect();

    Ok(ExhibitionSummaryDto {
        slug: def.slug.to_string(),
        title: def.title.to_string(),
        subtitle: def.subtitle.to_string(),
        curatorial_note: def.curatorial_note.to_string(),
        is_featured: def.slug == featured_slug,
        object_count: items.len() as i64,
        museum_count: source_ids.len() as i64,
        source_ids,
        cover_items,
    })
}
