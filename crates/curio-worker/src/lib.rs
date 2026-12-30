//! Background ingestion worker, hash-gated sync runner, and offline re-projection engine.

use anyhow::{anyhow, Context, Result};
use curio_core::{canonical_json_sha256, IngestionMode, SourceConnector};
use curio_db::{
    ingestion::{
        backfill_embeddings_chunk, check_and_touch_raw_hash, checkpoint_ingestion_run,
        create_ingestion_run, fetch_raw_objects_chunk, finish_ingestion_run, get_source,
        list_sources, mark_media_broken, tombstone_missing_objects, upsert_canonical_from_raw,
        upsert_raw_and_canonical, HashCheckResult, RunCountersDelta, UpsertOutcome,
    },
    queue::{claim_next_job, complete_job, fail_job},
    PgPool,
};
use curio_sources::build_connector;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;
use uuid::Uuid;

#[derive(Debug, Default, Clone)]
pub struct SyncSummary {
    pub run_id: Uuid,
    pub source_id: String,
    pub fetched: i64,
    pub inserted: i64,
    pub updated: i64,
    pub unchanged: i64,
    pub failed: i64,
    pub archived: i64,
}

#[derive(Debug, Default, Clone)]
pub struct ReprojectSummary {
    pub processed: i64,
    pub updated: i64,
    pub failed: i64,
}

/// Runs a hash-gated, checkpointed sync for a single museum source.
/// When `limit` is `Some(n)`, stops after `n` fetched records and skips tombstoning.
pub async fn run_sync(
    pool: &PgPool,
    source_id: &str,
    mode: IngestionMode,
    limit: Option<usize>,
) -> Result<SyncSummary> {
    let source = get_source(pool, source_id)
        .await?
        .ok_or_else(|| anyhow!("Source '{source_id}' not found in database"))?;

    let connector = build_connector(&source.id, source.rate_limit_rps)?;
    let run_id = create_ingestion_run(pool, &source.id, mode).await?;

    let mut summary = SyncSummary {
        run_id,
        source_id: source.id.clone(),
        ..Default::default()
    };

    let mut cursor: Option<Value> = None;
    let mut completed_full_stream = false;

    let run_result: Result<()> = async {
        loop {
            let batch = connector
                .fetch_batch(mode, cursor.clone())
                .await
                .with_context(|| format!("fetching batch for {}", source.id))?;

            let mut delta = RunCountersDelta::default();
            let mut hit_limit = false;

            for rec in batch.records {
                if let Some(max) = limit
                    && (summary.fetched + delta.fetched) as usize >= max
                {
                    hit_limit = true;
                    break;
                }
                delta.fetched += 1;

                let payload_hash = canonical_json_sha256(&rec.payload);
                match check_and_touch_raw_hash(
                    pool,
                    &source.id,
                    &rec.external_id,
                    &payload_hash,
                    run_id,
                )
                .await?
                {
                    HashCheckResult::Unchanged => {
                        delta.unchanged += 1;
                        continue;
                    }
                    HashCheckResult::ChangedOrNew => {}
                }

                match connector.normalize(&rec.payload) {
                    Ok(canonical) => {
                        match upsert_raw_and_canonical(
                            pool,
                            run_id,
                            &rec,
                            &payload_hash,
                            &canonical,
                        )
                        .await
                        {
                            Ok(UpsertOutcome::Inserted) => delta.inserted += 1,
                            Ok(UpsertOutcome::Updated) => delta.updated += 1,
                            Err(e) => {
                                tracing::error!(
                                    source = %source.id,
                                    external_id = %rec.external_id,
                                    error = %e,
                                    "Failed upserting canonical object"
                                );
                                delta.failed += 1;
                            }
                        }
                    }
                    Err(e) => {
                        tracing::error!(
                            source = %source.id,
                            external_id = %rec.external_id,
                            error = %e,
                            "Failed normalizing raw record"
                        );
                        delta.failed += 1;
                    }
                }
            }

            summary.fetched += delta.fetched;
            summary.inserted += delta.inserted;
            summary.updated += delta.updated;
            summary.unchanged += delta.unchanged;
            summary.failed += delta.failed;

            cursor = batch.next_cursor;
            checkpoint_ingestion_run(pool, run_id, cursor.as_ref(), delta).await?;

            tracing::info!(
                source = %source.id,
                fetched = summary.fetched,
                inserted = summary.inserted,
                updated = summary.updated,
                unchanged = summary.unchanged,
                failed = summary.failed,
                "Checkpointed ingestion batch"
            );

            if hit_limit || limit.is_some_and(|max| summary.fetched as usize >= max) {
                break;
            }
            if cursor.is_none() {
                completed_full_stream = true;
                break;
            }
        }
        Ok(())
    }
    .await;

    match run_result {
        Ok(()) => {
            // Tombstone missing records only on full backfill completion with < 5% failures
            let mut archived = 0i64;
            if mode == IngestionMode::Backfill
                && completed_full_stream
                && limit.is_none()
                && summary.fetched > 0
                && (summary.failed as f64 / summary.fetched as f64) < 0.05
            {
                archived = tombstone_missing_objects(pool, &source.id, run_id).await? as i64;
                summary.archived = archived;
            }
            finish_ingestion_run(pool, run_id, "completed", archived, None).await?;
            Ok(summary)
        }
        Err(e) => {
            let msg = format!("{e:#}");
            let _ = finish_ingestion_run(pool, run_id, "failed", 0, Some(&msg)).await;
            Err(e)
        }
    }
}

/// Streams `raw_objects` in chunks of 500 and re-runs `normalize()` locally with zero upstream HTTP calls.
pub async fn run_reproject(pool: &PgPool, source_filter: Option<&str>) -> Result<ReprojectSummary> {
    let sources = list_sources(pool).await?;
    let mut connectors: HashMap<String, Box<dyn SourceConnector>> = HashMap::new();
    for s in sources {
        if source_filter.is_none() || source_filter == Some(s.id.as_str()) {
            connectors.insert(s.id.clone(), build_connector(&s.id, s.rate_limit_rps)?);
        }
    }

    let mut summary = ReprojectSummary::default();
    let mut after_id: Option<Uuid> = None;

    loop {
        let chunk = fetch_raw_objects_chunk(pool, source_filter, after_id, 500).await?;
        if chunk.is_empty() {
            break;
        }
        after_id = chunk.last().map(|r| r.id);

        for row in chunk {
            summary.processed += 1;
            let Some(connector) = connectors.get(&row.source_id) else {
                continue;
            };
            match connector.normalize(&row.payload) {
                Ok(canonical) => {
                    if let Err(e) = upsert_canonical_from_raw(pool, row.id, &canonical).await {
                        tracing::error!(
                            raw_id = %row.id,
                            source = %row.source_id,
                            error = %e,
                            "Reproject upsert failed"
                        );
                        summary.failed += 1;
                    } else {
                        summary.updated += 1;
                    }
                }
                Err(e) => {
                    tracing::error!(
                        raw_id = %row.id,
                        source = %row.source_id,
                        error = %e,
                        "Reproject normalize failed"
                    );
                    summary.failed += 1;
                }
            }
        }
    }

    Ok(summary)
}

/// Computes pgvector embeddings for objects in chunks of 500.
pub async fn run_embed(
    pool: &PgPool,
    source_filter: Option<&str>,
    force_all: bool,
) -> Result<usize> {
    let mut total = 0usize;
    let mut after_id: Option<Uuid> = None;
    loop {
        let (count, last) =
            backfill_embeddings_chunk(pool, source_filter, after_id, force_all, 500).await?;
        total += count;
        if count < 500 || last.is_none() {
            break;
        }
        after_id = last;
    }
    Ok(total)
}

/// Pre-warms `w=400` WebP thumbnails via `curio-api` for top discovery objects
/// so first-time visitors hit the disk LRU cache immediately.
pub async fn warm_thumbnails(pool: &PgPool, api_base_url: &str, limit: i64) -> Result<usize> {
    let limit = limit.clamp(1, 500);
    let media_ids: Vec<Uuid> = sqlx::query_scalar(
        r#"
        SELECT pm.id
        FROM objects o
        JOIN LATERAL (
            SELECT id
            FROM object_media
            WHERE object_id = o.id
              AND kind IN ('iiif', 'direct_image')
              AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC
            LIMIT 1
        ) pm ON true
        WHERE o.is_archived = false AND o.has_primary_image = true
        ORDER BY o.quality_score DESC, md5(o.id::text || current_date::text) ASC, o.id ASC
        LIMIT $1
        "#,
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let client = reqwest::Client::builder()
        .user_agent("Curio-Warmer/2.0")
        .timeout(Duration::from_secs(20))
        .build()?;
    let base = api_base_url.trim_end_matches('/');

    let mut warmed = 0usize;
    let mut hits = 0usize;
    for mid in &media_ids {
        let url = format!("{base}/media/{mid}?w=400&fmt=webp");
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let is_hit = resp
                    .headers()
                    .get("x-curio-cache")
                    .and_then(|v| v.to_str().ok())
                    == Some("HIT");
                let _ = resp.bytes().await;
                warmed += 1;
                if is_hit {
                    hits += 1;
                }
            }
            Ok(resp) => {
                tracing::debug!(%mid, status = %resp.status(), "Thumbnail warm-up skipped non-200");
            }
            Err(e) => {
                tracing::debug!(%mid, error = %e, "Thumbnail warm-up request failed");
            }
        }
    }

    tracing::info!(
        total = media_ids.len(),
        warmed,
        cache_hits = hits,
        newly_cached = warmed.saturating_sub(hits),
        "Completed thumbnail warm-up"
    );
    Ok(warmed)
}

/// Main polling loop for the `curio-worker` background daemon.
pub async fn run_worker_loop(pool: PgPool, worker_id: String, poll_interval_ms: u64) -> Result<()> {
    tracing::info!(%worker_id, "Starting curio-worker loop");

    loop {
        match claim_next_job(&pool, &worker_id).await {
            Ok(Some(job)) => {
                tracing::info!(
                    job_id = job.id,
                    job_type = %job.job_type,
                    source_id = ?job.source_id,
                    attempt = job.attempts,
                    "Claimed job"
                );
                let result = execute_job(&pool, &job.job_type, job.source_id.as_deref(), &job.payload).await;
                match result {
                    Ok(()) => {
                        complete_job(&pool, job.id).await?;
                        tracing::info!(job_id = job.id, "Job succeeded");
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        let backoff = 30i64 * (1i64 << (job.attempts as u32).min(5));
                        tracing::error!(job_id = job.id, error = %msg, backoff, "Job failed");
                        fail_job(&pool, job.id, &msg, backoff).await?;
                    }
                }
            }
            Ok(None) => {
                tokio::time::sleep(Duration::from_millis(poll_interval_ms)).await;
            }
            Err(e) => {
                tracing::error!(error = %e, "Error polling ingestion_jobs");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

async fn execute_job(
    pool: &PgPool,
    job_type: &str,
    source_id: Option<&str>,
    payload: &Value,
) -> Result<()> {
    match job_type {
        "sync_backfill" => {
            let src = source_id.ok_or_else(|| anyhow!("sync_backfill requires source_id"))?;
            let limit = payload.get("limit").and_then(Value::as_u64).map(|n| n as usize);
            run_sync(pool, src, IngestionMode::Backfill, limit).await?;
        }
        "sync_delta" => {
            let src = source_id.ok_or_else(|| anyhow!("sync_delta requires source_id"))?;
            let limit = payload.get("limit").and_then(Value::as_u64).map(|n| n as usize);
            run_sync(pool, src, IngestionMode::Delta, limit).await?;
        }
        "reproject" => {
            run_reproject(pool, source_id).await?;
        }
        "compute_embeddings" => {
            let force_all = payload
                .get("force")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            run_embed(pool, source_id, force_all).await?;
        }
        "mark_media_broken" => {
            let media_id_str = payload
                .get("media_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("mark_media_broken requires payload.media_id"))?;
            let media_id = Uuid::parse_str(media_id_str)?;
            mark_media_broken(pool, media_id).await?;
        }
        "warm_thumbnails" => {
            let api_url = payload
                .get("api_url")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| std::env::var("API_INTERNAL_URL").ok())
                .unwrap_or_else(|| "http://curio-api:8080".to_string());
            let limit = payload
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(120);
            warm_thumbnails(pool, &api_url, limit).await?;
        }
        other => {
            anyhow::bail!("Unknown job_type '{other}'");
        }
    }
    Ok(())
}
