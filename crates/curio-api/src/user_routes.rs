use crate::auth::current_user;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use curio_db::users::{
    add_item_to_collection, clear_view_history, create_user_collection, delete_user_collection,
    ensure_default_collection, get_public_collection_by_slug, get_user_collection,
    list_collection_items, list_object_collection_ids, list_user_collections, list_view_history,
    recommend_for_user, record_view_history, remove_item_from_collection, update_user_collection,
};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

fn unauth() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Sign in required" })),
    )
        .into_response()
}

pub async fn list_collections(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match list_user_collections(&state.pool, user.id).await {
        Ok(items) => (StatusCode::OK, Json(json!({ "items": items }))).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Failed listing user collections");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed listing collections" })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateCollectionBody {
    pub name: String,
    pub is_public: Option<bool>,
}

pub async fn create_collection(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateCollectionBody>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match create_user_collection(&state.pool, user.id, &body.name, body.is_public.unwrap_or(false))
        .await
    {
        Ok(col) => (StatusCode::CREATED, Json(col)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Failed creating collection");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed creating collection" })),
            )
                .into_response()
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateCollectionBody {
    pub name: Option<String>,
    pub is_public: Option<bool>,
}

pub async fn update_collection(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<UpdateCollectionBody>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match update_user_collection(
        &state.pool,
        user.id,
        id,
        body.name.as_deref(),
        body.is_public,
    )
    .await
    {
        Ok(Some(col)) => (StatusCode::OK, Json(col)).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "Collection not found" })))
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed updating collection" })),
        )
            .into_response(),
    }
}

pub async fn delete_collection(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match delete_user_collection(&state.pool, user.id, id).await {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Collection not found or cannot delete default collection" })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed deleting collection" })),
        )
            .into_response(),
    }
}

pub async fn get_collection_items(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    let Ok(Some(collection)) = get_user_collection(&state.pool, user.id, id).await else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "Collection not found" })))
            .into_response();
    };
    match list_collection_items(&state.pool, id, 100).await {
        Ok(items) => (
            StatusCode::OK,
            Json(json!({ "collection": collection, "items": items })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed listing items" })),
        )
            .into_response(),
    }
}

#[derive(Debug, Default, Deserialize)]
pub struct AddItemBody {
    pub note: Option<String>,
}

pub async fn put_collection_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((collection_id, object_id)): Path<(Uuid, Uuid)>,
    body: Option<Json<AddItemBody>>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    let note = body.and_then(|b| b.0.note);
    match add_item_to_collection(&state.pool, user.id, collection_id, object_id, note.as_deref())
        .await
    {
        Ok(true) => (StatusCode::OK, Json(json!({ "saved": true }))).into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({ "error": "Collection not found" })))
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed adding item" })),
        )
            .into_response(),
    }
}

pub async fn delete_collection_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((collection_id, object_id)): Path<(Uuid, Uuid)>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match remove_item_from_collection(&state.pool, user.id, collection_id, object_id).await {
        Ok(removed) => (StatusCode::OK, Json(json!({ "removed": removed }))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed removing item" })),
        )
            .into_response(),
    }
}

pub async fn quick_save_object(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(object_id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    let Ok(default_id) = ensure_default_collection(&state.pool, user.id).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed resolving default collection" })),
        )
            .into_response();
    };
    match add_item_to_collection(&state.pool, user.id, default_id, object_id, None).await {
        Ok(_) => (
            StatusCode::OK,
            Json(json!({ "saved": true, "collection_id": default_id })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed saving object" })),
        )
            .into_response(),
    }
}

pub async fn quick_unsave_object(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(object_id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    let Ok(default_id) = ensure_default_collection(&state.pool, user.id).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed resolving default collection" })),
        )
            .into_response();
    };
    match remove_item_from_collection(&state.pool, user.id, default_id, object_id).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "saved": false }))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed unsaving object" })),
        )
            .into_response(),
    }
}

pub async fn object_collections(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(object_id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (StatusCode::OK, Json(json!({ "collection_ids": [] }))).into_response();
    };
    match list_object_collection_ids(&state.pool, user.id, object_id).await {
        Ok(ids) => (StatusCode::OK, Json(json!({ "collection_ids": ids }))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed checking collections" })),
        )
            .into_response(),
    }
}

pub async fn get_shared_collection(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Response {
    match get_public_collection_by_slug(&state.pool, &slug).await {
        Ok(Some(col)) => (StatusCode::OK, Json(col)).into_response(),
        Ok(None) => (StatusCode::NOT_FOUND, Json(json!({ "error": "Collection not found" })))
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed loading shared collection" })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct LimitParams {
    pub limit: Option<i64>,
}

pub async fn get_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<LimitParams>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    let limit = params.limit.unwrap_or(40).clamp(1, 100);
    match list_view_history(&state.pool, user.id, limit).await {
        Ok(items) => (StatusCode::OK, Json(json!({ "items": items }))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed loading history" })),
        )
            .into_response(),
    }
}

pub async fn post_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(object_id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (StatusCode::NO_CONTENT, ()).into_response();
    };
    let _ = record_view_history(&state.pool, user.id, object_id).await;
    (StatusCode::NO_CONTENT, ()).into_response()
}

pub async fn delete_history(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return unauth();
    };
    match clear_view_history(&state.pool, user.id).await {
        Ok(cleared) => (StatusCode::OK, Json(json!({ "cleared": cleared }))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed clearing history" })),
        )
            .into_response(),
    }
}

pub async fn get_recommendations(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<LimitParams>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (StatusCode::OK, Json(json!({ "items": [] }))).into_response();
    };
    let limit = params.limit.unwrap_or(8).clamp(1, 24);
    match recommend_for_user(&state.pool, user.id, limit).await {
        Ok(items) => (StatusCode::OK, Json(json!({ "items": items }))).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Failed computing user recommendations");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed computing recommendations" })),
            )
                .into_response()
        }
    }
}
