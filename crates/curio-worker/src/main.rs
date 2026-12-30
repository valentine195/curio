use anyhow::Result;
use clap::Parser;
use curio_db::{connect, run_migrations};
use curio_worker::run_worker_loop;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "curio-worker", version, about = "Curio v2 background ingestion worker")]
struct Args {
    #[arg(long, env = "DATABASE_URL", default_value = "postgres://curio:curio@localhost:5432/curio")]
    database_url: String,

    #[arg(long, env = "WORKER_ID", default_value = "curio-worker-1")]
    worker_id: String,

    #[arg(long, env = "POLL_INTERVAL_MS", default_value_t = 2000)]
    poll_interval_ms: u64,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let pool = connect(&args.database_url).await?;
    run_migrations(&pool).await?;

    run_worker_loop(pool, args.worker_id, args.poll_interval_ms).await
}
