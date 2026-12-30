use crate::http::RateLimitedClient;
use curio_core::{
    clean_dimensions, collapse_ws, compute_quality_score, group_attributes, map_license,
    normalize_title, parse_date_range, sanitize_alt_text, sanitize_media_url, sanitize_rich_text,
    CanonicalMaker, CanonicalMedia, CanonicalObject, CanonicalTag, IngestionMode, MediaKind,
    NormalizeError, RawBatch, RawRecord, SourceConnector, SourceError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

const CMA_API_URL: &str = "https://openaccess-api.clevelandart.org/api/artworks/";
const PAGE_SIZE: usize = 100;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CmaCursor {
    skip: usize,
}

pub struct CmaConnector {
    http: RateLimitedClient,
}

impl CmaConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: RateLimitedClient::new(rate_limit_rps)?,
        })
    }
}

fn parse_dim_int(v: Option<&Value>) -> Option<i32> {
    let val = v?;
    val.as_i64()
        .map(|n| n as i32)
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<i32>().ok()))
}

#[async_trait::async_trait]
impl SourceConnector for CmaConnector {
    fn source_id(&self) -> &'static str {
        "cma"
    }

    async fn fetch_batch(
        &self,
        mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let cur: CmaCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => CmaCursor { skip: 0 },
        };

        let url = match mode {
            IngestionMode::Delta => format!(
                "{CMA_API_URL}?skip={}&limit={PAGE_SIZE}&recently_acquired=true",
                cur.skip
            ),
            _ => format!("{CMA_API_URL}?skip={}&limit={PAGE_SIZE}", cur.skip),
        };

        let body: Value = self
            .http
            .get(&url)
            .await?
            .json()
            .await
            .map_err(|e| SourceError::Parse(e.to_string()))?;

        let data = body
            .get("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let records: Vec<RawRecord> = data
            .into_iter()
            .filter_map(|item| {
                let id = item
                    .get("id")
                    .and_then(|v| {
                        v.as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_str().map(String::from))
                    })?;
                Some(RawRecord {
                    external_id: id,
                    payload: item,
                })
            })
            .collect();

        let total = body
            .pointer("/info/total")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;

        let next_skip = cur.skip + records.len();
        let next_cursor = if records.is_empty() || next_skip >= total {
            None
        } else {
            Some(serde_json::to_value(CmaCursor { skip: next_skip }).unwrap())
        };

        Ok(RawBatch {
            records,
            next_cursor,
        })
    }

    fn normalize(&self, raw: &Value) -> Result<CanonicalObject, NormalizeError> {
        let external_id = raw
            .get("id")
            .and_then(|v| {
                v.as_i64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(String::from))
            })
            .ok_or(NormalizeError::MissingField("id"))?;

        let object_type = raw
            .get("type")
            .and_then(Value::as_str)
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let tombstone = raw.get("tombstone").and_then(Value::as_str);
        let descriptors: Vec<&str> = tombstone.into_iter().collect();

        let (title, is_fallback_title) = normalize_title(
            raw.get("title").and_then(Value::as_str),
            object_type.as_deref(),
            &descriptors,
        );

        let accession = raw.get("accession_number").and_then(Value::as_str);
        let source_url = raw
            .get("url")
            .and_then(Value::as_str)
            .and_then(sanitize_media_url)
            .unwrap_or_else(|| {
                if let Some(acc) = accession {
                    format!("https://www.clevelandart.org/art/{acc}")
                } else {
                    format!("https://www.clevelandart.org/art/{external_id}")
                }
            });

        let explicit_start = raw
            .get("creation_date_earliest")
            .and_then(Value::as_i64)
            .map(|n| n as i32);
        let explicit_end = raw
            .get("creation_date_latest")
            .and_then(Value::as_i64)
            .map(|n| n as i32);
        let (display_date, year_start, year_end) = parse_date_range(
            raw.get("creation_date").and_then(Value::as_str),
            explicit_start,
            explicit_end,
        );

        let summary = raw
            .get("description")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                raw.get("did_you_know")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
            })
            .or(tombstone)
            .and_then(sanitize_rich_text);

        let medium = raw
            .get("technique")
            .and_then(Value::as_str)
            .map(collapse_ws)
            .filter(|s| !s.is_empty());

        let dimensions_display = raw
            .get("measurements")
            .and_then(Value::as_str)
            .and_then(clean_dimensions);

        // License
        let share_status = raw.get("share_license_status").and_then(Value::as_str);
        let copyright = raw.get("copyright").and_then(Value::as_str);
        let license = map_license(share_status.or(copyright), None);
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers = Vec::new();
        let mut seen_makers = HashSet::new();
        if let Some(arr) = raw.get("creators").and_then(Value::as_array) {
            for c in arr {
                let raw_name = c
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| {
                        c.get("description")
                            .and_then(Value::as_str)
                            .map(|d| d.split('(').next().unwrap_or(d))
                    });
                let Some(name) = raw_name.map(collapse_ws).filter(|s| !s.is_empty()) else {
                    continue;
                };
                if !seen_makers.insert(name.to_ascii_lowercase()) {
                    continue;
                }
                let role = c
                    .get("role")
                    .and_then(Value::as_str)
                    .map(|s| collapse_ws(s).to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "artist".into());
                let qualifier = c
                    .get("qualifier")
                    .and_then(Value::as_str)
                    .map(collapse_ws)
                    .filter(|s| !s.is_empty());
                makers.push(CanonicalMaker {
                    sort_name: Some(name.clone()),
                    name,
                    role,
                    qualifier,
                    position: makers.len() as i16,
                });
            }
        }

        // Media (primary web/print JPEG + alternate_images + Sketchfab 3D model)
        let mut media = Vec::new();
        let mut has_primary_image = false;
        let mut has_3d_model = false;

        if let Some(images) = raw.get("images") {
            let chosen = images
                .get("web")
                .filter(|v| v.get("url").and_then(Value::as_str).is_some())
                .or_else(|| images.get("print"));
            if let Some(img) = chosen
                && let Some(url) = img
                    .get("url")
                    .and_then(Value::as_str)
                    .and_then(sanitize_media_url)
            {
                has_primary_image = true;
                media.push(CanonicalMedia {
                    kind: MediaKind::DirectImage,
                    url,
                    iiif_base_url: None,
                    alt_text: sanitize_alt_text(tombstone, &title),
                    width: parse_dim_int(img.get("width")),
                    height: parse_dim_int(img.get("height")),
                    license,
                    is_primary: true,
                    position: 0,
                });
            }
        }

        if let Some(alts) = raw.get("alternate_images").and_then(Value::as_array) {
            for alt in alts {
                let chosen = alt
                    .get("web")
                    .filter(|v| v.get("url").and_then(Value::as_str).is_some())
                    .or_else(|| alt.get("print"));
                if let Some(img) = chosen
                    && let Some(url) = img
                        .get("url")
                        .and_then(Value::as_str)
                        .and_then(sanitize_media_url)
                {
                    let is_primary = !has_primary_image;
                    has_primary_image = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::DirectImage,
                        url,
                        iiif_base_url: None,
                        alt_text: sanitize_alt_text(
                            alt.get("annotation").and_then(Value::as_str),
                            &title,
                        ),
                        width: parse_dim_int(img.get("width")),
                        height: parse_dim_int(img.get("height")),
                        license,
                        is_primary,
                        position: media.len() as i16,
                    });
                }
            }
        }

        // Sketchfab 3D model
        let sketchfab_embed = raw
            .get("sketchfab_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|id| format!("https://sketchfab.com/models/{id}/embed"))
            .or_else(|| {
                raw.get("sketchfab_url")
                    .and_then(Value::as_str)
                    .and_then(sanitize_media_url)
            });

        if let Some(embed_url) = sketchfab_embed {
            has_3d_model = true;
            media.push(CanonicalMedia {
                kind: MediaKind::Model3d,
                url: embed_url,
                iiif_base_url: None,
                alt_text: sanitize_alt_text(Some("Interactive 3D model"), &title),
                width: None,
                height: None,
                license,
                is_primary: false,
                position: media.len() as i16,
            });
        }

        // Tags (culture, department, collection, support_materials)
        let mut tags = Vec::new();
        let mut seen_tags = HashSet::new();
        for (field, vocab) in [
            ("culture", "subject"),
            ("support_materials", "aat"),
            ("artists_tags", "subject"),
        ] {
            if let Some(arr) = raw.get(field).and_then(Value::as_array) {
                for v in arr.iter().filter_map(Value::as_str) {
                    let cleaned = collapse_ws(v).to_ascii_lowercase();
                    if !cleaned.is_empty() && seen_tags.insert(format!("{vocab}:{cleaned}")) {
                        tags.push(CanonicalTag {
                            tag: cleaned,
                            vocabulary: vocab.into(),
                        });
                    }
                }
            }
        }
        if let Some(dept) = raw.get("department").and_then(Value::as_str) {
            let cleaned = collapse_ws(dept).to_ascii_lowercase();
            if !cleaned.is_empty() && seen_tags.insert(format!("local:{cleaned}")) {
                tags.push(CanonicalTag {
                    tag: cleaned,
                    vocabulary: "local".into(),
                });
            }
        }

        // Attributes
        let mut attr_pairs = Vec::new();
        for (field, label) in [
            ("accession_number", "accession_number"),
            ("department", "department"),
            ("collection", "collection"),
            ("creditline", "credit_line"),
            ("current_location", "location"),
            ("find_spot", "find_spot"),
            ("legal_status", "legal_status"),
        ] {
            if let Some(val) = raw.get(field).and_then(Value::as_str) {
                attr_pairs.push((label.into(), val.into()));
            }
        }
        if let Some(cultures) = raw.get("culture").and_then(Value::as_array) {
            for c in cultures.iter().filter_map(Value::as_str) {
                attr_pairs.push(("culture".into(), c.into()));
            }
        }
        let attributes = group_attributes(attr_pairs);

        let quality_score = compute_quality_score(
            has_primary_image,
            has_3d_model,
            is_fallback_title,
            summary.as_deref(),
            year_start,
            !makers.is_empty(),
        );

        Ok(CanonicalObject {
            source_id: "cma".into(),
            external_id,
            source_url,
            title,
            object_type,
            display_date,
            year_start,
            year_end,
            summary,
            medium,
            dimensions_display,
            license,
            is_public_domain,
            has_primary_image,
            has_3d_model,
            quality_score,
            attributes,
            makers,
            media,
            tags,
        })
    }
}
