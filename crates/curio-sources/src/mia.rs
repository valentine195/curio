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

const MIA_SEARCH_URL: &str = "https://search.artsmia.org/image:valid";
const PAGE_SIZE: usize = 100;
/// Elasticsearch default `index.max_result_window` on search.artsmia.org.
const MAX_OFFSET: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MiaCursor {
    from: usize,
}

pub struct MiaConnector {
    http: RateLimitedClient,
}

impl MiaConnector {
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
        .filter(|&n| n > 0)
        .or_else(|| {
            val.as_str()
                .and_then(|s| s.trim().parse::<i32>().ok())
                .filter(|&n| n > 0)
        })
}

fn extract_sketchfab_embed(link: &str) -> Option<String> {
    let trimmed = link.trim();
    if !trimmed.contains("sketchfab.com/models/") {
        return None;
    }
    if trimmed.ends_with("/embed") {
        return sanitize_media_url(trimmed);
    }
    let after = trimmed.split("sketchfab.com/models/").nth(1)?;
    let model_id = after.split(['/', '?', '#']).next()?.trim();
    if model_id.is_empty() {
        return None;
    }
    sanitize_media_url(&format!("https://sketchfab.com/models/{model_id}/embed"))
}

#[async_trait::async_trait]
impl SourceConnector for MiaConnector {
    fn source_id(&self) -> &'static str {
        "mia"
    }

    async fn fetch_batch(
        &self,
        _mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let cur: MiaCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => MiaCursor { from: 0 },
        };

        if cur.from >= MAX_OFFSET {
            return Ok(RawBatch {
                records: Vec::new(),
                next_cursor: None,
            });
        }

        let size = PAGE_SIZE.min(MAX_OFFSET - cur.from);
        let url = format!("{MIA_SEARCH_URL}?size={size}&from={}", cur.from);

        let body: Value = self
            .http
            .get(&url)
            .await?
            .json()
            .await
            .map_err(|e| SourceError::Parse(e.to_string()))?;

        let hits = body
            .pointer("/hits/hits")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let hit_count = hits.len();
        let records: Vec<RawRecord> = hits
            .into_iter()
            .filter_map(|hit| {
                let source = hit.get("_source").cloned()?;
                let id = source
                    .get("id")
                    .and_then(|v| {
                        v.as_i64()
                            .map(|n| n.to_string())
                            .or_else(|| v.as_str().map(String::from))
                    })
                    .or_else(|| hit.get("_id").and_then(Value::as_str).map(String::from))?;
                Some(RawRecord {
                    external_id: id,
                    payload: source,
                })
            })
            .collect();

        let next_from = cur.from + hit_count;
        let next_cursor = if hit_count == 0 || hit_count < size || next_from >= MAX_OFFSET {
            None
        } else {
            Some(serde_json::to_value(MiaCursor { from: next_from }).unwrap())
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
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or(NormalizeError::MissingField("id"))?;

        let object_type = raw
            .get("classification")
            .and_then(Value::as_str)
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                raw.get("object_name")
                    .and_then(Value::as_str)
                    .map(|s| collapse_ws(s).to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
            });

        let object_name = raw.get("object_name").and_then(Value::as_str);
        let descriptors: Vec<&str> = object_name.into_iter().collect();

        let (title, is_fallback_title) = normalize_title(
            raw.get("title").and_then(Value::as_str),
            object_type.as_deref(),
            &descriptors,
        );

        let source_url = format!("https://collections.artsmia.org/art/{external_id}");

        let (display_date, year_start, year_end) =
            parse_date_range(raw.get("dated").and_then(Value::as_str), None, None);

        let summary = raw
            .get("text")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                raw.get("related:artstories")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(|v| v.get("description"))
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| {
                raw.get("description")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
            })
            .and_then(sanitize_rich_text);

        let medium = raw
            .get("medium")
            .and_then(Value::as_str)
            .map(collapse_ws)
            .filter(|s| !s.is_empty());

        let dimensions_display = raw
            .get("dimension")
            .and_then(Value::as_str)
            .and_then(clean_dimensions);

        let rights_type = raw.get("rights_type").and_then(Value::as_str);
        let license = map_license(rights_type, None);
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers = Vec::new();
        if let Some(artist_raw) = raw.get("artist").and_then(Value::as_str) {
            let name = collapse_ws(artist_raw);
            if !name.is_empty() && !name.eq_ignore_ascii_case("unknown") {
                let role = raw
                    .get("role")
                    .and_then(Value::as_str)
                    .map(|s| collapse_ws(s).to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "artist".into());
                let qualifier = raw
                    .get("life_date")
                    .and_then(Value::as_str)
                    .map(collapse_ws)
                    .filter(|s| !s.is_empty());
                makers.push(CanonicalMaker {
                    sort_name: Some(name.clone()),
                    name,
                    role,
                    qualifier,
                    position: 0,
                });
            }
        }

        // Media (primary image from 1.api.artsmia.org + optional Sketchfab 3D model)
        let mut media = Vec::new();
        let mut has_primary_image = false;
        let mut has_3d_model = false;

        let image_valid = raw
            .get("image")
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case("valid"));

        if image_valid {
            let url = format!("https://1.api.artsmia.org/full/{external_id}.jpg");
            if let Some(clean_url) = sanitize_media_url(&url) {
                has_primary_image = true;
                media.push(CanonicalMedia {
                    kind: MediaKind::DirectImage,
                    url: clean_url,
                    iiif_base_url: None,
                    alt_text: sanitize_alt_text(object_name, &title),
                    width: parse_dim_int(raw.get("image_width")),
                    height: parse_dim_int(raw.get("image_height")),
                    license,
                    is_primary: true,
                    position: 0,
                });
            }
        }

        if let Some(models) = raw.get("related:3dmodels").and_then(Value::as_array) {
            for m in models {
                if let Some(link) = m.get("link").and_then(Value::as_str)
                    && let Some(embed_url) = extract_sketchfab_embed(link)
                {
                    has_3d_model = true;
                    media.push(CanonicalMedia {
                        kind: MediaKind::Model3d,
                        url: embed_url,
                        iiif_base_url: None,
                        alt_text: sanitize_alt_text(
                            m.get("title").and_then(Value::as_str),
                            &title,
                        ),
                        width: None,
                        height: None,
                        license,
                        is_primary: false,
                        position: media.len() as i16,
                    });
                }
            }
        }

        // Tags
        let mut tags = Vec::new();
        let mut seen_tags = HashSet::new();
        for (field, vocab) in [
            ("culture", "subject"),
            ("country", "subject"),
            ("continent", "subject"),
            ("style", "subject"),
            ("department", "local"),
            ("classification", "local"),
        ] {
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
            ("accession_number", "accession_number"),
            ("department", "department"),
            ("culture", "culture"),
            ("country", "country"),
            ("nationality", "nationality"),
            ("room", "location"),
            ("creditline", "credit_line"),
            ("provenance", "provenance"),
            ("signed", "inscriptions"),
            ("rights_type", "rights"),
        ] {
            if let Some(val) = raw.get(field).and_then(Value::as_str) {
                let cleaned = collapse_ws(val);
                if !cleaned.is_empty() {
                    attr_pairs.push((label.into(), cleaned));
                }
            }
        }
        let attributes = group_attributes(attr_pairs);

        let quality_score = compute_quality_score(
            has_primary_image,
            is_fallback_title,
            summary.as_deref(),
            year_start,
            !makers.is_empty(),
        );

        Ok(CanonicalObject {
            source_id: "mia".into(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_mia_record_with_3d_model() {
        let connector = MiaConnector::new(4.0).unwrap();
        let raw = json!({
            "id": 3520,
            "title": "The Doryphoros (after Polykleitos)",
            "medium": "Pentelic marble",
            "classification": "Sculpture",
            "dimension": "78 x 19 x 19 in. (198.12 x 48.26 x 48.26 cm)",
            "object_name": "Roman copy of a Greek bronze Figure",
            "culture": "Roman",
            "dated": "27 BCE–68 CE",
            "room": "G241",
            "role": "Artist",
            "creditline": "The John R. Van Derlip Fund",
            "accession_number": "86.6",
            "artist": "Copy of work attributed to Polykleitos",
            "life_date": "Greek, active 460–415 BCE",
            "department": "European Art",
            "rights_type": "Public Domain",
            "image": "valid",
            "image_width": 5428,
            "image_height": 7230,
            "related:3dmodels": [
                {
                    "title": "Mia's Doryphoros",
                    "link": "https://sketchfab.com/models/8a54983061b74de4bf8b7ca2aca25990"
                }
            ],
            "related:artstories": [
                {
                    "description": "<p>The ideal body, distilled down to numbers.</p>"
                }
            ]
        });

        let obj = connector.normalize(&raw).unwrap();
        assert_eq!(obj.source_id, "mia");
        assert_eq!(obj.external_id, "3520");
        assert_eq!(obj.source_url, "https://collections.artsmia.org/art/3520");
        assert_eq!(obj.title, "The Doryphoros (after Polykleitos)");
        assert_eq!(obj.object_type.as_deref(), Some("sculpture"));
        assert_eq!(obj.year_start, Some(-27));
        assert_eq!(obj.display_date.as_deref(), Some("27 BCE–68 CE"));
        assert!(obj.is_public_domain);
        assert!(obj.has_primary_image);
        assert!(obj.has_3d_model);
        assert_eq!(obj.makers.len(), 1);
        assert_eq!(obj.makers[0].name, "Copy of work attributed to Polykleitos");
        assert_eq!(obj.media.len(), 2);
        assert_eq!(obj.media[0].url, "https://1.api.artsmia.org/full/3520.jpg");
        assert_eq!(
            obj.media[1].url,
            "https://sketchfab.com/models/8a54983061b74de4bf8b7ca2aca25990/embed"
        );
        assert!(obj.summary.as_deref().unwrap().contains("ideal body"));
    }
}
