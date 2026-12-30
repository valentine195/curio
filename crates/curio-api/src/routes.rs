use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use curio_db::search::{
    find_related_grouped, get_ingestion_status, get_object_by_id_or_external, search_objects,
    suggest as db_suggest, ObjectLookupResult, SearchQuery,
};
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
