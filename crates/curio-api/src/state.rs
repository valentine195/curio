use bytes::Bytes;
use curio_db::{models::MediaLookupRow, PgPool};
use moka::future::Cache;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::{Mutex, OnceCell, Semaphore};
use uuid::Uuid;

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
    pub media_lookup_cache: Cache<Uuid, Option<MediaLookupRow>>,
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

        let media_lookup_cache = Cache::builder()
            .max_capacity(50_000)
            .time_to_live(Duration::from_secs(300))
            .build();

        let disk_cache = Arc::new(DiskLruCache::new(cache_dir, max_cache_bytes)?);

        Ok(Self {
            pool,
            http,
            media_lookup_cache,
            transcode_semaphore: Arc::new(Semaphore::new(transcode_permits.max(1))),
            inflight: Arc::new(Mutex::new(HashMap::new())),
            disk_cache,
        })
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
