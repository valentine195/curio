use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LicenseType {
    Cc0,
    PublicDomain,
    CcBy,
    CcBySa,
    CcByNc,
    Restricted,
    Unknown,
}

impl LicenseType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cc0 => "cc0",
            Self::PublicDomain => "public_domain",
            Self::CcBy => "cc_by",
            Self::CcBySa => "cc_by_sa",
            Self::CcByNc => "cc_by_nc",
            Self::Restricted => "restricted",
            Self::Unknown => "unknown",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Cc0 => "CC0",
            Self::PublicDomain => "Public Domain",
            Self::CcBy => "CC BY",
            Self::CcBySa => "CC BY-SA",
            Self::CcByNc => "CC BY-NC",
            Self::Restricted => "In Copyright",
            Self::Unknown => "Rights Unknown",
        }
    }

    pub fn is_public_domain(&self) -> bool {
        matches!(self, Self::Cc0 | Self::PublicDomain)
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cc0" => Some(Self::Cc0),
            "public_domain" => Some(Self::PublicDomain),
            "cc_by" => Some(Self::CcBy),
            "cc_by_sa" => Some(Self::CcBySa),
            "cc_by_nc" => Some(Self::CcByNc),
            "restricted" => Some(Self::Restricted),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Iiif,
    DirectImage,
    Model3d,
}

impl MediaKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Iiif => "iiif",
            Self::DirectImage => "direct_image",
            Self::Model3d => "model_3d",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaStatus {
    Pending,
    Ready,
    Broken,
}

impl MediaStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Broken => "broken",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IngestionMode {
    Backfill,
    Delta,
    Reproject,
}

impl IngestionMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Backfill => "backfill",
            Self::Delta => "delta",
            Self::Reproject => "reproject",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "backfill" => Some(Self::Backfill),
            "delta" => Some(Self::Delta),
            "reproject" => Some(Self::Reproject),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Dead,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Dead => "dead",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalMaker {
    pub name: String,
    pub sort_name: Option<String>,
    pub role: String,
    pub qualifier: Option<String>,
    pub position: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalMedia {
    pub kind: MediaKind,
    pub url: String,
    pub iiif_base_url: Option<String>,
    pub alt_text: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub license: LicenseType,
    pub is_primary: bool,
    pub position: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CanonicalTag {
    pub tag: String,
    pub vocabulary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalObject {
    pub source_id: String,
    pub external_id: String,
    pub source_url: String,
    pub title: String,
    pub object_type: Option<String>,
    pub display_date: Option<String>,
    pub year_start: Option<i32>,
    pub year_end: Option<i32>,
    pub summary: Option<String>,
    pub medium: Option<String>,
    pub dimensions_display: Option<String>,
    pub license: LicenseType,
    pub is_public_domain: bool,
    pub has_primary_image: bool,
    pub has_3d_model: bool,
    pub quality_score: i16,
    pub attributes: serde_json::Value,
    pub makers: Vec<CanonicalMaker>,
    pub media: Vec<CanonicalMedia>,
    pub tags: Vec<CanonicalTag>,
}

#[derive(Debug, Clone)]
pub struct RawBatch {
    pub records: Vec<RawRecord>,
    /// `None` signals end of stream.
    pub next_cursor: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct RawRecord {
    pub external_id: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Error)]
pub enum SourceError {
    #[error("HTTP error: {0}")]
    Http(String),
    #[error("Rate limited (retry after {retry_after_secs:?}s): {message}")]
    RateLimited {
        retry_after_secs: Option<u64>,
        message: String,
    },
    #[error("Invalid cursor state: {0}")]
    InvalidCursor(String),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Error)]
pub enum NormalizeError {
    #[error("Missing required field: {0}")]
    MissingField(&'static str),
    #[error("Invalid payload: {0}")]
    InvalidPayload(String),
}

#[async_trait::async_trait]
pub trait SourceConnector: Send + Sync {
    fn source_id(&self) -> &'static str;

    /// Fetch the next batch of raw upstream records starting from `cursor`.
    async fn fetch_batch(
        &self,
        mode: IngestionMode,
        cursor: Option<serde_json::Value>,
    ) -> Result<RawBatch, SourceError>;

    /// Pure, deterministic mapping from raw JSON to canonical domain model.
    fn normalize(&self, raw: &serde_json::Value) -> Result<CanonicalObject, NormalizeError>;
}
