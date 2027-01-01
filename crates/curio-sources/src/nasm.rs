use crate::http::RateLimitedClient;
use curio_core::{
    clean_dimensions, collapse_ws, compute_quality_score, group_attributes, map_license,
    normalize_title, parse_date_range, sanitize_alt_text, sanitize_media_url, CanonicalMaker,
    CanonicalMedia, CanonicalObject, CanonicalTag, IngestionMode, MediaKind, NormalizeError,
    RawBatch, RawRecord, SourceConnector, SourceError,
};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use tokio::sync::OnceCell;

const DEFAULT_BATCH_SIZE: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NasmCursor {
    shard_idx: usize,
    line_offset: usize,
}

/// Generic Smithsonian Open Access EDAN S3 NDJSON connector (supports `nasm`, `nmah`, `chndm`, `nmnh`, etc.).
pub struct NasmConnector {
    source_id: &'static str,
    index_urls: Vec<String>,
    require_online_media: bool,
    http: RateLimitedClient,
    shard_urls: OnceCell<Vec<String>>,
}

impl NasmConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Self::for_unit("nasm", rate_limit_rps)
    }

    pub fn for_unit(source_id: &'static str, rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Self::for_units(source_id, &[source_id], rate_limit_rps)
    }

    pub fn for_units(
        source_id: &'static str,
        units: &[&'static str],
        rate_limit_rps: f64,
    ) -> Result<Self, reqwest::Error> {
        let index_urls = units
            .iter()
            .map(|u| {
                format!(
                    "https://smithsonian-open-access.s3-us-west-2.amazonaws.com/metadata/edan/{u}/index.txt"
                )
            })
            .collect();
        Ok(Self {
            source_id,
            index_urls,
            require_online_media: source_id != "nasm",
            http: RateLimitedClient::new(rate_limit_rps)?,
            shard_urls: OnceCell::new(),
        })
    }

    async fn get_shards(&self) -> Result<&[String], SourceError> {
        let urls = self
            .shard_urls
            .get_or_try_init(|| async {
                let mut per_unit: Vec<Vec<String>> = Vec::with_capacity(self.index_urls.len());
                for url in &self.index_urls {
                    let text = self
                        .http
                        .get(url)
                        .await?
                        .text()
                        .await
                        .map_err(|e| SourceError::Http(e.to_string()))?;
                    let list: Vec<String> = text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(String::from)
                        .collect();
                    if !list.is_empty() {
                        per_unit.push(list);
                    }
                }
                // Round-robin interleave shards across units so bounded backfills sample each subunit evenly.
                let max_len = per_unit.iter().map(Vec::len).max().unwrap_or(0);
                let mut combined = Vec::new();
                for idx in 0..max_len {
                    for unit_shards in &per_unit {
                        if let Some(shard) = unit_shards.get(idx) {
                            combined.push(shard.clone());
                        }
                    }
                }
                if combined.is_empty() {
                    return Err(SourceError::Parse(format!(
                        "Empty Smithsonian {} S3 index.txt",
                        self.source_id
                    )));
                }
                Ok(combined)
            })
            .await?;
        Ok(urls.as_slice())
    }
}

fn has_edan_online_media(val: &Value) -> bool {
    val.pointer("/content/descriptiveNonRepeating/online_media/media")
        .and_then(Value::as_array)
        .is_some_and(|arr| !arr.is_empty())
}

#[async_trait::async_trait]
impl SourceConnector for NasmConnector {
    fn source_id(&self) -> &'static str {
        self.source_id
    }

    async fn fetch_batch(
        &self,
        _mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let shards = self.get_shards().await?;
        let mut cur: NasmCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => NasmCursor {
                shard_idx: 0,
                line_offset: 0,
            },
        };

        let mut records = Vec::with_capacity(DEFAULT_BATCH_SIZE);

        while cur.shard_idx < shards.len() && records.len() < DEFAULT_BATCH_SIZE {
            let shard_url = &shards[cur.shard_idx];
            let resp = self.http.get(shard_url).await?;
            let mut stream = resp.bytes_stream();
            let mut buf = Vec::<u8>::new();
            let mut line_no = 0usize;
            let mut reached_batch_limit = false;

            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| SourceError::Http(e.to_string()))?;
                buf.extend_from_slice(&chunk);
                while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if line_no < cur.line_offset {
                        line_no += 1;
                        continue;
                    }
                    line_no += 1;
                    if let Ok(val) = serde_json::from_str::<Value>(trimmed)
                        && let Some(ext_id) = val.get("id").and_then(Value::as_str)
                    {
                        if self.require_online_media && !has_edan_online_media(&val) {
                            continue;
                        }
                        records.push(RawRecord {
                            external_id: ext_id.to_string(),
                            payload: val,
                        });
                    }
                    if records.len() >= DEFAULT_BATCH_SIZE {
                        cur.line_offset = line_no;
                        reached_batch_limit = true;
                        break;
                    }
                }
                if reached_batch_limit {
                    break;
                }
            }

            if !reached_batch_limit {
                if !buf.is_empty() {
                    let trimmed = String::from_utf8_lossy(&buf).trim().to_string();
                    if !trimmed.is_empty() && line_no >= cur.line_offset {
                        if let Ok(val) = serde_json::from_str::<Value>(&trimmed)
                            && let Some(ext_id) = val.get("id").and_then(Value::as_str)
                            && (!self.require_online_media || has_edan_online_media(&val))
                        {
                            records.push(RawRecord {
                                external_id: ext_id.to_string(),
                                payload: val,
                            });
                        }
                    }
                }
                cur.shard_idx += 1;
                cur.line_offset = 0;
            }
        }

        let next_cursor = if cur.shard_idx >= shards.len() {
            None
        } else {
            Some(serde_json::to_value(cur).unwrap())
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

        let dnr = raw.pointer("/content/descriptiveNonRepeating");
        let freetext = raw.pointer("/content/freetext");
        let indexed = raw.pointer("/content/indexedStructured");

        let object_type = indexed
            .and_then(|v| v.get("object_type"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(Value::as_str)
            .or_else(|| {
                freetext
                    .and_then(|v| v.get("objectType"))
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(|o| o.get("content"))
                    .and_then(Value::as_str)
            })
            .map(|s| collapse_ws(s).to_ascii_lowercase());

        let raw_title = raw
            .get("title")
            .and_then(Value::as_str)
            .or_else(|| dnr.and_then(|v| v.pointer("/title/content")).and_then(Value::as_str));

        let (title, is_fallback_title) = normalize_title(raw_title, object_type.as_deref(), &[]);

        let source_url = dnr
            .and_then(|v| v.get("record_link"))
            .and_then(Value::as_str)
            .or_else(|| dnr.and_then(|v| v.get("guid")).and_then(Value::as_str))
            .and_then(sanitize_media_url)
            .unwrap_or_else(|| {
                if self.source_id == "nasm" {
                    format!("https://airandspace.si.edu/collection-objects/{external_id}")
                } else {
                    format!("https://collections.si.edu/search/detail/{external_id}")
                }
            });

        // Date
        let raw_date = freetext
            .and_then(|v| v.get("date"))
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|d| d.get("content"))
            .and_then(Value::as_str)
            .or_else(|| {
                indexed
                    .and_then(|v| v.get("date"))
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
            });
        let (display_date, year_start, year_end) = parse_date_range(raw_date, None, None);

        // Summary from freetext.notes (prefer Summary / Long Description)
        let mut summary_parts: Vec<String> = Vec::new();
        if let Some(notes) = freetext.and_then(|v| v.get("notes")).and_then(Value::as_array) {
            for note in notes {
                let label = note.get("label").and_then(Value::as_str).unwrap_or("");
                if let Some(content) = note.get("content").and_then(Value::as_str) {
                    let cleaned = collapse_ws(content);
                    if !cleaned.is_empty()
                        && (label.eq_ignore_ascii_case("Summary")
                            || label.eq_ignore_ascii_case("Long Description")
                            || label.eq_ignore_ascii_case("Physical Description")
                            || summary_parts.is_empty())
                    {
                        summary_parts.push(cleaned);
                        if summary_parts.len() >= 2 {
                            break;
                        }
                    }
                }
            }
        }
        let summary = if summary_parts.is_empty() {
            None
        } else {
            Some(summary_parts.join("\n\n"))
        };

        // Physical descriptions -> medium + dimensions + grouped attributes
        let mut materials: Vec<String> = Vec::new();
        let mut seen_mat: HashSet<String> = HashSet::new();
        let mut dims: Vec<String> = Vec::new();
        let mut attr_pairs: Vec<(String, String)> = Vec::new();

        if let Some(phys) = freetext
            .and_then(|v| v.get("physicalDescription"))
            .and_then(Value::as_array)
        {
            for item in phys {
                let label = item.get("label").and_then(Value::as_str).unwrap_or("Physical Description");
                let content = item.get("content").and_then(Value::as_str).unwrap_or("");
                let cleaned = collapse_ws(content);
                if cleaned.is_empty() {
                    continue;
                }
                if label.eq_ignore_ascii_case("Materials") || label.eq_ignore_ascii_case("Medium") {
                    if seen_mat.insert(cleaned.to_ascii_lowercase()) {
                        materials.push(cleaned.clone());
                    }
                } else if label.eq_ignore_ascii_case("Dimensions") {
                    if let Some(d) = clean_dimensions(&cleaned) {
                        dims.push(d);
                    }
                }
                attr_pairs.push((label.to_string(), cleaned));
            }
        }

        // Also capture creditLine, place, identifier into grouped attributes
        for section in ["creditLine", "place", "identifier", "dataSource"] {
            if let Some(arr) = freetext.and_then(|v| v.get(section)).and_then(Value::as_array) {
                for item in arr {
                    let label = item.get("label").and_then(Value::as_str).unwrap_or(section);
                    if let Some(content) = item.get("content").and_then(Value::as_str) {
                        attr_pairs.push((label.to_string(), content.to_string()));
                    }
                }
            }
        }

        let medium = if materials.is_empty() {
            None
        } else {
            Some(materials.join("; "))
        };
        let dimensions_display = if dims.is_empty() {
            None
        } else {
            Some(dims.join("; "))
        };
        let attributes = group_attributes(attr_pairs);

        // License
        let access = dnr
            .and_then(|v| v.pointer("/metadata_usage/access"))
            .and_then(Value::as_str);
        let license = map_license(access, None);
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers: Vec<CanonicalMaker> = Vec::new();
        if let Some(names) = freetext.and_then(|v| v.get("name")).and_then(Value::as_array) {
            for (idx, item) in names.iter().enumerate() {
                if let Some(name) = item.get("content").and_then(Value::as_str).map(collapse_ws)
                    && !name.is_empty()
                {
                    let role = item
                        .get("label")
                        .and_then(Value::as_str)
                        .map(|s| collapse_ws(s).to_ascii_lowercase())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "unknown".to_string());
                    makers.push(CanonicalMaker {
                        sort_name: Some(name.clone()),
                        name,
                        role,
                        qualifier: None,
                        position: idx as i16,
                    });
                }
            }
        }

        // Media (IDS images + Voyager 3D models)
        let mut media: Vec<CanonicalMedia> = Vec::new();
        let mut has_primary_image = false;
        let mut has_3d_model = false;

        if let Some(items) = dnr
            .and_then(|v| v.pointer("/online_media/media"))
            .and_then(Value::as_array)
        {
            for m in items {
                let mtype = m
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let content_url = m
                    .get("content")
                    .and_then(Value::as_str)
                    .and_then(sanitize_media_url);
                let Some(url) = content_url else {
                    continue;
                };

                let is_3d = mtype.contains("3d")
                    || url.contains("3d.si.edu")
                    || url.contains("3d-api.si.edu");

                let m_license = m
                    .pointer("/usage/access")
                    .and_then(Value::as_str)
                    .map(|s| map_license(Some(s), None))
                    .unwrap_or(license);

                let alt_text = sanitize_alt_text(
                    m.get("altTextAccessibility")
                        .and_then(Value::as_str)
                        .or_else(|| m.get("caption").and_then(Value::as_str)),
                    &title,
                );

                let width = m.get("width").and_then(Value::as_i64).map(|w| w as i32);
                let height = m.get("height").and_then(Value::as_i64).map(|h| h as i32);

                if is_3d {
                    has_3d_model = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::Model3d,
                        url,
                        iiif_base_url: None,
                        alt_text,
                        width: None,
                        height: None,
                        license: m_license,
                        is_primary: false,
                        position: media.len() as i16,
                    });
                } else {
                    let is_primary = !has_primary_image;
                    has_primary_image = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::DirectImage,
                        url,
                        iiif_base_url: None,
                        alt_text,
                        width,
                        height,
                        license: m_license,
                        is_primary,
                        position: media.len() as i16,
                    });
                }
            }
        }

        // Tags
        let mut tags: Vec<CanonicalTag> = Vec::new();
        let mut seen_tags: HashSet<String> = HashSet::new();
        if let Some(topics) = indexed
            .and_then(|v| v.get("topic"))
            .and_then(Value::as_array)
        {
            for t in topics {
                if let Some(s) = t.as_str().map(|s| collapse_ws(s).to_ascii_lowercase())
                    && !s.is_empty()
                    && seen_tags.insert(s.clone())
                {
                    tags.push(CanonicalTag {
                        tag: s,
                        vocabulary: "subject".into(),
                    });
                }
            }
        }

        let quality_score = compute_quality_score(
            has_primary_image,
            is_fallback_title,
            summary.as_deref(),
            year_start,
            !makers.is_empty(),
        );

        Ok(CanonicalObject {
            source_id: self.source_id.into(),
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
