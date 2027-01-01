use anyhow::Result;
use clap::Parser;
use curio_api::{build_router, state::AppState};
use curio_db::{connect, run_migrations};
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "curio-api", version, about = "Curio v2 HTTP API and media proxy")]
struct Args {
    #[arg(
        long,
        env = "DATABASE_URL",
        default_value = "postgres://curio:curio@localhost:5432/curio"
    )]
    database_url: String,

    #[arg(long, env = "BIND_ADDR", default_value = "0.0.0.0:8080")]
    bind_addr: SocketAddr,

    #[arg(long, env = "MEDIA_CACHE_DIR", default_value = "/tmp/curio-media-cache")]
    media_cache_dir: PathBuf,

    /// Max disk cache size in bytes (default 15 GB).
    #[arg(long, env = "MEDIA_CACHE_MAX_BYTES", default_value_t = 15 * 1024 * 1024 * 1024)]
    media_cache_max_bytes: u64,

    /// Max concurrent image resize/transcode operations.
    #[arg(long, env = "TRANSCODE_PERMITS", default_value_t = 4)]
    transcode_permits: usize,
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

    let cache_dir_for_colors = args.media_cache_dir.clone();
    let pool_for_colors = pool.clone();

    let state = AppState::new(
        pool,
        args.media_cache_dir,
        args.media_cache_max_bytes,
        args.transcode_permits,
    )?;

    // Warm the local ONNX query embedder in the background so the first search is fast
    let warm_state = state.clone();
    tokio::spawn(async move {
        let _ = warm_state.get_query_embedder().await;
    });

    // Quietly backfill dominant pigment colors from already-cached thumbnails on disk
    tokio::spawn(async move {
        curio_api::media::backfill_colors_from_disk_cache(pool_for_colors, cache_dir_for_colors)
            .await;
    });

    let app = build_router(state);
    tracing::info!(addr = %args.bind_addr, "Starting curio-api");

    let listener = tokio::net::TcpListener::bind(args.bind_addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
