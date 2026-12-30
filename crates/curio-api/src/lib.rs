//! HTTP API and SSRF-safe bounded on-demand media proxy.

pub mod media;
pub mod routes;
pub mod state;

use axum::{routing::get, Router};
use state::AppState;
use tower_http::{
    compression::CompressionLayer,
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};

pub fn build_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/healthz", get(routes::healthz))
        .route("/readyz", get(routes::readyz))
        .route("/api/v1/objects", get(routes::list_objects))
        .route("/api/v1/objects/{id}", get(routes::get_object))
        .route("/api/v1/objects/{id}/related", get(routes::related_objects))
        .route("/api/v1/og/collections/{id}", get(routes::object_opengraph))
        .route("/api/v1/suggest", get(routes::suggest))
        .route("/api/v1/status/ingestion", get(routes::ingestion_status))
        .route("/media/{media_id}", get(media::proxy_media))
        .with_state(state)
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
}
