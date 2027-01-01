mod fixtures;

use anyhow::Result;
use clap::{Parser, Subcommand};
use curio_core::IngestionMode;
use curio_db::{connect, queue::enqueue_job, run_migrations};
use curio_worker::{run_embed, run_reproject, run_sync};
use serde_json::json;
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(name = "curio", version, about = "Curio v2 administration CLI")]
struct Cli {
    #[arg(
        long,
        env = "DATABASE_URL",
        default_value = "postgres://curio:curio@localhost:5432/curio",
        global = true
    )]
    database_url: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Manage golden JSON fixtures for offline connector testing.
    Fixtures {
        #[command(subcommand)]
        action: FixturesAction,
    },
    /// Run a museum sync directly (or enqueue it for curio-worker with --enqueue).
    Sync {
        /// Museum source id ('nasm', 'smg', 'va', 'aic') or 'all'.
        #[arg(long)]
        source: String,
        /// Ingestion mode ('backfill' or 'delta').
        #[arg(long, default_value = "delta")]
        mode: String,
        /// Optional record cap for bounded dev backfills.
        #[arg(long)]
        limit: Option<usize>,
        /// Enqueue into ingestion_jobs instead of running inline.
        #[arg(long, default_value_t = false)]
        enqueue: bool,
    },
    /// Re-project raw_objects into canonical objects offline (zero upstream HTTP calls).
    Reproject {
        /// Museum source id ('nasm', 'smg', 'va', 'aic', 'cma') or 'all'.
        #[arg(long, default_value = "all")]
        source: String,
    },
    /// Compute pgvector embeddings for similar-works discovery.
    Embed {
        /// Museum source id or 'all'.
        #[arg(long, default_value = "all")]
        source: String,
        /// Recompute embeddings even if already populated.
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// Run database migrations.
    Migrate,
}

#[derive(Subcommand, Debug)]
enum FixturesAction {
    /// Pull golden JSON fixtures from upstream museum APIs into tests/fixtures/.
    Pull {
        /// Museum source id ('nasm', 'smg', 'va', 'aic') or 'all'.
        #[arg(long, default_value = "all")]
        source: String,
        /// Number of fixtures per museum.
        #[arg(long, default_value_t = 15)]
        count: usize,
        /// Output directory root.
        #[arg(long, default_value = "tests/fixtures")]
        out_dir: std::path::PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Fixtures {
            action:
                FixturesAction::Pull {
                    source,
                    count,
                    out_dir,
                },
        } => {
            fixtures::pull_fixtures(&source, count, &out_dir).await?;
        }
        Commands::Migrate => {
            let pool = connect(&cli.database_url).await?;
            run_migrations(&pool).await?;
            println!("Migrations applied successfully.");
        }
        Commands::Sync {
            source,
            mode,
            limit,
            enqueue,
        } => {
            let pool = connect(&cli.database_url).await?;
            run_migrations(&pool).await?;

            let parsed_mode = IngestionMode::parse_str(&mode)
                .ok_or_else(|| anyhow::anyhow!("Invalid mode '{mode}'. Use backfill or delta."))?;

            let targets: Vec<&str> = match source.as_str() {
                "all" => vec![
                    "nasm", "nmah", "chndm", "nmnh", "met", "mia", "aic", "va", "smg", "cma",
                ],
                "nasm" | "nmah" | "chndm" | "nmnh" | "met" | "mia" | "smg" | "va" | "aic"
                | "cma" => vec![source.as_str()],
                other => anyhow::bail!("Unknown source '{other}'"),
            };

            for src in targets {
                if enqueue {
                    let job_type = match parsed_mode {
                        IngestionMode::Backfill => "sync_backfill",
                        _ => "sync_delta",
                    };
                    let payload = match limit {
                        Some(n) => json!({ "limit": n }),
                        None => json!({}),
                    };
                    let id = enqueue_job(&pool, job_type, Some(src), payload, None).await?;
                    println!("Enqueued {job_type} job #{id} for source '{src}'");
                } else {
                    let summary = run_sync(&pool, src, parsed_mode, limit).await?;
                    println!(
                        "Sync [{src}] complete: fetched={}, inserted={}, updated={}, unchanged={}, failed={}, archived={}",
                        summary.fetched,
                        summary.inserted,
                        summary.updated,
                        summary.unchanged,
                        summary.failed,
                        summary.archived
                    );
                }
            }
        }
        Commands::Reproject { source } => {
            let pool = connect(&cli.database_url).await?;
            run_migrations(&pool).await?;
            let filter = if source == "all" {
                None
            } else {
                Some(source.as_str())
            };
            let summary = run_reproject(&pool, filter).await?;
            println!(
                "Reproject [{source}] complete: processed={}, updated={}, failed={}",
                summary.processed, summary.updated, summary.failed
            );
        }
        Commands::Embed { source, force } => {
            let pool = connect(&cli.database_url).await?;
            run_migrations(&pool).await?;
            let filter = if source == "all" {
                None
            } else {
                Some(source.as_str())
            };
            let count = run_embed(&pool, filter, force).await?;
            println!("Embed [{source}] complete: updated={count}");
        }
    }

    Ok(())
}
