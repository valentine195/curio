use crate::models::IngestionJobRow;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use sqlx::PgPool;

pub async fn enqueue_job(
    pool: &PgPool,
    job_type: &str,
    source_id: Option<&str>,
    payload: Value,
    run_after: Option<DateTime<Utc>>,
) -> Result<i64, sqlx::Error> {
    let run_after = run_after.unwrap_or_else(Utc::now);
    let id: i64 = sqlx::query_scalar(
        r#"
        INSERT INTO ingestion_jobs (job_type, source_id, payload, status, run_after)
        VALUES ($1, $2, $3, 'queued', $4)
        RETURNING id
        "#,
    )
    .bind(job_type)
    .bind(source_id)
    .bind(payload)
    .bind(run_after)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// Atomically claims the next eligible queued job using `FOR UPDATE SKIP LOCKED`.
/// Enforces at most one active sync job (`sync_backfill`, `sync_delta`, `reproject`) per `source_id`.
pub async fn claim_next_job(
    pool: &PgPool,
    worker_id: &str,
) -> Result<Option<IngestionJobRow>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let job = sqlx::query_as::<_, IngestionJobRow>(
        r#"
        SELECT
            id,
            job_type,
            source_id,
            payload,
            status::text AS status,
            attempts,
            max_attempts,
            run_after,
            locked_at,
            locked_by,
            last_error,
            created_at,
            updated_at
        FROM ingestion_jobs j
        WHERE j.status = 'queued'
          AND j.run_after <= now()
          AND (
              j.job_type NOT IN ('sync_backfill', 'sync_delta', 'reproject')
              OR j.source_id IS NULL
              OR NOT EXISTS (
                  SELECT 1 FROM ingestion_jobs active
                  WHERE active.status = 'running'
                    AND active.source_id = j.source_id
                    AND active.job_type IN ('sync_backfill', 'sync_delta', 'reproject')
              )
          )
        ORDER BY j.run_after ASC, j.id ASC
        FOR UPDATE SKIP LOCKED
        LIMIT 1
        "#,
    )
    .fetch_optional(&mut *tx)
    .await?;

    let Some(mut job) = job else {
        tx.commit().await?;
        return Ok(None);
    };

    let updated = sqlx::query_as::<_, IngestionJobRow>(
        r#"
        UPDATE ingestion_jobs
        SET status = 'running',
            attempts = attempts + 1,
            locked_at = now(),
            locked_by = $2,
            updated_at = now()
        WHERE id = $1
        RETURNING
            id,
            job_type,
            source_id,
            payload,
            status::text AS status,
            attempts,
            max_attempts,
            run_after,
            locked_at,
            locked_by,
            last_error,
            created_at,
            updated_at
        "#,
    )
    .bind(job.id)
    .bind(worker_id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    job = updated;
    Ok(Some(job))
}

pub async fn complete_job(pool: &PgPool, job_id: i64) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE ingestion_jobs
        SET status = 'succeeded',
            locked_at = NULL,
            locked_by = NULL,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn fail_job(
    pool: &PgPool,
    job_id: i64,
    error_message: &str,
    backoff_secs: i64,
) -> Result<(), sqlx::Error> {
    let next_run = Utc::now() + Duration::seconds(backoff_secs.max(5));
    sqlx::query(
        r#"
        UPDATE ingestion_jobs
        SET status = CASE
                WHEN attempts >= max_attempts THEN 'dead'::job_status
                ELSE 'queued'::job_status
            END,
            run_after = CASE
                WHEN attempts >= max_attempts THEN run_after
                ELSE $3
            END,
            locked_at = NULL,
            locked_by = NULL,
            last_error = $2,
            updated_at = now()
        WHERE id = $1
        "#,
    )
    .bind(job_id)
    .bind(error_message)
    .bind(next_run)
    .execute(pool)
    .await?;
    Ok(())
}
