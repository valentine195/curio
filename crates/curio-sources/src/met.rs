use crate::http::RateLimitedClient;
use curio_core::{
    clean_dimensions, collapse_ws, compute_quality_score, group_attributes, map_license,
    normalize_title, parse_date_range, sanitize_alt_text, sanitize_media_url, CanonicalMaker,
    CanonicalMedia, CanonicalObject, CanonicalTag, IngestionMode, LicenseType, MediaKind,
    NormalizeError, RawBatch, RawRecord, SourceConnector, SourceError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use tokio::sync::OnceCell;

const MET_API_BASE: &str = "https://collectionapi.metmuseum.org/public/collection/v1";
const BATCH_SIZE: usize = 25;

/// Curated set of diverse Met departments interleaved round-robin so even bounded
/// backfills span paintings, armor, Egypt, Asia, music, photography, and antiquity.
const MET_DEPARTMENTS: &[u32] = &[11, 4, 10, 6, 18, 13, 14, 17, 19, 12, 1, 21];

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MetCursor {
    offset: usize,
}

pub struct MetConnector {
    http: RateLimitedClient,
    object_ids: OnceCell<Vec<u64>>,
}

impl MetConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: RateLimitedClient::new(rate_limit_rps)?,
            object_ids: OnceCell::new(),
        })
    }

    async fn get_object_ids(&self, mode: IngestionMode) -> Result<&[u64], SourceError> {
        let ids = self
            .object_ids
            .get_or_try_init(|| async {
                if mode == IngestionMode::Delta {
                    let since = (chrono::Utc::now() - chrono::Duration::days(14))
                        .format("%Y-%m-%d")
                        .to_string();
                    let url = format!("{MET_API_BASE}/objects?metadataDate={since}");
                    let body: Value = self
                        .http
                        .get(&url)
                        .await?
                        .json()
                        .await
                        .map_err(|e| SourceError::Parse(e.to_string()))?;
                    let list: Vec<u64> = body
                        .get("objectIDs")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                        .unwrap_or_default();
                    return Ok(list);
                }

                // Backfill: fetch IDs per department and interleave round-robin
                let mut dept_lists: Vec<Vec<u64>> = Vec::with_capacity(MET_DEPARTMENTS.len());
                for &dept_id in MET_DEPARTMENTS {
                    let url = format!("{MET_API_BASE}/objects?departmentIds={dept_id}");
                    match self.http.get(&url).await {
                        Ok(resp) => {
                            if let Ok(body) = resp.json::<Value>().await {
                                let ids: Vec<u64> = body
                                    .get("objectIDs")
                                    .and_then(Value::as_array)
                                    .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
                                    .unwrap_or_default();
                                if !ids.is_empty() {
                                    dept_lists.push(ids);
                                }
                            }
                        }
                        Err(e) => {
                            tracing::warn!(dept_id, error = %e, "Failed fetching Met department IDs");
                        }
                    }
                }

                let mut interleaved = Vec::new();
                let mut seen = HashSet::new();
                let max_len = dept_lists.iter().map(Vec::len).max().unwrap_or(0);
                for idx in 0..max_len {
                    for list in &dept_lists {
                        if let Some(&id) = list.get(idx)
                            && seen.insert(id)
                        {
                            interleaved.push(id);
                        }
                    }
                }

                if interleaved.is_empty() {
                    return Err(SourceError::Parse("No Met objectIDs returned".into()));
                }
                Ok(interleaved)
            })
            .await?;
        Ok(ids.as_slice())
    }
}

#[async_trait::async_trait]
impl SourceConnector for MetConnector {
    fn source_id(&self) -> &'static str {
        "met"
    }

    async fn fetch_batch(
        &self,
        mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let all_ids = self.get_object_ids(mode).await?;
        let cur: MetCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => MetCursor { offset: 0 },
        };

        if cur.offset >= all_ids.len() {
            return Ok(RawBatch {
                records: Vec::new(),
                next_cursor: None,
            });
        }

        let end = (cur.offset + BATCH_SIZE).min(all_ids.len());
        let slice = &all_ids[cur.offset..end];

        // Fetch sequentially (rate-limited to ~1 rps) and abort immediately on WAF/403 or 429
        // instead of silently burning through thousands of IDs while blocked.
        let mut records = Vec::with_capacity(slice.len());
        let mut consecutive_failures = 0usize;
        for &id in slice {
            let url = format!("{MET_API_BASE}/objects/{id}");
            match self.http.get(&url).await {
                Ok(resp) if resp.status().is_success() => {
                    consecutive_failures = 0;
                    if let Ok(val) = resp.json::<Value>().await
                        && val.get("objectID").is_some()
                    {
                        records.push(RawRecord {
                            external_id: id.to_string(),
                            payload: val,
                        });
                    }
                }
                Err(SourceError::RateLimited {
                    retry_after_secs,
                    message,
                }) => {
                    return Err(SourceError::RateLimited {
                        retry_after_secs,
                        message,
                    });
                }
                Err(SourceError::Http(msg)) if msg.contains("403") => {
                    return Err(SourceError::RateLimited {
                        retry_after_secs: Some(900),
                        message: format!("Met API blocked/challenged request ({msg})"),
                    });
                }
                Err(SourceError::Http(msg)) if msg.contains("404") => {
                    // Deleted/non-public Met object ID — safe to skip
                    consecutive_failures = 0;
                }
                Err(e) => {
                    consecutive_failures += 1;
                    tracing::warn!(id, error = %e, "Met object fetch failed");
                    if consecutive_failures >= 5 {
                        return Err(e);
                    }
                }
                Ok(resp) => {
                    let st = resp.status();
                    if st.as_u16() == 403 || st.as_u16() == 429 {
                        return Err(SourceError::RateLimited {
                            retry_after_secs: Some(900),
                            message: format!("Met API returned HTTP {st}"),
                        });
                    }
                }
            }
        }
        let next_cursor = if end >= all_ids.len() {
            None
        } else {
            Some(serde_json::to_value(MetCursor { offset: end }).unwrap())
        };

        Ok(RawBatch {
            records,
            next_cursor,
        })
    }

    fn normalize(&self, raw: &Value) -> Result<CanonicalObject, NormalizeError> {
        let external_id = raw
            .get("objectID")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(String::from))
            })
            .ok_or(NormalizeError::MissingField("objectID"))?;

        let object_type = raw
            .get("objectName")
            .and_then(Value::as_str)
            .or_else(|| raw.get("classification").and_then(Value::as_str))
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let medium_raw = raw.get("medium").and_then(Value::as_str);
        let culture_raw = raw.get("culture").and_then(Value::as_str);
        let descriptors: Vec<&str> = [medium_raw, culture_raw].into_iter().flatten().collect();

        let (title, is_fallback_title) = normalize_title(
            raw.get("title").and_then(Value::as_str),
            object_type.as_deref(),
            &descriptors,
        );

        let source_url = raw
            .get("objectURL")
            .and_then(Value::as_str)
            .and_then(sanitize_media_url)
            .unwrap_or_else(|| {
                format!("https://www.metmuseum.org/art/collection/search/{external_id}")
            });

        let explicit_start = raw
            .get("objectBeginDate")
            .and_then(Value::as_i64)
            .filter(|&y| y != 0)
            .map(|n| n as i32);
        let explicit_end = raw
            .get("objectEndDate")
            .and_then(Value::as_i64)
            .filter(|&y| y != 0)
            .map(|n| n as i32);
        let (display_date, year_start, year_end) = parse_date_range(
            raw.get("objectDate").and_then(Value::as_str),
            explicit_start,
            explicit_end,
        );

        let medium = medium_raw.map(collapse_ws).filter(|s| !s.is_empty());
        let dimensions_display = raw
            .get("dimensions")
            .and_then(Value::as_str)
            .and_then(clean_dimensions);

        let is_pd_flag = raw
            .get("isPublicDomain")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let license = if is_pd_flag {
            LicenseType::Cc0
        } else {
            map_license(raw.get("rightsAndReproduction").and_then(Value::as_str), Some(false))
        };
        let is_public_domain = license.is_public_domain();

        // Build a concise factual summary from culture/period/classification/creditLine
        let mut summary_parts = Vec::new();
        for field in ["department", "culture", "period", "dynasty", "creditLine"] {
            if let Some(s) = raw
                .get(field)
                .and_then(Value::as_str)
                .map(collapse_ws)
                .filter(|s| !s.is_empty())
            {
                summary_parts.push(s);
            }
        }
        let summary = if summary_parts.is_empty() {
            None
        } else {
            Some(summary_parts.join(" · "))
        };

        // Makers (constituents array, falling back to artistDisplayName)
        let mut makers = Vec::new();
        let mut seen_makers = HashSet::new();
        if let Some(arr) = raw.get("constituents").and_then(Value::as_array) {
            for c in arr {
                let Some(name) = c
                    .get("name")
                    .and_then(Value::as_str)
                    .map(collapse_ws)
                    .filter(|s| !s.is_empty())
                else {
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
                makers.push(CanonicalMaker {
                    sort_name: Some(name.clone()),
                    name,
                    role,
                    qualifier: None,
                    position: makers.len() as i16,
                });
            }
        }
        if makers.is_empty()
            && let Some(artist) = raw
                .get("artistDisplayName")
                .and_then(Value::as_str)
                .map(collapse_ws)
                .filter(|s| !s.is_empty())
        {
            let role = raw
                .get("artistRole")
                .and_then(Value::as_str)
                .map(|s| collapse_ws(s).to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "artist".into());
            let qualifier = raw
                .get("artistPrefix")
                .and_then(Value::as_str)
                .map(collapse_ws)
                .filter(|s| !s.is_empty());
            makers.push(CanonicalMaker {
                sort_name: Some(artist.clone()),
                name: artist,
                role,
                qualifier,
                position: 0,
            });
        }

        // Media (prefer web-large primaryImageSmall to avoid pulling 40MB originals, fallback to primaryImage)
        let mut media = Vec::new();
        let mut has_primary_image = false;
        let primary_url = raw
            .get("primaryImageSmall")
            .and_then(Value::as_str)
            .and_then(sanitize_media_url)
            .or_else(|| {
                raw.get("primaryImage")
                    .and_then(Value::as_str)
                    .and_then(sanitize_media_url)
            });

        if let Some(url) = primary_url {
            has_primary_image = true;
            media.push(CanonicalMedia {
                kind: MediaKind::DirectImage,
                url,
                iiif_base_url: None,
                alt_text: sanitize_alt_text(Some(&title), &title),
                width: None,
                height: None,
                license,
                is_primary: true,
                position: 0,
            });
        }

        if let Some(alts) = raw.get("additionalImages").and_then(Value::as_array) {
            for alt in alts.iter().take(8) {
                if let Some(url) = alt.as_str().and_then(sanitize_media_url) {
                    let is_primary = !has_primary_image;
                    has_primary_image = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::DirectImage,
                        url,
                        iiif_base_url: None,
                        alt_text: sanitize_alt_text(Some(&title), &title),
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
        if let Some(arr) = raw.get("tags").and_then(Value::as_array) {
            for t in arr {
                if let Some(term) = t.get("term").and_then(Value::as_str) {
                    let cleaned = collapse_ws(term).to_ascii_lowercase();
                    if !cleaned.is_empty() && seen_tags.insert(format!("aat:{cleaned}")) {
                        tags.push(CanonicalTag {
                            tag: cleaned,
                            vocabulary: "aat".into(),
                        });
                    }
                }
            }
        }
        for (field, vocab) in [("department", "local"), ("culture", "subject"), ("period", "subject")] {
            if let Some(val) = raw.get(field).and_then(Value::as_str) {
                let cleaned = collapse_ws(val).to_ascii_lowercase();
                if !cleaned.is_empty() && seen_tags.insert(format!("{vocab}:{cleaned}")) {
                    tags.push(CanonicalTag {
                        tag: cleaned,
                        vocabulary: vocab.into(),
                    });
                }
            }
        }

        // Attributes
        let mut attr_pairs = Vec::new();
        for (field, label) in [
            ("accessionNumber", "accession_number"),
            ("department", "department"),
            ("culture", "culture"),
            ("period", "period"),
            ("dynasty", "dynasty"),
            ("classification", "classification"),
            ("creditLine", "credit_line"),
            ("GalleryNumber", "gallery"),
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
            source_id: "met".into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_met_normalize_van_gogh() {
        let conn = MetConnector::new(5.0).unwrap();
        let raw = json!({
            "objectID": 436535,
            "isPublicDomain": true,
            "primaryImage": "https://images.metmuseum.org/CRDImages/ep/original/DP-42549-001.jpg",
            "primaryImageSmall": "https://images.metmuseum.org/CRDImages/ep/web-large/DP-42549-001.jpg",
            "additionalImages": [],
            "department": "European Paintings",
            "objectName": "Painting",
            "title": "Wheat Field with Cypresses",
            "artistDisplayName": "Vincent van Gogh",
            "artistRole": "Artist",
            "objectDate": "1889",
            "objectBeginDate": 1889,
            "objectEndDate": 1889,
            "medium": "Oil on canvas",
            "dimensions": "28 13/16 x 36 3/4 in.",
            "objectURL": "https://www.metmuseum.org/art/collection/search/436535",
            "tags": [{"term": "Cypresses"}, {"term": "Landscapes"}]
        });
        let obj = conn.normalize(&raw).unwrap();
        assert_eq!(obj.source_id, "met");
        assert_eq!(obj.external_id, "436535");
        assert_eq!(obj.title, "Wheat Field with Cypresses");
        assert!(obj.is_public_domain);
        assert!(obj.has_primary_image);
        assert_eq!(obj.year_start, Some(1889));
        assert_eq!(obj.makers[0].name, "Vincent van Gogh");
        assert!(obj.tags.iter().any(|t| t.tag == "cypresses"));
    }
}
