use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use curio_db::exhibitions::{
    build_exhibition_summary, daily_featured_slug, find_exhibition, get_exhibition_detail,
    list_community_galleries, ExhibitionsIndexResponse, CURATED_EXHIBITIONS,
};
use curio_db::search::{
    find_related_grouped, get_ingestion_status, get_object_by_id_or_external, search_objects,
    suggest as db_suggest, ObjectLookupResult, SearchQuery,
};
use curio_db::timeline::{get_timeline, TimelineQuery};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

pub async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => (StatusCode::OK, Json(json!({ "status": "ready" }))),
        Err(e) => {
            tracing::error!(error = %e, "Readiness check failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "status": "not_ready", "error": e.to_string() })),
            )
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ObjectsQueryParams {
    pub q: Option<String>,
    pub source: Option<String>,
    pub object_type: Option<String>,
    pub license: Option<String>,
    pub public_domain: Option<bool>,
    pub has_3d: Option<bool>,
    pub year_min: Option<i32>,
    pub year_max: Option<i32>,
    pub maker: Option<String>,
    pub tag: Option<String>,
    pub color: Option<String>,
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

pub async fn list_objects(
    State(state): State<AppState>,
    Query(params): Query<ObjectsQueryParams>,
) -> Response {
    let sources: Vec<String> = params
        .source
        .as_deref()
        .map(|s| {
            s.split(',')
                .map(|part| part.trim().to_ascii_lowercase())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let query_embedding = match params.q.as_deref() {
        Some(q) if q.trim().chars().count() >= 3 => state.embed_query_cached(q).await,
        _ => None,
    };

    let query = SearchQuery {
        q: params.q,
        sources,
        object_type: params.object_type,
        license: params.license,
        public_domain: params.public_domain,
        has_3d: params.has_3d,
        year_min: params.year_min,
        year_max: params.year_max,
        maker: params.maker,
        tag: params.tag,
        color: params.color,
        sort: params.sort,
        cursor: params.cursor,
        limit: params.limit.unwrap_or(24).clamp(1, 100),
        query_embedding,
    };

    match search_objects(&state.pool, &query).await {
        Ok(res) => (StatusCode::OK, Json(res)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Search query failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to query objects" })),
            )
                .into_response()
        }
    }
}

pub async fn get_object(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    match get_object_by_id_or_external(&state.pool, &id).await {
        Ok(Some(ObjectLookupResult::Found(detail))) => (StatusCode::OK, Json(detail)).into_response(),
        Ok(Some(ObjectLookupResult::LegacyRedirect { canonical_id })) => {
            let mut headers = HeaderMap::new();
            let loc = format!("/api/v1/objects/{canonical_id}");
            if let Ok(val) = HeaderValue::from_str(&loc) {
                headers.insert(header::LOCATION, val);
            }
            (
                StatusCode::MOVED_PERMANENTLY,
                headers,
                Json(json!({ "canonical_id": canonical_id })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Object not found" })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Object lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to fetch object" })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct RelatedParams {
    pub limit: Option<i64>,
    pub same_limit: Option<i64>,
    pub other_limit: Option<i64>,
    pub cross_museum: Option<bool>,
}

pub async fn related_objects(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(params): Query<RelatedParams>,
) -> Response {
    let other_limit = params
        .other_limit
        .or(params.limit)
        .unwrap_or(4)
        .clamp(1, 24);
    let same_limit = params.same_limit.unwrap_or(4).clamp(1, 24);
    let cross_museum = params.cross_museum.unwrap_or(true);

    match find_related_grouped(&state.pool, id, same_limit, other_limit).await {
        Ok(grouped) => {
            let items = if cross_museum {
                grouped.other_museums.clone()
            } else {
                let mut combined = grouped.same_museum.clone();
                combined.extend(grouped.other_museums.iter().cloned());
                combined
            };
            (
                StatusCode::OK,
                Json(json!({
                    "items": items,
                    "same_museum": grouped.same_museum,
                    "other_museums": grouped.other_museums,
                })),
            )
                .into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, %id, "Related objects query failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to fetch related objects" })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SuggestParams {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

pub async fn suggest(
    State(state): State<AppState>,
    Query(params): Query<SuggestParams>,
) -> Response {
    let q = params.q.unwrap_or_default();
    let limit = params.limit.unwrap_or(8).clamp(1, 20);
    match db_suggest(&state.pool, &q, limit).await {
        Ok(items) => (StatusCode::OK, Json(json!({ "items": items }))).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Suggest query failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to fetch suggestions" })),
            )
                .into_response()
        }
    }
}

pub async fn ingestion_status(State(state): State<AppState>) -> Response {
    match get_ingestion_status(&state.pool).await {
        Ok(sources) => (StatusCode::OK, Json(json!({ "sources": sources }))).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Ingestion status query failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to fetch ingestion status" })),
            )
                .into_response()
        }
    }
}

fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn strip_html_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Renders minimal OpenGraph / Twitter Card HTML for link-preview crawlers
/// (iMessage, Slack, Discord, X, etc.) hitting `/collections/{id}`.
pub async fn object_opengraph(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    let lookup = match get_object_by_id_or_external(&state.pool, &id).await {
        Ok(Some(ObjectLookupResult::Found(detail))) => Some(*detail),
        Ok(Some(ObjectLookupResult::LegacyRedirect { canonical_id })) => {
            match curio_db::search::fetch_object_detail_by_uuid(&state.pool, canonical_id).await {
                Ok(detail) => detail,
                Err(_) => None,
            }
        }
        _ => None,
    };

    let Some(obj) = lookup else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };

    let canonical_url = format!("https://curio.javalent.com/collections/{}", obj.id);
    let page_title = format!("{} — Curio", obj.title);

    let mut desc_parts: Vec<String> = Vec::new();
    if let Some(m) = obj.makers.first() {
        desc_parts.push(m.name.clone());
    }
    if let Some(ref d) = obj.display_date {
        desc_parts.push(d.clone());
    }
    desc_parts.push(obj.source_name.clone());
    if let Some(ref s) = obj.summary {
        let plain = strip_html_tags(s);
        if !plain.is_empty() {
            let snippet: String = plain.chars().take(180).collect();
            desc_parts.push(snippet);
        }
    }
    let description = desc_parts.join(" · ");

    let primary_img = obj
        .media
        .iter()
        .find(|m| m.kind != "model_3d" && m.status != "broken");

    let (image_meta, twitter_card) = if let Some(img) = primary_img {
        let img_url = format!("https://curio.javalent.com/media/{}?w=800&fmt=jpeg", img.id);
        let alt = escape_html(img.alt_text.as_deref().unwrap_or(&obj.title));
        (
            format!(
                r#"  <meta property="og:image" content="{img_url}">
  <meta property="og:image:alt" content="{alt}">
  <meta name="twitter:image" content="{img_url}">"#
            ),
            "summary_large_image",
        )
    } else {
        (String::new(), "summary")
    };

    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>{title_esc}</title>
  <link rel="canonical" href="{url_esc}">
  <meta name="description" content="{desc_esc}">
  <meta property="og:type" content="article">
  <meta property="og:site_name" content="Curio">
  <meta property="og:title" content="{og_title_esc}">
  <meta property="og:description" content="{desc_esc}">
  <meta property="og:url" content="{url_esc}">
{image_meta}
  <meta name="twitter:card" content="{twitter_card}">
  <meta name="twitter:title" content="{og_title_esc}">
  <meta name="twitter:description" content="{desc_esc}">
</head>
<body>
  <h1>{og_title_esc}</h1>
  <p>{desc_esc}</p>
  <p><a href="{url_esc}">View on Curio</a></p>
</body>
</html>"#,
        title_esc = escape_html(&page_title),
        og_title_esc = escape_html(&obj.title),
        desc_esc = escape_html(&description),
        url_esc = escape_html(&canonical_url),
        image_meta = image_meta,
        twitter_card = twitter_card,
    );

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    (StatusCode::OK, headers, html).into_response()
}

#[derive(Debug, Deserialize)]
pub struct TimelineParams {
    pub era: Option<String>,
    pub from: Option<i32>,
    pub to: Option<i32>,
    pub source: Option<String>,
    pub q: Option<String>,
    pub public_domain: Option<bool>,
    pub has_3d: Option<bool>,
    pub per_museum: Option<i64>,
}

pub async fn timeline(
    State(state): State<AppState>,
    Query(params): Query<TimelineParams>,
) -> Response {
    let sources: Vec<String> = params
        .source
        .as_deref()
        .map(|s| {
            s.split(',')
                .map(|part| part.trim().to_ascii_lowercase())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .unwrap_or_default();

    let query = TimelineQuery {
        era: params.era,
        from: params.from,
        to: params.to,
        sources,
        q: params.q,
        public_domain: params.public_domain,
        has_3d: params.has_3d,
        per_museum: params.per_museum.unwrap_or(3).clamp(1, 6),
    };

    match get_timeline(&state.pool, &query).await {
        Ok(res) => {
            let mut headers = HeaderMap::new();
            headers.insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=300"),
            );
            (StatusCode::OK, headers, Json(res)).into_response()
        }
        Err(e) => {
            tracing::error!(error = %e, "Timeline query failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to load timeline" })),
            )
                .into_response()
        }
    }
}

pub async fn list_exhibitions(State(state): State<AppState>) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );

    if let Some(cached) = state.exhibitions_index_cache.get("index").await {
        return (StatusCode::OK, headers, Json(cached)).into_response();
    }

    let featured_slug = daily_featured_slug();

    // Run all 8 exhibition summary queries + community galleries concurrently
    let mut set = tokio::task::JoinSet::new();
    for (idx, def) in CURATED_EXHIBITIONS.iter().enumerate() {
        let st = state.clone();
        let slug_featured = featured_slug;
        set.spawn(async move {
            let emb = if def.has_3d_only {
                None
            } else {
                st.embed_query_cached(def.seed_query).await
            };
            let res = build_exhibition_summary(&st.pool, def, emb.as_deref(), slug_featured).await;
            (idx, res)
        });
    }

    let galleries_fut = list_community_galleries(&state.pool, 24);
    let mut ordered: Vec<Option<curio_db::exhibitions::ExhibitionSummaryDto>> =
        vec![None; CURATED_EXHIBITIONS.len()];

    while let Some(joined) = set.join_next().await {
        match joined {
            Ok((idx, Ok(summary))) => ordered[idx] = Some(summary),
            Ok((_, Err(e))) => {
                tracing::error!(error = %e, "Failed building exhibition summary");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "Failed to load exhibitions" })),
                )
                    .into_response();
            }
            Err(e) => {
                tracing::error!(error = %e, "Exhibition summary task panicked");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "Failed to load exhibitions" })),
                )
                    .into_response();
            }
        }
    }

    let exhibitions = ordered.into_iter().flatten().collect();
    let galleries = match galleries_fut.await {
        Ok(g) => g,
        Err(e) => {
            tracing::error!(error = %e, "Failed listing community galleries");
            Vec::new()
        }
    };

    let payload = ExhibitionsIndexResponse {
        featured_slug: featured_slug.to_string(),
        exhibitions,
        galleries,
    };
    state
        .exhibitions_index_cache
        .insert("index", payload.clone())
        .await;

    (StatusCode::OK, headers, Json(payload)).into_response()
}

pub async fn get_exhibition(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Response {
    let Some(def) = find_exhibition(&slug) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Exhibition not found" })),
        )
            .into_response();
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );

    let cache_key = def.slug.to_string();
    if let Some(cached) = state.exhibition_detail_cache.get(&cache_key).await {
        return (StatusCode::OK, headers, Json(cached)).into_response();
    }

    let emb = if def.has_3d_only {
        None
    } else {
        state.embed_query_cached(def.seed_query).await
    };

    match get_exhibition_detail(&state.pool, &slug, emb.as_deref()).await {
        Ok(Some(detail)) => {
            state
                .exhibition_detail_cache
                .insert(cache_key, detail.clone())
                .await;
            (StatusCode::OK, headers, Json(detail)).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Exhibition not found" })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(slug = %slug, error = %e, "Failed loading exhibition detail");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to load exhibition" })),
            )
                .into_response()
        }
    }
}
