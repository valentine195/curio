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

const AIC_IIIF_URL: &str = "https://www.artic.edu/iiif/2";
const AIC_FIELDS: &str = "id,title,artist_title,artist_display,artist_titles,date_display,date_start,date_end,medium_display,dimensions,dimensions_detail,artwork_type_title,department_title,classification_title,classification_titles,is_public_domain,image_id,alt_image_ids,thumbnail,description,short_description,credit_line,place_of_origin,style_title,subject_titles,term_titles,material_titles,technique_titles,copyright_notice,api_link,updated_at";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AicCursor {
    page: usize,
}

pub struct AicConnector {
    http: RateLimitedClient,
}

impl AicConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: RateLimitedClient::new(rate_limit_rps)?,
        })
    }
}

fn extract_qualifier(artist_display: Option<&str>) -> Option<String> {
    let disp = artist_display?.trim();
    let lower = disp.to_ascii_lowercase();
    for q in [
        "Workshop of",
        "Attributed to",
        "After",
        "Circle of",
        "School of",
        "Follower of",
        "Manner of",
    ] {
        if lower.starts_with(&q.to_ascii_lowercase()) {
            return Some(q.to_string());
        }
    }
    None
}

#[async_trait::async_trait]
impl SourceConnector for AicConnector {
    fn source_id(&self) -> &'static str {
        "aic"
    }

    async fn fetch_batch(
        &self,
        mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let cur: AicCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => AicCursor { page: 1 },
        };

        let url = match mode {
            IngestionMode::Delta => format!(
                "https://api.artic.edu/api/v1/artworks/search?query[range][updated_at][gte]=now-7d/d&page={}&limit=100&fields={AIC_FIELDS}",
                cur.page
            ),
            _ => format!(
                "https://api.artic.edu/api/v1/artworks?page={}&limit=100&fields={AIC_FIELDS}",
                cur.page
            ),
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
                let id = item.get("id").and_then(Value::as_i64)?;
                Some(RawRecord {
                    external_id: id.to_string(),
                    payload: item,
                })
            })
            .collect();

        let total_pages = body
            .pointer("/pagination/total_pages")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;

        let next_cursor = if records.is_empty() || cur.page >= total_pages {
            None
        } else {
            Some(serde_json::to_value(AicCursor { page: cur.page + 1 }).unwrap())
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
            .get("artwork_type_title")
            .and_then(Value::as_str)
            .or_else(|| raw.get("classification_title").and_then(Value::as_str))
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let (title, is_fallback_title) = normalize_title(
            raw.get("title").and_then(Value::as_str),
            object_type.as_deref(),
            &[],
        );

        let source_url = format!("https://www.artic.edu/artworks/{external_id}");

        let explicit_start = raw.get("date_start").and_then(Value::as_i64).map(|n| n as i32);
        let explicit_end = raw.get("date_end").and_then(Value::as_i64).map(|n| n as i32);
        let (display_date, year_start, year_end) = parse_date_range(
            raw.get("date_display").and_then(Value::as_str),
            explicit_start,
            explicit_end,
        );

        let summary = raw
            .get("description")
            .and_then(Value::as_str)
            .or_else(|| raw.get("short_description").and_then(Value::as_str))
            .and_then(sanitize_rich_text);

        let medium = raw
            .get("medium_display")
            .and_then(Value::as_str)
            .map(collapse_ws)
            .filter(|s| !s.is_empty());

        let dimensions_display = raw
            .get("dimensions")
            .and_then(Value::as_str)
            .and_then(clean_dimensions);

        let is_pd_hint = raw.get("is_public_domain").and_then(Value::as_bool);
        let copyright = raw.get("copyright_notice").and_then(Value::as_str);
        let license = map_license(copyright, is_pd_hint);
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers = Vec::new();
        let artist_display = raw.get("artist_display").and_then(Value::as_str);
        let qualifier = extract_qualifier(artist_display);
        let mut seen_makers = HashSet::new();

        if let Some(arr) = raw.get("artist_titles").and_then(Value::as_array) {
            for (idx, a) in arr.iter().enumerate() {
                if let Some(name) = a.as_str().map(collapse_ws).filter(|s| !s.is_empty())
                    && seen_makers.insert(name.to_ascii_lowercase())
                {
                    makers.push(CanonicalMaker {
                        sort_name: Some(name.clone()),
                        name,
                        role: "artist".into(),
                        qualifier: if idx == 0 { qualifier.clone() } else { None },
                        position: makers.len() as i16,
                    });
                }
            }
        }
        if makers.is_empty()
            && let Some(name) = raw
                .get("artist_title")
                .and_then(Value::as_str)
                .map(collapse_ws)
                .filter(|s| !s.is_empty())
        {
            makers.push(CanonicalMaker {
                sort_name: Some(name.clone()),
                name,
                role: "artist".into(),
                qualifier,
                position: 0,
            });
        }

        // Media (IIIF Image API 2.0)
        let mut media = Vec::new();
        let mut has_primary_image = false;
        let thumb_alt = raw.pointer("/thumbnail/alt_text").and_then(Value::as_str);
        let thumb_w = raw.pointer("/thumbnail/width").and_then(Value::as_i64).map(|w| w as i32);
        let thumb_h = raw.pointer("/thumbnail/height").and_then(Value::as_i64).map(|h| h as i32);

        if let Some(img_id) = raw
            .get("image_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let iiif_base = format!("{AIC_IIIF_URL}/{img_id}");
            let direct_url = format!("{iiif_base}/full/843,/0/default.jpg");
            if let Some(valid_url) = sanitize_media_url(&direct_url) {
                has_primary_image = true;
                media.push(CanonicalMedia {
                    kind: MediaKind::Iiif,
                    url: valid_url,
                    iiif_base_url: Some(iiif_base),
                    alt_text: sanitize_alt_text(thumb_alt, &title),
                    width: thumb_w,
                    height: thumb_h,
                    license,
                    is_primary: true,
                    position: 0,
                });
            }
        }

        if let Some(alt_ids) = raw.get("alt_image_ids").and_then(Value::as_array) {
            for alt_id in alt_ids.iter().filter_map(Value::as_str) {
                let alt_id = alt_id.trim();
                if alt_id.is_empty() {
                    continue;
                }
                let iiif_base = format!("{AIC_IIIF_URL}/{alt_id}");
                let direct_url = format!("{iiif_base}/full/843,/0/default.jpg");
                if let Some(valid_url) = sanitize_media_url(&direct_url) {
                    let is_primary = !has_primary_image;
                    has_primary_image = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::Iiif,
                        url: valid_url,
                        iiif_base_url: Some(iiif_base),
                        alt_text: sanitize_alt_text(None, &title),
                        width: None,
                        height: None,
                        license,
                        is_primary,
                        position: media.len() as i16,
                    });
                }
            }
        }

        // Tags
        let mut tags = Vec::new();
        let mut seen_tags = HashSet::new();
        for (field, vocab) in [
            ("subject_titles", "subject"),
            ("classification_titles", "local"),
            ("material_titles", "aat"),
            ("technique_titles", "aat"),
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

        // Attributes
        let mut attr_pairs = Vec::new();
        for (field, label) in [
            ("department_title", "department"),
            ("place_of_origin", "place_of_origin"),
            ("credit_line", "credit_line"),
            ("style_title", "style"),
            ("copyright_notice", "copyright_notice"),
        ] {
            if let Some(val) = raw.get(field).and_then(Value::as_str) {
                attr_pairs.push((label.into(), val.into()));
            }
        }
        let attributes = group_attributes(attr_pairs);

        let quality_score = compute_quality_score(
            has_primary_image,
            false,
            is_fallback_title,
            summary.as_deref(),
            year_start,
            !makers.is_empty(),
        );

        Ok(CanonicalObject {
            source_id: "aic".into(),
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
            has_3d_model: false,
            quality_score,
            attributes,
            makers,
            media,
            tags,
        })
    }
}
