use crate::http::RateLimitedClient;
use curio_core::{
    clean_dimensions, collapse_ws, compute_quality_score, group_attributes, map_license,
    normalize_title, parse_date_range, sanitize_alt_text, sanitize_media_url, sanitize_rich_text,
    CanonicalMaker, CanonicalMedia, CanonicalObject, CanonicalTag, IngestionMode, LicenseType,
    MediaKind, NormalizeError, RawBatch, RawRecord, SourceConnector, SourceError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VaCursor {
    page: usize,
}

pub struct VaConnector {
    http: RateLimitedClient,
}

impl VaConnector {
    pub fn new(rate_limit_rps: f64) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: RateLimitedClient::new(rate_limit_rps)?,
        })
    }
}

#[async_trait::async_trait]
impl SourceConnector for VaConnector {
    fn source_id(&self) -> &'static str {
        "va"
    }

    async fn fetch_batch(
        &self,
        _mode: IngestionMode,
        cursor: Option<Value>,
    ) -> Result<RawBatch, SourceError> {
        let cur: VaCursor = match cursor {
            Some(v) => serde_json::from_value(v)
                .map_err(|e| SourceError::InvalidCursor(e.to_string()))?,
            None => VaCursor { page: 1 },
        };

        let url = format!(
            "https://api.vam.ac.uk/v2/objects/search?page={}&page_size=100&data_profile=full",
            cur.page
        );

        let body: Value = self
            .http
            .get(&url)
            .await?
            .json()
            .await
            .map_err(|e| SourceError::Parse(e.to_string()))?;

        let items = body
            .get("records")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let records: Vec<RawRecord> = items
            .into_iter()
            .filter_map(|item| {
                let id = item.get("systemNumber").and_then(Value::as_str)?;
                Some(RawRecord {
                    external_id: id.to_string(),
                    payload: item,
                })
            })
            .collect();

        let pages = body
            .pointer("/info/pages")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;

        let next_cursor = if records.is_empty() || cur.page >= pages {
            None
        } else {
            Some(serde_json::to_value(VaCursor { page: cur.page + 1 }).unwrap())
        };

        Ok(RawBatch {
            records,
            next_cursor,
        })
    }

    fn normalize(&self, raw: &Value) -> Result<CanonicalObject, NormalizeError> {
        let external_id = raw
            .get("systemNumber")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(NormalizeError::MissingField("systemNumber"))?
            .to_string();

        let object_type = raw
            .get("objectType")
            .and_then(Value::as_str)
            .map(|s| collapse_ws(s).to_ascii_lowercase())
            .filter(|s| !s.is_empty());

        let brief_desc = raw.get("briefDescription").and_then(Value::as_str);
        let descriptors: Vec<&str> = brief_desc.into_iter().collect();

        let (title, is_fallback_title) = normalize_title(
            raw.get("_primaryTitle").and_then(Value::as_str),
            object_type.as_deref(),
            &descriptors,
        );

        let source_url = format!("https://collections.vam.ac.uk/item/{external_id}/");

        let (display_date, year_start, year_end) = parse_date_range(
            raw.get("_primaryDate").and_then(Value::as_str),
            None,
            None,
        );

        let summary = raw
            .get("summaryDescription")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .or(brief_desc)
            .and_then(sanitize_rich_text);

        let medium = raw
            .get("materialsAndTechniques")
            .and_then(Value::as_str)
            .map(collapse_ws)
            .filter(|s| !s.is_empty());

        // Dimensions
        let mut dims: Vec<String> = Vec::new();
        if let Some(dim_arr) = raw.get("dimensions").and_then(Value::as_array) {
            for d in dim_arr {
                let dim_type = d.get("dimension").and_then(Value::as_str).unwrap_or("");
                let val = d.get("value").and_then(Value::as_str).unwrap_or("");
                let unit = d.get("unit").and_then(Value::as_str).unwrap_or("");
                let combined = format!("{dim_type}: {val} {unit}");
                if let Some(cleaned) = clean_dimensions(&combined) {
                    dims.push(cleaned);
                }
            }
        }
        let dimensions_display = if dims.is_empty() {
            raw.get("dimensionsNote")
                .and_then(Value::as_str)
                .and_then(clean_dimensions)
        } else {
            Some(dims.join("; "))
        };

        // License (V&A metadata is CC0; images depend on copyright/public domain heuristics)
        let license = match year_end.or(year_start) {
            Some(y) if y <= 1925 => LicenseType::PublicDomain,
            Some(y) if y >= 1955 => LicenseType::Restricted,
            _ => map_license(
                raw.get("creditLine").and_then(Value::as_str),
                None,
            ),
        };
        let is_public_domain = license.is_public_domain();

        // Makers
        let mut makers = Vec::new();
        let mut seen_makers = HashSet::new();

        for arr_key in ["artistMakerPerson", "artistMakerOrganisations", "artistMakerPeople"] {
            if let Some(arr) = raw.get(arr_key).and_then(Value::as_array) {
                for m in arr {
                    let name = m
                        .pointer("/name/text")
                        .and_then(Value::as_str)
                        .map(collapse_ws)
                        .filter(|s| !s.is_empty());
                    let Some(name) = name else {
                        continue;
                    };
                    if !seen_makers.insert(name.to_ascii_lowercase()) {
                        continue;
                    }
                    let role = m
                        .pointer("/association/text")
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
        }

        if makers.is_empty()
            && let Some(name) = raw
                .pointer("/_primaryMaker/name")
                .and_then(Value::as_str)
                .map(collapse_ws)
                .filter(|s| !s.is_empty())
        {
            let role = raw
                .pointer("/_primaryMaker/association")
                .and_then(Value::as_str)
                .map(|s| collapse_ws(s).to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "maker".into());
            makers.push(CanonicalMaker {
                sort_name: Some(name.clone()),
                name,
                role,
                qualifier: None,
                position: 0,
            });
        }

        // Media (IIIF via framemark.vam.ac.uk)
        let mut media = Vec::new();
        let mut has_primary_image = false;

        let primary_iiif = raw
            .pointer("/_images/_iiif_image_base_url")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                raw.get("_primaryImageId")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|id| format!("https://framemark.vam.ac.uk/collections/{id}"))
            });

        if let Some(iiif_base) = primary_iiif {
            let direct_url = format!("{iiif_base}/full/800,/0/default.jpg");
            if let Some(valid_url) = sanitize_media_url(&direct_url) {
                has_primary_image = true;
                media.push(CanonicalMedia {
                    kind: MediaKind::Iiif,
                    url: valid_url,
                    iiif_base_url: Some(iiif_base),
                    alt_text: sanitize_alt_text(brief_desc, &title),
                    width: None,
                    height: None,
                    license,
                    is_primary: true,
                    position: 0,
                });
            }
        }

        // Tags (AAT / categories / materials / techniques)
        let mut tags = Vec::new();
        let mut seen_tags = HashSet::new();
        for (field, vocab) in [
            ("categories", "subject"),
            ("materials", "aat"),
            ("techniques", "aat"),
            ("styles", "aat"),
        ] {
            if let Some(arr) = raw.get(field).and_then(Value::as_array) {
                for item in arr {
                    if let Some(text) = item.get("text").and_then(Value::as_str) {
                        let cleaned = collapse_ws(text).to_ascii_lowercase();
                        if !cleaned.is_empty() && seen_tags.insert(format!("{vocab}:{cleaned}")) {
                            tags.push(CanonicalTag {
                                tag: cleaned,
                                vocabulary: vocab.into(),
                            });
                        }
                    }
                }
            }
        }

        // Attributes
        let mut attr_pairs = Vec::new();
        for (field, label) in [
            ("accessionNumber", "accession_number"),
            ("_primaryPlace", "place"),
            ("creditLine", "credit_line"),
            ("physicalDescription", "physical_description"),
        ] {
            if let Some(val) = raw.get(field).and_then(Value::as_str) {
                attr_pairs.push((label.into(), val.into()));
            }
        }
        if let Some(loc) = raw.pointer("/_currentLocation/displayName").and_then(Value::as_str) {
            attr_pairs.push(("location".into(), loc.into()));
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
            source_id: "va".into(),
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
