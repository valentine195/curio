use crate::state::{AppState, ProxyErrorKind, SingleflightResult};
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use curio_db::{models::MediaLookupRow, queue::enqueue_job, search::get_media_for_proxy};
use image::ImageFormat;
use serde::Deserialize;
use serde_json::json;
use std::io::Cursor;
use std::sync::Arc;
use tokio::sync::OnceCell;
use url::Url;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct MediaProxyQuery {
    pub w: Option<u32>,
    pub fmt: Option<String>,
}

/// Verifies that `raw_url` is HTTP(S) and its hostname is explicitly listed in `allowed_hosts`.
pub fn validate_allowed_url(raw_url: &str, allowed_hosts: &[String]) -> Result<Url, String> {
    let parsed = Url::parse(raw_url).map_err(|e| format!("Invalid upstream URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!("Disallowed URL scheme: {}", parsed.scheme()));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Missing host in upstream URL".to_string())?
        .to_ascii_lowercase();

    let allowed = allowed_hosts
        .iter()
        .any(|h| h.trim().eq_ignore_ascii_case(&host));
    if !allowed {
        return Err(format!("Host '{host}' is not in source allowlist"));
    }
    Ok(parsed)
}

pub async fn proxy_media(
    State(state): State<AppState>,
    Path(media_id): Path<Uuid>,
    Query(params): Query<MediaProxyQuery>,
) -> Response {
    let width = params.w.unwrap_or(800);
    if !matches!(width, 400 | 800 | 1600) {
        return (
            StatusCode::BAD_REQUEST,
            "Invalid width 'w'. Allowed values: 400, 800, 1600",
        )
            .into_response();
    }

    let fmt = params.fmt.as_deref().unwrap_or("webp").to_ascii_lowercase();
    if !matches!(fmt.as_str(), "webp" | "jpeg") {
        return (
            StatusCode::BAD_REQUEST,
            "Invalid format 'fmt'. Allowed values: webp, jpeg",
        )
            .into_response();
    }

    let content_type = if fmt == "webp" {
        "image/webp"
    } else {
        "image/jpeg"
    };
    let cache_key = format!("{media_id}_{width}.{fmt}");

    // 1. Check bounded disk LRU cache first
    if let Some(cached) = state.disk_cache.get(&cache_key).await {
        return build_image_response(cached, content_type, "HIT");
    }

    // 2. Singleflight coalescing for concurrent requests to the same (media_id, w, fmt)
    let cell: Arc<OnceCell<SingleflightResult>> = {
        let mut map = state.inflight.lock().await;
        map.entry(cache_key.clone())
            .or_insert_with(|| Arc::new(OnceCell::new()))
            .clone()
    };

    let state_clone = state.clone();
    let cache_key_clone = cache_key.clone();
    let fmt_clone = fmt.clone();
    let result = cell
        .get_or_init(|| async move {
            let res = fetch_and_transcode(&state_clone, media_id, width, &fmt_clone).await;
            if let Ok((ref bytes, _)) = res {
                let _ = state_clone.disk_cache.put(&cache_key_clone, bytes).await;
            }
            // Remove inflight entry once done
            let mut map = state_clone.inflight.lock().await;
            map.remove(&cache_key_clone);
            res
        })
        .await;

    match result {
        Ok((bytes, ct)) => build_image_response(bytes.clone(), ct, "MISS"),
        Err(ProxyErrorKind::NotFound) => (StatusCode::NOT_FOUND, "Media not found").into_response(),
        Err(ProxyErrorKind::Forbidden(msg)) => (StatusCode::FORBIDDEN, msg.clone()).into_response(),
        Err(ProxyErrorKind::BadGateway(msg)) => {
            (StatusCode::BAD_GATEWAY, msg.clone()).into_response()
        }
        Err(ProxyErrorKind::Internal(msg)) => {
            (StatusCode::INTERNAL_SERVER_ERROR, msg.clone()).into_response()
        }
    }
}

fn build_image_response(bytes: Bytes, content_type: &str, cache_status: &'static str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(content_type).unwrap_or(HeaderValue::from_static("image/webp")),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=604800, immutable"),
    );
    headers.insert("x-curio-cache", HeaderValue::from_static(cache_status));
    (StatusCode::OK, headers, bytes).into_response()
}

async fn resolve_media(state: &AppState, media_id: Uuid) -> Result<Option<MediaLookupRow>, String> {
    if let Some(cached) = state.media_lookup_cache.get(&media_id).await {
        return Ok(cached);
    }
    let row = get_media_for_proxy(&state.pool, media_id)
        .await
        .map_err(|e| e.to_string())?;
    state.media_lookup_cache.insert(media_id, row.clone()).await;
    Ok(row)
}

async fn fetch_and_transcode(
    state: &AppState,
    media_id: Uuid,
    width: u32,
    fmt: &str,
) -> SingleflightResult {
    let row = resolve_media(state, media_id)
        .await
        .map_err(ProxyErrorKind::Internal)?
        .ok_or(ProxyErrorKind::NotFound)?;

    if row.kind == "model_3d" {
        return Err(ProxyErrorKind::Forbidden(
            "3D models cannot be proxied through the image endpoint".into(),
        ));
    }

    let target_url = if row.kind == "iiif" {
        if let Some(ref base) = row.iiif_base_url {
            format!("{}/full/{width},/0/default.jpg", base.trim_end_matches('/'))
        } else {
            row.url.clone()
        }
    } else {
        row.url.clone()
    };

    // Strict SSRF check against source allowlist
    let validated = validate_allowed_url(&target_url, &row.allowed_media_hosts)
        .map_err(ProxyErrorKind::Forbidden)?;

    // Follow at most 3 redirects, validating each hop against allowed_media_hosts!
    let mut current_url = validated;
    let mut resp = None;
    for _ in 0..=3 {
        let r = state
            .http
            .get(current_url.clone())
            .send()
            .await
            .map_err(|e| ProxyErrorKind::BadGateway(format!("Upstream fetch failed: {e}")))?;

        if r.status().is_redirection() {
            let loc = r
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| ProxyErrorKind::BadGateway("Redirect missing Location".into()))?;
            let next = current_url
                .join(loc)
                .map_err(|e| ProxyErrorKind::BadGateway(format!("Invalid redirect URL: {e}")))?;
            current_url = validate_allowed_url(next.as_str(), &row.allowed_media_hosts)
                .map_err(ProxyErrorKind::Forbidden)?;
            continue;
        }
        resp = Some(r);
        break;
    }

    let resp = resp.ok_or_else(|| ProxyErrorKind::BadGateway("Too many redirects".into()))?;
    let status = resp.status();

    if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
        // Asynchronously enqueue a mark_media_broken job
        let pool = state.pool.clone();
        let src_id = row.source_id.clone();
        tokio::spawn(async move {
            if let Err(e) = enqueue_job(
                &pool,
                "mark_media_broken",
                Some(&src_id),
                json!({ "media_id": media_id.to_string() }),
                None,
            )
            .await
            {
                tracing::warn!(%media_id, error = %e, "Failed enqueueing mark_media_broken job");
            }
        });
        return Err(ProxyErrorKind::NotFound);
    }

    if !status.is_success() {
        return Err(ProxyErrorKind::BadGateway(format!(
            "Upstream returned HTTP {status}"
        )));
    }

    let raw_bytes = resp
        .bytes()
        .await
        .map_err(|e| ProxyErrorKind::BadGateway(format!("Failed reading upstream body: {e}")))?;

    // If IIIF already resized to `width` and caller asked for JPEG, return bytes directly!
    if row.kind == "iiif" && fmt == "jpeg" {
        return Ok((raw_bytes, "image/jpeg".to_string()));
    }

    // Resize/transcode inside spawn_blocking gated by transcode_semaphore
    let permit = state
        .transcode_semaphore
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| ProxyErrorKind::Internal(e.to_string()))?;

    let is_iiif = row.kind == "iiif";
    let fmt_owned = fmt.to_string();
    let (encoded, pigment) = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let img = image::load_from_memory(&raw_bytes)
            .map_err(|e| ProxyErrorKind::BadGateway(format!("Image decode error: {e}")))?;

        let resized = if !is_iiif && img.width() > width {
            let filter = if width <= 400 {
                image::imageops::FilterType::Triangle
            } else {
                image::imageops::FilterType::CatmullRom
            };
            img.resize(width, u32::MAX, filter)
        } else {
            img
        };

        let pigment = extract_dominant_pigment(&resized);

        let mut out = Cursor::new(Vec::new());
        let (target_fmt, ct) = if fmt_owned == "webp" {
            (ImageFormat::WebP, "image/webp".to_string())
        } else {
            (ImageFormat::Jpeg, "image/jpeg".to_string())
        };
        resized
            .write_to(&mut out, target_fmt)
            .map_err(|e| ProxyErrorKind::Internal(format!("Image encode error: {e}")))?;

        Ok::<((Bytes, String), (String, &'static str)), ProxyErrorKind>((
            (Bytes::from(out.into_inner()), ct),
            pigment,
        ))
    })
    .await
    .map_err(|e| ProxyErrorKind::Internal(e.to_string()))??;

    // Persist dominant pigment asynchronously if not yet recorded
    let pool = state.pool.clone();
    let (hex, family) = pigment;
    tokio::spawn(async move {
        let _ = sqlx::query(
            r#"
            UPDATE objects o
            SET dominant_hex = $1, color_family = $2
            FROM object_media m
            WHERE m.id = $3
              AND o.id = m.object_id
              AND m.is_primary = true
              AND o.dominant_hex IS NULL
            "#,
        )
        .bind(&hex)
        .bind(family)
        .bind(media_id)
        .execute(&pool)
        .await;
    });

    Ok(encoded)
}

/// Extracts a dominant pigment hex (`#rrggbb`) and archival color family from a decoded image.
pub fn extract_dominant_pigment(img: &image::DynamicImage) -> (String, &'static str) {
    let small = img.resize_exact(24, 24, image::imageops::FilterType::Nearest).to_rgb8();

    const FAMILIES: [&str; 8] = [
        "red", "ochre", "gold", "green", "teal", "blue", "indigo", "plum",
    ];
    let mut bucket_w = [0.0f64; 8];
    let mut bucket_r = [0.0f64; 8];
    let mut bucket_g = [0.0f64; 8];
    let mut bucket_b = [0.0f64; 8];

    let mut neut_w = 0.0f64;
    let mut neut_r = 0.0f64;
    let mut neut_g = 0.0f64;
    let mut neut_b = 0.0f64;

    for p in small.pixels() {
        let r = p[0] as f64 / 255.0;
        let g = p[1] as f64 / 255.0;
        let b = p[2] as f64 / 255.0;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let lum = (max + min) * 0.5;
        let sat = if delta < 1e-6 {
            0.0
        } else {
            delta / (1.0 - (2.0 * lum - 1.0).abs()).max(1e-6)
        };

        if sat >= 0.15 && (0.09..=0.91).contains(&lum) {
            let mut hue = if delta < 1e-6 {
                0.0
            } else if (max - r).abs() < 1e-6 {
                60.0 * (((g - b) / delta) % 6.0)
            } else if (max - g).abs() < 1e-6 {
                60.0 * (((b - r) / delta) + 2.0)
            } else {
                60.0 * (((r - g) / delta) + 4.0)
            };
            if hue < 0.0 {
                hue += 360.0;
            }

            let idx = if !(18.0..345.0).contains(&hue) {
                0 // red
            } else if hue < 42.0 {
                1 // ochre
            } else if hue < 72.0 {
                2 // gold
            } else if hue < 155.0 {
                3 // green
            } else if hue < 198.0 {
                4 // teal
            } else if hue < 238.0 {
                5 // blue
            } else if hue < 278.0 {
                6 // indigo
            } else {
                7 // plum
            };

            let w = sat * (1.0 - (lum - 0.5).abs() * 1.3).max(0.15);
            bucket_w[idx] += w;
            bucket_r[idx] += p[0] as f64 * w;
            bucket_g[idx] += p[1] as f64 * w;
            bucket_b[idx] += p[2] as f64 * w;
        } else if (0.06..=0.94).contains(&lum) {
            neut_w += 1.0;
            neut_r += p[0] as f64;
            neut_g += p[1] as f64;
            neut_b += p[2] as f64;
        }
    }

    let total_chrom: f64 = bucket_w.iter().sum();
    if total_chrom >= 8.0 {
        let mut best = 0usize;
        for i in 1..8 {
            if bucket_w[i] > bucket_w[best] {
                best = i;
            }
        }
        let w = bucket_w[best].max(1e-6);
        let r = (bucket_r[best] / w).round().clamp(0.0, 255.0) as u8;
        let g = (bucket_g[best] / w).round().clamp(0.0, 255.0) as u8;
        let b = (bucket_b[best] / w).round().clamp(0.0, 255.0) as u8;
        return (format!("#{r:02x}{g:02x}{b:02x}"), FAMILIES[best]);
    }

    if neut_w > 0.0 {
        let r = (neut_r / neut_w).round().clamp(0.0, 255.0) as u8;
        let g = (neut_g / neut_w).round().clamp(0.0, 255.0) as u8;
        let b = (neut_b / neut_w).round().clamp(0.0, 255.0) as u8;
        (format!("#{r:02x}{g:02x}{b:02x}"), "neutral")
    } else {
        ("#78716c".to_string(), "neutral")
    }
}

/// Scans cached `*_400.webp` thumbnails on disk and backfills `dominant_hex` / `color_family`
/// for objects that don't have one yet. Runs quietly in the background on API startup.
pub async fn backfill_colors_from_disk_cache(pool: curio_db::PgPool, cache_dir: std::path::PathBuf) {
    let entries = match std::fs::read_dir(&cache_dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("_400.webp"))
            })
            .take(5_000)
            .collect::<Vec<_>>(),
        Err(_) => return,
    };

    if entries.is_empty() {
        return;
    }

    let mut updated = 0usize;
    for path in entries {
        let Some(stem) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(uuid_str) = stem.strip_suffix("_400.webp") else {
            continue;
        };
        let Ok(media_id) = Uuid::parse_str(uuid_str) else {
            continue;
        };

        // Quick check if object already has a color
        let needs_color: Option<Uuid> = sqlx::query_scalar(
            r#"
            SELECT o.id
            FROM object_media m
            JOIN objects o ON o.id = m.object_id
            WHERE m.id = $1 AND m.is_primary = true AND o.dominant_hex IS NULL
            "#,
        )
        .bind(media_id)
        .fetch_optional(&pool)
        .await
        .ok()
        .flatten();

        let Some(obj_id) = needs_color else {
            continue;
        };

        let path_clone = path.clone();
        let extracted = tokio::task::spawn_blocking(move || {
            let bytes = std::fs::read(path_clone).ok()?;
            let img = image::load_from_memory(&bytes).ok()?;
            Some(extract_dominant_pigment(&img))
        })
        .await
        .ok()
        .flatten();

        if let Some((hex, family)) = extracted {
            if sqlx::query("UPDATE objects SET dominant_hex = $1, color_family = $2 WHERE id = $3")
                .bind(&hex)
                .bind(family)
                .bind(obj_id)
                .execute(&pool)
                .await
                .is_ok()
            {
                updated += 1;
            }
        }
    }

    if updated > 0 {
        tracing::info!(updated, "Backfilled dominant pigment colors from disk cache");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ssrf_allowlist_validation() {
        let allowed = vec!["ids.si.edu".to_string(), "www.artic.edu".to_string()];
        assert!(validate_allowed_url("https://ids.si.edu/ids/deliveryService?id=123", &allowed).is_ok());
        assert!(validate_allowed_url("http://169.254.169.254/latest/meta-data/", &allowed).is_err());
        assert!(validate_allowed_url("http://127.0.0.1:5432/", &allowed).is_err());
        assert!(validate_allowed_url("https://evil.example.com/a.jpg", &allowed).is_err());
        assert!(validate_allowed_url("file:///etc/passwd", &allowed).is_err());
    }
}
