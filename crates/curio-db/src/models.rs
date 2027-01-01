use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct SourceRow {
    pub id: String,
    pub display_name: String,
    pub base_url: String,
    pub allowed_media_hosts: Vec<String>,
    pub rate_limit_rps: f64,
    pub enabled: bool,
    pub config: Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct IngestionRunRow {
    pub id: Uuid,
    pub source_id: String,
    pub mode: String,
    pub status: String,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub cursor_state: Option<Value>,
    pub fetched_count: i64,
    pub inserted_count: i64,
    pub updated_count: i64,
    pub unchanged_count: i64,
    pub failed_count: i64,
    pub archived_count: i64,
    pub error_summary: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize, Deserialize)]
pub struct IngestionJobRow {
    pub id: i64,
    pub job_type: String,
    pub source_id: Option<String>,
    pub payload: Value,
    pub status: String,
    pub attempts: i16,
    pub max_attempts: i16,
    pub run_after: DateTime<Utc>,
    pub locked_at: Option<DateTime<Utc>>,
    pub locked_by: Option<String>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RawObjectRow {
    pub id: Uuid,
    pub source_id: String,
    pub external_id: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectSummary {
    pub id: Uuid,
    pub source_id: String,
    pub source_name: String,
    pub external_id: String,
    pub title: String,
    pub object_type: Option<String>,
    pub display_date: Option<String>,
    pub year_start: Option<i32>,
    pub year_end: Option<i32>,
    pub license: String,
    pub is_public_domain: bool,
    pub has_primary_image: bool,
    pub has_3d_model: bool,
    pub quality_score: i16,
    pub primary_maker: Option<String>,
    pub primary_media_id: Option<Uuid>,
    pub primary_image_url: Option<String>,
    pub primary_alt_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MakerDto {
    pub id: Uuid,
    pub name: String,
    pub sort_name: Option<String>,
    pub role: String,
    pub qualifier: Option<String>,
    pub position: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaDto {
    pub id: Uuid,
    pub kind: String,
    pub url: String,
    pub proxy_url: Option<String>,
    pub proxy_url_400: Option<String>,
    pub proxy_url_800: Option<String>,
    pub proxy_url_1600: Option<String>,
    pub iiif_base_url: Option<String>,
    pub alt_text: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub license: String,
    pub is_primary: bool,
    pub position: i16,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagDto {
    pub tag: String,
    pub vocabulary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObjectDetail {
    pub id: Uuid,
    pub source_id: String,
    pub source_name: String,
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
    pub license: String,
    pub is_public_domain: bool,
    pub has_primary_image: bool,
    pub has_3d_model: bool,
    pub quality_score: i16,
    pub dominant_hex: Option<String>,
    pub color_family: Option<String>,
    pub attributes: Value,
    pub makers: Vec<MakerDto>,
    pub media: Vec<MediaDto>,
    pub tags: Vec<TagDto>,
    pub attribution_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacetBucket {
    pub value: String,
    pub label: Option<String>,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchFacets {
    pub sources: Vec<FacetBucket>,
    pub object_types: Vec<FacetBucket>,
    pub licenses: Vec<FacetBucket>,
    pub has_3d_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub items: Vec<ObjectSummary>,
    pub next_cursor: Option<String>,
    pub facets: SearchFacets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestItem {
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct MediaLookupRow {
    pub id: Uuid,
    pub object_id: Uuid,
    pub source_id: String,
    pub kind: String,
    pub url: String,
    pub iiif_base_url: Option<String>,
    pub status: String,
    pub allowed_media_hosts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceIngestionStatus {
    pub source_id: String,
    pub display_name: String,
    pub enabled: bool,
    pub object_count: i64,
    pub archived_count: i64,
    pub with_image_count: i64,
    pub with_3d_count: i64,
    pub total_media_count: i64,
    pub broken_media_count: i64,
    pub broken_media_pct: f64,
    pub latest_run: Option<IngestionRunRow>,
}
