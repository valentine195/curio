use crate::models::{IngestionRunRow, RawObjectRow, SourceRow};
use curio_core::{
    compute_object_embedding, format_pgvector, CanonicalObject, EmbeddingInput, IngestionMode,
    RawRecord,
};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashCheckResult {
    Unchanged,
    ChangedOrNew,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpsertOutcome {
    Inserted,
    Updated,
}

pub async fn list_sources(pool: &PgPool) -> Result<Vec<SourceRow>, sqlx::Error> {
    sqlx::query_as::<_, SourceRow>(
        r#"
        SELECT id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config, created_at
        FROM sources
        ORDER BY id ASC
        "#,
    )
    .fetch_all(pool)
    .await
}

pub async fn get_source(pool: &PgPool, source_id: &str) -> Result<Option<SourceRow>, sqlx::Error> {
    sqlx::query_as::<_, SourceRow>(
        r#"
        SELECT id, display_name, base_url, allowed_media_hosts, rate_limit_rps, enabled, config, created_at
        FROM sources
        WHERE id = $1
        "#,
    )
    .bind(source_id)
    .fetch_optional(pool)
    .await
}

pub async fn create_ingestion_run(
    pool: &PgPool,
    source_id: &str,
    mode: IngestionMode,
) -> Result<Uuid, sqlx::Error> {
    let id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO ingestion_runs (source_id, mode, status)
        VALUES ($1, $2::ingestion_mode, 'running')
        RETURNING id
        "#,
    )
    .bind(source_id)
    .bind(mode.as_str())
    .fetch_one(pool)
    .await?;
    Ok(id)
}

pub async fn get_latest_incomplete_run(
    pool: &PgPool,
    source_id: &str,
    mode: IngestionMode,
) -> Result<Option<IngestionRunRow>, sqlx::Error> {
    sqlx::query_as::<_, IngestionRunRow>(
        r#"
        SELECT
            id, source_id, mode::text AS mode, status, started_at, finished_at,
            cursor_state, fetched_count, inserted_count, updated_count,
            unchanged_count, failed_count, archived_count, error_summary
        FROM ingestion_runs
        WHERE source_id = $1 AND mode = $2::ingestion_mode AND status = 'running'
        ORDER BY started_at DESC
        LIMIT 1
        "#,
    )
    .bind(source_id)
    .bind(mode.as_str())
    .fetch_optional(pool)
    .await
}

#[derive(Debug, Default, Clone, Copy)]
pub struct RunCountersDelta {
    pub fetched: i64,
    pub inserted: i64,
    pub updated: i64,
    pub unchanged: i64,
    pub failed: i64,
}

pub async fn checkpoint_ingestion_run(
    pool: &PgPool,
    run_id: Uuid,
    cursor_state: Option<&Value>,
    delta: RunCountersDelta,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE ingestion_runs
        SET cursor_state = $2,
            fetched_count = fetched_count + $3,
            inserted_count = inserted_count + $4,
            updated_count = updated_count + $5,
            unchanged_count = unchanged_count + $6,
            failed_count = failed_count + $7
        WHERE id = $1
        "#,
    )
    .bind(run_id)
    .bind(cursor_state)
    .bind(delta.fetched)
    .bind(delta.inserted)
    .bind(delta.updated)
    .bind(delta.unchanged)
    .bind(delta.failed)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn finish_ingestion_run(
    pool: &PgPool,
    run_id: Uuid,
    status: &str,
    archived_count: i64,
    error_summary: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE ingestion_runs
        SET status = $2,
            finished_at = now(),
            archived_count = archived_count + $3,
            error_summary = $4
        WHERE id = $1
        "#,
    )
    .bind(run_id)
    .bind(status)
    .bind(archived_count)
    .bind(error_summary)
    .execute(pool)
    .await?;
    Ok(())
}

/// Checks if `(source_id, external_id)` already exists with identical `payload_hash`.
/// If so, updates `last_seen_run_id` and returns `HashCheckResult::Unchanged`.
pub async fn check_and_touch_raw_hash(
    pool: &PgPool,
    source_id: &str,
    external_id: &str,
    payload_hash: &[u8],
    run_id: Uuid,
) -> Result<HashCheckResult, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        UPDATE raw_objects
        SET last_seen_run_id = $4
        WHERE source_id = $1
          AND external_id = $2
          AND payload_hash = $3
        "#,
    )
    .bind(source_id)
    .bind(external_id)
    .bind(payload_hash)
    .bind(run_id)
    .execute(pool)
    .await?
    .rows_affected();

    if rows > 0 {
        Ok(HashCheckResult::Unchanged)
    } else {
        Ok(HashCheckResult::ChangedOrNew)
    }
}

/// Transactionally upserts `raw_objects`, `objects`, `object_makers`, `object_media`, and `object_tags`.
pub async fn upsert_raw_and_canonical(
    pool: &PgPool,
    run_id: Uuid,
    record: &RawRecord,
    payload_hash: &[u8],
    obj: &CanonicalObject,
) -> Result<UpsertOutcome, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let (raw_id, is_new_raw): (Uuid, bool) = sqlx::query_as(
        r#"
        INSERT INTO raw_objects (source_id, external_id, payload, payload_hash, fetched_at, last_seen_run_id)
        VALUES ($1, $2, $3, $4, now(), $5)
        ON CONFLICT (source_id, external_id) DO UPDATE SET
            payload = EXCLUDED.payload,
            payload_hash = EXCLUDED.payload_hash,
            fetched_at = now(),
            last_seen_run_id = EXCLUDED.last_seen_run_id
        RETURNING id, (xmax = 0) AS is_new
        "#,
    )
    .bind(&obj.source_id)
    .bind(&record.external_id)
    .bind(&record.payload)
    .bind(payload_hash)
    .bind(run_id)
    .fetch_one(&mut *tx)
    .await?;

    upsert_canonical_tx(&mut tx, raw_id, obj).await?;
    tx.commit().await?;

    if is_new_raw {
        Ok(UpsertOutcome::Inserted)
    } else {
        Ok(UpsertOutcome::Updated)
    }
}

/// Re-projects a single `raw_object_id` into canonical tables without touching `raw_objects`.
pub async fn upsert_canonical_from_raw(
    pool: &PgPool,
    raw_object_id: Uuid,
    obj: &CanonicalObject,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    upsert_canonical_tx(&mut tx, raw_object_id, obj).await?;
    tx.commit().await?;
    Ok(())
}

async fn upsert_canonical_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    raw_object_id: Uuid,
    obj: &CanonicalObject,
) -> Result<Uuid, sqlx::Error> {
    let makers_text: String = obj
        .makers
        .iter()
        .map(|m| m.name.as_str())
        .collect::<Vec<_>>()
        .join(" ");

    let mut c_parts: Vec<&str> = Vec::new();
    if let Some(ot) = obj.object_type.as_deref() {
        c_parts.push(ot);
    }
    if let Some(med) = obj.medium.as_deref() {
        c_parts.push(med);
    }
    for t in &obj.tags {
        c_parts.push(t.tag.as_str());
    }
    let c_text = c_parts.join(" ");
    let d_text = obj.summary.as_deref().unwrap_or("");

    let maker_names: Vec<String> = obj.makers.iter().map(|m| m.name.clone()).collect();
    let tag_names: Vec<String> = obj.tags.iter().map(|t| t.tag.clone()).collect();
    let embedding_vec = compute_object_embedding(&EmbeddingInput {
        title: &obj.title,
        object_type: obj.object_type.as_deref(),
        medium: obj.medium.as_deref(),
        summary: obj.summary.as_deref(),
        year_start: obj.year_start,
        year_end: obj.year_end,
        makers: &maker_names,
        tags: &tag_names,
    });
    let embedding_literal = format_pgvector(&embedding_vec);

    let object_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO objects (
            raw_object_id, source_id, external_id, source_url, title,
            object_type, display_date, year_start, year_end, summary,
            medium, dimensions_display, license, is_public_domain,
            has_primary_image, has_3d_model, quality_score, attributes,
            is_archived, search_vector, embedding, embedding_updated_at, updated_at
        )
        VALUES (
            $1, $2, $3, $4, $5,
            $6, $7, $8, $9, $10,
            $11, $12, $13::license_type, $14,
            $15, $16, $17, $18,
            false,
            setweight(to_tsvector('english', coalesce($5, '')), 'A')
            || setweight(to_tsvector('english', coalesce($19, '')), 'B')
            || setweight(to_tsvector('english', coalesce($20, '')), 'C')
            || setweight(to_tsvector('english', coalesce($21, '')), 'D'),
            $22::vector,
            now(),
            now()
        )
        ON CONFLICT (source_id, external_id) DO UPDATE SET
            raw_object_id = EXCLUDED.raw_object_id,
            source_url = EXCLUDED.source_url,
            title = EXCLUDED.title,
            object_type = EXCLUDED.object_type,
            display_date = EXCLUDED.display_date,
            year_start = EXCLUDED.year_start,
            year_end = EXCLUDED.year_end,
            summary = EXCLUDED.summary,
            medium = EXCLUDED.medium,
            dimensions_display = EXCLUDED.dimensions_display,
            license = EXCLUDED.license,
            is_public_domain = EXCLUDED.is_public_domain,
            has_primary_image = EXCLUDED.has_primary_image,
            has_3d_model = EXCLUDED.has_3d_model,
            quality_score = EXCLUDED.quality_score,
            attributes = EXCLUDED.attributes,
            is_archived = false,
            search_vector = EXCLUDED.search_vector,
            embedding = EXCLUDED.embedding,
            embedding_updated_at = now(),
            updated_at = now()
        RETURNING id
        "#,
    )
    .bind(raw_object_id)
    .bind(&obj.source_id)
    .bind(&obj.external_id)
    .bind(&obj.source_url)
    .bind(&obj.title)
    .bind(&obj.object_type)
    .bind(&obj.display_date)
    .bind(obj.year_start)
    .bind(obj.year_end)
    .bind(&obj.summary)
    .bind(&obj.medium)
    .bind(&obj.dimensions_display)
    .bind(obj.license.as_str())
    .bind(obj.is_public_domain)
    .bind(obj.has_primary_image)
    .bind(obj.has_3d_model)
    .bind(obj.quality_score)
    .bind(&obj.attributes)
    .bind(&makers_text)
    .bind(&c_text)
    .bind(d_text)
    .bind(&embedding_literal)
    .fetch_one(&mut **tx)
    .await?;

    // Replace makers
    sqlx::query("DELETE FROM object_makers WHERE object_id = $1")
        .bind(object_id)
        .execute(&mut **tx)
        .await?;
    for maker in &obj.makers {
        sqlx::query(
            r#"
            INSERT INTO object_makers (object_id, name, sort_name, role, qualifier, position)
            VALUES ($1, $2, $3, $4, $5, $6)
            "#,
        )
        .bind(object_id)
        .bind(&maker.name)
        .bind(&maker.sort_name)
        .bind(&maker.role)
        .bind(&maker.qualifier)
        .bind(maker.position)
        .execute(&mut **tx)
        .await?;
    }

    // Replace media
    sqlx::query("DELETE FROM object_media WHERE object_id = $1")
        .bind(object_id)
        .execute(&mut **tx)
        .await?;
    for media in &obj.media {
        sqlx::query(
            r#"
            INSERT INTO object_media (
                object_id, kind, url, iiif_base_url, alt_text,
                width, height, license, is_primary, position, status
            )
            VALUES ($1, $2::media_kind, $3, $4, $5, $6, $7, $8::license_type, $9, $10, 'pending')
            "#,
        )
        .bind(object_id)
        .bind(media.kind.as_str())
        .bind(&media.url)
        .bind(&media.iiif_base_url)
        .bind(&media.alt_text)
        .bind(media.width)
        .bind(media.height)
        .bind(media.license.as_str())
        .bind(media.is_primary)
        .bind(media.position)
        .execute(&mut **tx)
        .await?;
    }

    // Replace tags
    sqlx::query("DELETE FROM object_tags WHERE object_id = $1")
        .bind(object_id)
        .execute(&mut **tx)
        .await?;
    for tag in &obj.tags {
        sqlx::query(
            r#"
            INSERT INTO object_tags (object_id, tag, vocabulary)
            VALUES ($1, $2, $3)
            ON CONFLICT DO NOTHING
            "#,
        )
        .bind(object_id)
        .bind(&tag.tag)
        .bind(&tag.vocabulary)
        .execute(&mut **tx)
        .await?;
    }

    Ok(object_id)
}

/// Streams `raw_objects` in keyset chunks ordered by `id` for offline re-projection.
pub async fn fetch_raw_objects_chunk(
    pool: &PgPool,
    source_id: Option<&str>,
    after_id: Option<Uuid>,
    limit: i64,
) -> Result<Vec<RawObjectRow>, sqlx::Error> {
    sqlx::query_as::<_, RawObjectRow>(
        r#"
        SELECT id, source_id, external_id, payload
        FROM raw_objects
        WHERE ($1::text IS NULL OR source_id = $1)
          AND ($2::uuid IS NULL OR id > $2)
        ORDER BY id ASC
        LIMIT $3
        "#,
    )
    .bind(source_id)
    .bind(after_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Soft-archives objects for `source_id` that were not seen in `run_id`.
pub async fn tombstone_missing_objects(
    pool: &PgPool,
    source_id: &str,
    run_id: Uuid,
) -> Result<u64, sqlx::Error> {
    let affected = sqlx::query(
        r#"
        UPDATE objects o
        SET is_archived = true, updated_at = now()
        FROM raw_objects r
        WHERE o.raw_object_id = r.id
          AND o.source_id = $1
          AND r.last_seen_run_id IS DISTINCT FROM $2
          AND o.is_archived = false
        "#,
    )
    .bind(source_id)
    .bind(run_id)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(affected)
}

/// Marks a media item as broken and recomputes `objects.has_primary_image`.
pub async fn mark_media_broken(pool: &PgPool, media_id: Uuid) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    let object_id: Option<Uuid> = sqlx::query_scalar(
        r#"
        UPDATE object_media
        SET status = 'broken', checked_at = now()
        WHERE id = $1
        RETURNING object_id
        "#,
    )
    .bind(media_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(obj_id) = object_id {
        sqlx::query(
            r#"
            UPDATE objects o
            SET has_primary_image = EXISTS (
                SELECT 1 FROM object_media m
                WHERE m.object_id = o.id
                  AND m.kind IN ('iiif', 'direct_image')
                  AND m.status <> 'broken'
            ),
            updated_at = now()
            WHERE o.id = $1
            "#,
        )
        .bind(obj_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

/// Computes and updates embeddings for objects in keyset chunks (used by `curio-worker` / `curio-cli embed`).
pub async fn backfill_embeddings_chunk(
    pool: &PgPool,
    source_id: Option<&str>,
    after_id: Option<Uuid>,
    force_all: bool,
    limit: i64,
) -> Result<(usize, Option<Uuid>), sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            o.id,
            o.title,
            o.object_type,
            o.medium,
            o.summary,
            o.year_start,
            o.year_end,
            COALESCE(
                (SELECT array_agg(m.name ORDER BY m.position) FROM object_makers m WHERE m.object_id = o.id),
                ARRAY[]::text[]
            ) AS makers,
            COALESCE(
                (SELECT array_agg(t.tag) FROM object_tags t WHERE t.object_id = o.id),
                ARRAY[]::text[]
            ) AS tags
        FROM objects o
        WHERE o.is_archived = false
          AND ($1::text IS NULL OR o.source_id = $1)
          AND ($2::uuid IS NULL OR o.id > $2)
          AND ($3::bool OR o.embedding IS NULL)
        ORDER BY o.id ASC
        LIMIT $4
        "#,
    )
    .bind(source_id)
    .bind(after_id)
    .bind(force_all)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    if rows.is_empty() {
        return Ok((0, None));
    }

    let mut last_id = None;
    let mut updated = 0usize;
    for r in rows {
        let id: Uuid = r.get("id");
        let title: String = r.get("title");
        let object_type: Option<String> = r.get("object_type");
        let medium: Option<String> = r.get("medium");
        let summary: Option<String> = r.get("summary");
        let year_start: Option<i32> = r.get("year_start");
        let year_end: Option<i32> = r.get("year_end");
        let makers: Vec<String> = r.get("makers");
        let tags: Vec<String> = r.get("tags");

        let emb = compute_object_embedding(&EmbeddingInput {
            title: &title,
            object_type: object_type.as_deref(),
            medium: medium.as_deref(),
            summary: summary.as_deref(),
            year_start,
            year_end,
            makers: &makers,
            tags: &tags,
        });
        let lit = format_pgvector(&emb);

        sqlx::query("UPDATE objects SET embedding = $2::vector, embedding_updated_at = now() WHERE id = $1")
            .bind(id)
            .bind(&lit)
            .execute(pool)
            .await?;

        last_id = Some(id);
        updated += 1;
    }

    Ok((updated, last_id))
}
