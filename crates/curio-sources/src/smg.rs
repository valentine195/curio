use crate::http::{RateLimitedClient, DEFAULT_USER_AGENT};
use curio_core::{
    clean_dimensions, collapse_ws, compute_quality_score, group_attributes, map_license,
    normalize_title, parse_date_range, sanitize_alt_text, sanitize_media_url, CanonicalMaker,
    CanonicalMedia, CanonicalObject, CanonicalTag, IngestionMode, MediaKind, NormalizeError,
    RawBatch, RawRecord, SourceConnector, SourceError,
};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

const SMG_IMAGE_CDN: &str = "https://coimages.sciencemuseumgroup.org.uk/";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SmgCursor {
    page: usize,
}

pub struct SmgConnector {
    http: RateLimitedClient,
    headers: HeaderMap,
}

impl SmgConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            ),
        );
        headers.insert(
            "x-curio-client",
            HeaderValue::from_static(DEFAULT_USER_AGENT),
        );
        Ok(Self {
            http: RateLimitedClient::new(rate_limit_rps)?,
            headers,
        })
    }
}

#[async_trait::async_trait]
impl SourceConnector for SmgConnector {
    fn source_id(&self) -> &'static str {
        "smg"
    }

    async fn fetch_batch(
        &self,
        _mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let cur: SmgCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => SmgCursor { page: 0 },
        };

        let url = format!(
            "https://collection.sciencemuseumgroup.org.uk/search/objects?page[number]={}&page[size]=50",
            cur.page
        );

        let body: Value = self
            .http
            .get_with_headers(&url, Some(&self.headers))
            .await?
            .json()
            .await
            .map_err(|e| SourceError::Parse(e.to_string()))?;

        let items = body
            .get("data")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let records: Vec<RawRecord> = items
            .into_iter()
            .filter_map(|item| {
                let id = item.get("id").and_then(Value::as_str)?;
                Some(RawRecord {
                    external_id: id.to_string(),
                    payload: item,
                })
            })
            .collect();

        let total_pages = body
            .pointer("/meta/total_pages")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;

        let next_cursor = if records.is_empty() || cur.page + 1 >= total_pages {
            None
        } else {
            Some(serde_json::to_value(SmgCursor { page: cur.page + 1 }).unwrap())
        };

        Ok(RawBatch {
            records,
            next_cursor,
        })
    }

    fn normalize(&self, raw: &Value) -> Result<CanonicalObject, NormalizeError> {
        let external_id = raw
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(NormalizeError::MissingField("id"))?
            .to_string();

        let attrs = raw.get("attributes").unwrap_or(raw);

        let object_type = attrs
            .get("name")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|n| n.get("value"))
            .and_then(Value::as_str)
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let raw_title = attrs
            .pointer("/summary/title")
            .and_then(Value::as_str)
            .or_else(|| {
                attrs
                    .get("title")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|t| t.get("value"))
                    .and_then(Value::as_str)
            });

        let (title, is_fallback_title) =
            normalize_title(raw_title, object_type.as_deref(), &[]);

        let source_url = raw
            .pointer("/links/self")
            .and_then(Value::as_str)
            .and_then(sanitize_media_url)
            .unwrap_or_else(|| {
                format!("https://collection.sciencemuseumgroup.org.uk/objects/{external_id}")
            });

        // Date
        let first_date = attrs
            .pointer("/creation/date")
            .and_then(Value::as_array)
            .and_then(|a| a.first());
        let raw_date = first_date.and_then(|d| d.get("value")).and_then(Value::as_str);
        let explicit_start = first_date
            .and_then(|d| d.get("from"))
            .and_then(|v| v.as_str().and_then(|s| s.parse::<i32>().ok()).or_else(|| v.as_i64().map(|n| n as i32)));
        let explicit_end = first_date
            .and_then(|d| d.get("to"))
            .and_then(|v| v.as_str().and_then(|s| s.parse::<i32>().ok()).or_else(|| v.as_i64().map(|n| n as i32)));
        let (display_date, year_start, year_end) =
            parse_date_range(raw_date, explicit_start, explicit_end);

        // Summary from description array
        let summary = attrs
            .get("description")
            .and_then(Value::as_array)
            .and_then(|arr| {
                let parts: Vec<String> = arr
                    .iter()
                    .filter_map(|d| d.get("value").and_then(Value::as_str))
                    .map(collapse_ws)
                    .filter(|s| !s.is_empty())
                    .take(2)
                    .collect();
                if parts.is_empty() {
                    None
                } else {
                    Some(parts.join("\n\n"))
                }
            });

        // Materials
        let medium = attrs
            .get("materials")
            .and_then(Value::as_array)
            .and_then(|arr| {
                let mut mats = Vec::new();
                let mut seen = HashSet::new();
                for m in arr {
                    if let Some(v) = m.as_str().or_else(|| m.get("value").and_then(Value::as_str)) {
                        let cleaned = collapse_ws(v);
                        if !cleaned.is_empty() && seen.insert(cleaned.to_ascii_lowercase()) {
                            mats.push(cleaned);
                        }
                    }
                }
                if mats.is_empty() {
                    None
                } else {
                    Some(mats.join("; "))
                }
            });

        // Dimensions
        let dimensions_display = attrs
            .pointer("/measurements/dimensions")
            .and_then(Value::as_array)
            .and_then(|arr| {
                // Prefer primary catalogue dimensions entry
                for d in arr {
                    if d.get("primary").and_then(Value::as_bool) == Some(true)
                        && let Some(v) = d.get("value").and_then(Value::as_str)
                        && let Some(cleaned) = clean_dimensions(v)
                    {
                        return Some(cleaned);
                    }
                }
                // Fallback to first clean dimension
                arr.iter()
                    .filter_map(|d| d.get("value").and_then(Value::as_str))
                    .find_map(clean_dimensions)
            });

        // License
        let legal_text = attrs
            .pointer("/legal/rights/0/usage_terms")
            .and_then(Value::as_str)
            .or_else(|| attrs.pointer("/legal/credit_line").and_then(Value::as_str));
        let license = map_license(legal_text, None);
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers = Vec::new();
        let mut seen_makers = HashSet::new();
        if let Some(arr) = attrs.pointer("/creation/maker").and_then(Value::as_array) {
            for m in arr {
                let name = m
                    .pointer("/summary/title")
                    .and_then(Value::as_str)
                    .or_else(|| {
                        m.get("name")
                            .and_then(Value::as_array)
                            .and_then(|a| a.first())
                            .and_then(|n| n.get("value"))
                            .and_then(Value::as_str)
                    })
                    .map(collapse_ws)
                    .filter(|s| !s.is_empty());
                let Some(name) = name else {
                    continue;
                };
                if !seen_makers.insert(name.to_ascii_lowercase()) {
                    continue;
                }
                let role = m
                    .pointer("/@link/role/0/value")
                    .and_then(Value::as_str)
                    .map(|s| collapse_ws(s).to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "maker".into());
                makers.push(CanonicalMaker {
                    sort_name: Some(name.clone()),
                    name,
                    role,
                    qualifier: None,
                    position: makers.len() as i16,
                });
            }
        }

        // Media (pick highest-res derivative from @processed)
        let mut media = Vec::new();
        let mut has_primary_image = false;
        if let Some(mm_arr) = attrs.get("multimedia").and_then(Value::as_array) {
            for mm in mm_arr {
                let processed = mm.get("@processed");
                let chosen = ["large", "medium", "small", "large_thumbnail"]
                    .iter()
                    .find_map(|k| processed.and_then(|p| p.get(*k)));
                let Some(deriv) = chosen else {
                    continue;
                };
                let Some(loc) = deriv.get("location").and_then(Value::as_str) else {
                    continue;
                };
                let full_url = if loc.starts_with("http://") || loc.starts_with("https://") {
                    loc.to_string()
                } else {
                    format!("{SMG_IMAGE_CDN}{}", loc.trim_start_matches('/'))
                };
                let Some(valid_url) = sanitize_media_url(&full_url) else {
                    continue;
                };

                let mut width = None;
                let mut height = None;
                if let Some(dims) = deriv
                    .pointer("/measurements/dimensions")
                    .and_then(Value::as_array)
                {
                    for d in dims {
                        let dim_name = d.get("dimension").and_then(Value::as_str).unwrap_or("");
                        let val = d.get("value").and_then(Value::as_i64).map(|n| n as i32);
                        if dim_name == "width" {
                            width = val;
                        } else if dim_name == "height" {
                            height = val;
                        }
                    }
                }

                let m_license = mm
                    .pointer("/legal/rights/0/usage_terms")
                    .and_then(Value::as_str)
                    .map(|s| map_license(Some(s), None))
                    .unwrap_or(license);

                let is_primary = !has_primary_image;
                has_primary_image = true;
                media.push(CanonicalMedia {
                    kind: MediaKind::DirectImage,
                    url: valid_url,
                    iiif_base_url: None,
                    alt_text: sanitize_alt_text(
                        mm.pointer("/summary/title").and_then(Value::as_str),
                        &title,
                    ),
                    width,
                    height,
                    license: m_license,
                    is_primary,
                    position: media.len() as i16,
                });
            }
        }

        // Tags from category
        let mut tags = Vec::new();
        let mut seen_tags = HashSet::new();
        if let Some(cats) = attrs.get("category").and_then(Value::as_array) {
            for c in cats {
                if let Some(name) = c.get("name").and_then(Value::as_str) {
                    let cleaned = collapse_ws(name).to_ascii_lowercase();
                    if !cleaned.is_empty() && seen_tags.insert(cleaned.clone()) {
                        tags.push(CanonicalTag {
                            tag: cleaned,
                            vocabulary: "subject".into(),
                        });
                    }
                }
            }
        }

        // Attributes
        let mut attr_pairs = Vec::new();
        if let Some(ids) = attrs.get("identifier").and_then(Value::as_array) {
            for id_obj in ids {
                if let Some(v) = id_obj.get("value").and_then(Value::as_str) {
                    let label = id_obj.get("type").and_then(Value::as_str).unwrap_or("identifier");
                    attr_pairs.push((label.into(), v.into()));
                }
            }
        }
        if let Some(places) = attrs.pointer("/creation/place").and_then(Value::as_array) {
            for p in places {
                if let Some(v) = p.pointer("/summary/title").and_then(Value::as_str) {
                    attr_pairs.push(("place".into(), v.into()));
                }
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
            source_id: "smg".into(),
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
