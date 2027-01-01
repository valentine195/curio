//! PostgreSQL database layer, repositories, `SKIP LOCKED` job queue, and search queries.

pub mod exhibitions;
pub mod ingestion;
pub mod models;
pub mod queue;
pub mod search;
pub mod timeline;
pub mod users;

use sqlx::postgres::PgPoolOptions;
pub use sqlx::PgPool;

pub async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(20)
        .connect(database_url)
        .await
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), sqlx::migrate::MigrateError> {
    sqlx::migrate!("../../migrations").run(pool).await
}
