use bytes::Bytes;
use curio_core::format_pgvector;
use curio_db::{
    exhibitions::{ExhibitionDetailDto, ExhibitionsIndexResponse},
    models::MediaLookupRow,
    PgPool,
};
use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use moka::future::Cache;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime};
use tokio::sync::{Mutex, OnceCell, Semaphore};
use url::Url;
use uuid::Uuid;
use webauthn_rs::prelude::{Webauthn, WebauthnBuilder};

const BGE_QUERY_PREFIX: &str = "Represent this sentence for searching relevant passages: ";

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub public_base_url: String,
    pub cookie_secure: bool,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub apple_client_id: Option<String>,
    pub apple_team_id: Option<String>,
    pub apple_key_id: Option<String>,
    pub apple_private_key_pem: Option<String>,
}

impl AuthConfig {
    pub fn from_env() -> Self {
        let non_empty = |k: &str| {
            std::env::var(k)
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let public_base_url = non_empty("PUBLIC_BASE_URL")
            .unwrap_or_else(|| "https://curio.javalent.com".to_string())
            .trim_end_matches('/')
            .to_string();
        let cookie_secure = std::env::var("COOKIE_SECURE")
            .map(|v| !matches!(v.to_ascii_lowercase().as_str(), "false" | "0" | "no"))
            .unwrap_or_else(|_| public_base_url.starts_with("https://"));

        // Support `\n` escaped PEM keys in Kubernetes secrets
        let apple_private_key_pem = non_empty("APPLE_PRIVATE_KEY").map(|s| s.replace("\\n", "\n"));

        Self {
            public_base_url,
            cookie_secure,
            google_client_id: non_empty("GOOGLE_CLIENT_ID"),
            google_client_secret: non_empty("GOOGLE_CLIENT_SECRET"),
            apple_client_id: non_empty("APPLE_CLIENT_ID"),
            apple_team_id: non_empty("APPLE_TEAM_ID"),
            apple_key_id: non_empty("APPLE_KEY_ID"),
            apple_private_key_pem,
        }
    }

    pub fn google_enabled(&self) -> bool {
        self.google_client_id.is_some() && self.google_client_secret.is_some()
    }

    pub fn apple_enabled(&self) -> bool {
        self.apple_client_id.is_some()
            && self.apple_team_id.is_some()
            && self.apple_key_id.is_some()
            && self.apple_private_key_pem.is_some()
    }
}

pub type SingleflightResult = Result<(Bytes, String), ProxyErrorKind>;

#[derive(Debug, Clone)]
pub enum ProxyErrorKind {
    NotFound,
    Forbidden(String),
    BadGateway(String),
    Internal(String),
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub http: reqwest::Client,
    pub auth_config: Arc<AuthConfig>,
    pub webauthn: Arc<Webauthn>,
    pub media_lookup_cache: Cache<Uuid, Option<MediaLookupRow>>,
    pub query_embed_cache: Cache<String, String>,
    pub exhibitions_index_cache: Cache<&'static str, ExhibitionsIndexResponse>,
    pub exhibition_detail_cache: Cache<String, ExhibitionDetailDto>,
    pub query_embedder: Arc<OnceCell<Option<Arc<StdMutex<TextEmbedding>>>>>,
    pub transcode_semaphore: Arc<Semaphore>,
    pub inflight: Arc<Mutex<HashMap<String, Arc<OnceCell<SingleflightResult>>>>>,
    pub disk_cache: Arc<DiskLruCache>,
}

impl AppState {
    pub fn new(
        pool: PgPool,
        cache_dir: PathBuf,
        max_cache_bytes: u64,
        transcode_permits: usize,
    ) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent("Curio/2.0 (+https://curio.javalent.com)")
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        let auth_config = Arc::new(AuthConfig::from_env());
        let rp_origin_str = std::env::var("WEBAUTHN_RP_ORIGIN")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| auth_config.public_base_url.clone());
        let rp_origin = Url::parse(&rp_origin_str)?;
        let rp_id = std::env::var("WEBAUTHN_RP_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| rp_origin.host_str().map(str::to_string))
            .unwrap_or_else(|| "curio.javalent.com".to_string());
        let webauthn = Arc::new(
            WebauthnBuilder::new(&rp_id, &rp_origin)?
                .rp_name("Curio")
                .build()?,
        );

        let media_lookup_cache = Cache::builder()
            .max_capacity(50_000)
            .time_to_live(Duration::from_secs(300))
            .build();

        let query_embed_cache = Cache::builder()
            .max_capacity(2_000)
            .time_to_live(Duration::from_secs(3600))
            .build();

        let exhibitions_index_cache = Cache::builder()
            .max_capacity(2)
            .time_to_live(Duration::from_secs(300))
            .build();

        let exhibition_detail_cache = Cache::builder()
            .max_capacity(16)
            .time_to_live(Duration::from_secs(300))
            .build();

        let disk_cache = Arc::new(DiskLruCache::new(cache_dir, max_cache_bytes)?);

        Ok(Self {
            pool,
            http,
            auth_config,
            webauthn,
            media_lookup_cache,
            query_embed_cache,
            exhibitions_index_cache,
            exhibition_detail_cache,
            query_embedder: Arc::new(OnceCell::new()),
            transcode_semaphore: Arc::new(Semaphore::new(transcode_permits.max(1))),
            inflight: Arc::new(Mutex::new(HashMap::new())),
            disk_cache,
        })
    }

    /// Ensures the local ONNX query embedder (`BGESmallENV15Q`, 384-dim) is loaded.
    /// Returns `None` if initialization fails so keyword search still works seamlessly.
    pub async fn get_query_embedder(&self) -> Option<Arc<StdMutex<TextEmbedding>>> {
        self.query_embedder
            .get_or_init(|| async {
                tokio::task::spawn_blocking(|| {
                    let cache_dir = std::env::var("FASTEMBED_CACHE_DIR")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| std::env::temp_dir().join("curio-fastembed-cache"));
                    let _ = std::fs::create_dir_all(&cache_dir);
                    tracing::info!(
                        model = "BGESmallENV15Q",
                        cache_dir = %cache_dir.display(),
                        "Loading local ONNX query embedder for hybrid search"
                    );
                    let opts = TextInitOptions::new(EmbeddingModel::BGESmallENV15Q)
                        .with_cache_dir(cache_dir)
                        .with_show_download_progress(false);
                    match TextEmbedding::try_new(opts) {
                        Ok(model) => {
                            tracing::info!("Local ONNX query embedder ready");
                            Some(Arc::new(StdMutex::new(model)))
                        }
                        Err(e) => {
                            tracing::warn!(error = %e, "Failed loading query embedder; falling back to keyword search");
                            None
                        }
                    }
                })
                .await
                .ok()
                .flatten()
            })
            .await
            .clone()
    }

    /// Embeds a search query into a 384-dim pgvector literal with an in-memory LRU cache.
    pub async fn embed_query_cached(&self, raw_q: &str) -> Option<String> {
        let normalized = raw_q.trim().to_ascii_lowercase();
        if normalized.chars().count() < 3 {
            return None;
        }
        if let Some(cached) = self.query_embed_cache.get(&normalized).await {
            return Some(cached);
        }
        let embedder = self.get_query_embedder().await?;
        let prompt = format!("{BGE_QUERY_PREFIX}{normalized}");
        let vec = tokio::task::spawn_blocking(move || {
            let mut guard = embedder.lock().ok()?;
            guard.embed(vec![prompt], None).ok()?.into_iter().next()
        })
        .await
        .ok()
        .flatten()?;

        let lit = format_pgvector(&vec);
        self.query_embed_cache.insert(normalized, lit.clone()).await;
        Some(lit)
    }
}

/// Bounded on-disk LRU cache using file modification times for eviction.
pub struct DiskLruCache {
    dir: PathBuf,
    max_bytes: u64,
    current_bytes: Arc<AtomicU64>,
    evict_running: Arc<AtomicBool>,
}

impl DiskLruCache {
    pub fn new(dir: PathBuf, max_bytes: u64) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let initial_bytes = scan_dir_bytes(&dir);
        Ok(Self {
            dir,
            max_bytes,
            current_bytes: Arc::new(AtomicU64::new(initial_bytes)),
            evict_running: Arc::new(AtomicBool::new(false)),
        })
    }

    fn key_path(&self, key: &str) -> PathBuf {
        let safe: String = key
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.dir.join(safe)
    }

    pub async fn get(&self, key: &str) -> Option<Bytes> {
        let path = self.key_path(key);
        let bytes = tokio::fs::read(&path).await.ok()?;
        // Touch file mtime asynchronously so cache hits don't block on disk metadata writes
        let p = path.clone();
        tokio::task::spawn_blocking(move || {
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .open(&p)
                .and_then(|f| f.set_modified(SystemTime::now()));
        });
        Some(Bytes::from(bytes))
    }

    pub async fn put(&self, key: &str, data: &[u8]) -> std::io::Result<()> {
        let path = self.key_path(key);
        let tmp_path = path.with_extension(format!("{}.tmp", Uuid::new_v4().simple()));
        tokio::fs::write(&tmp_path, data).await?;
        tokio::fs::rename(&tmp_path, &path).await?;

        let new_total = self
            .current_bytes
            .fetch_add(data.len() as u64, Ordering::Relaxed)
            .saturating_add(data.len() as u64);

        if new_total > self.max_bytes
            && self
                .evict_running
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
        {
            let dir = self.dir.clone();
            let max_bytes = self.max_bytes;
            let current_bytes = self.current_bytes.clone();
            let evict_running = self.evict_running.clone();
            tokio::task::spawn_blocking(move || {
                let remaining = evict_if_needed(&dir, max_bytes);
                current_bytes.store(remaining, Ordering::Relaxed);
                evict_running.store(false, Ordering::Release);
            });
        }
        Ok(())
    }
}

fn scan_dir_bytes(dir: &Path) -> u64 {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total: u64 = 0;
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn evict_if_needed(dir: &Path, max_bytes: u64) -> u64 {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total: u64 = 0;

    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            let size = meta.len();
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total = total.saturating_add(size);
            entries.push((path, size, mtime));
        }
    }

    if total <= max_bytes {
        return total;
    }

    // Evict oldest modified files first until under 90% of max_bytes
    entries.sort_by_key(|(_, _, mtime)| *mtime);
    let target = (max_bytes * 9) / 10;
    for (path, size, _) in entries {
        if total <= target {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
    total
}
