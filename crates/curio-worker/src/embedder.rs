use anyhow::{Context, Result};
use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};
use std::path::PathBuf;

/// Local ONNX semantic embedder backed by quantized `BAAI/bge-small-en-v1.5` (384-dim).
/// Constructed lazily per embedding job and dropped afterward so idle RAM stays minimal.
pub struct LocalEmbedder {
    model: TextEmbedding,
}

impl LocalEmbedder {
    pub fn load() -> Result<Self> {
        let cache_dir = std::env::var("FASTEMBED_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("curio-fastembed-cache"));

        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("creating fastembed cache dir {}", cache_dir.display()))?;

        tracing::info!(
            model = "BGESmallENV15Q",
            cache_dir = %cache_dir.display(),
            "Loading local ONNX embedding model"
        );

        let options = TextInitOptions::new(EmbeddingModel::BGESmallENV15Q)
            .with_cache_dir(cache_dir)
            .with_show_download_progress(false);

        let model = TextEmbedding::try_new(options)
            .context("initializing fastembed BGESmallENV15Q model")?;

        Ok(Self { model })
    }

    pub fn embed_batch(&mut self, texts: Vec<String>) -> Result<Vec<Vec<f32>>> {
        self.model
            .embed(texts, Some(32))
            .context("computing local ONNX embeddings")
    }
}
