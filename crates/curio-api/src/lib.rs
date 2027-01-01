//! HTTP API and SSRF-safe bounded on-demand media proxy.

pub mod auth;
pub mod media;
pub mod routes;
pub mod seo;
pub mod state;
pub mod user_routes;

use axum::{
    routing::{delete, get, patch, post, put},
    Router,
};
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
        // Catalog & discovery
        .route("/api/v1/objects", get(routes::list_objects))
        .route("/api/v1/objects/{id}", get(routes::get_object))
        .route("/api/v1/objects/{id}/related", get(routes::related_objects))
        .route("/api/v1/og/collections/{id}", get(routes::object_opengraph))
        .route("/api/v1/og/c/{slug}", get(seo::shared_collection_opengraph))
        .route("/robots.txt", get(seo::robots_txt))
        .route("/sitemap.xml", get(seo::sitemap_index))
        .route("/sitemap-static.xml", get(seo::sitemap_static))
        .route("/sitemaps/objects/{page}", get(seo::sitemap_objects))
        .route("/feed.xml", get(seo::atom_feed))
        .route("/api/v1/suggest", get(routes::suggest))
        .route("/api/v1/timeline", get(routes::timeline))
        .route("/api/v1/exhibitions", get(routes::list_exhibitions))
        .route("/api/v1/exhibitions/{slug}", get(routes::get_exhibition))
        .route("/api/v1/status/ingestion", get(routes::ingestion_status))
        .route("/media/{media_id}", get(media::proxy_media))
        // Auth (Google OAuth, Sign in with Apple, WebAuthn Passkeys)
        .route("/api/v1/auth/providers", get(auth::auth_providers))
        .route("/api/v1/auth/me", get(auth::auth_me))
        .route("/api/v1/auth/logout", post(auth::auth_logout))
        .route("/api/v1/auth/google/start", get(auth::google_start))
        .route("/api/v1/auth/google/callback", get(auth::google_callback))
        .route("/api/v1/auth/apple/start", get(auth::apple_start))
        .route("/api/v1/auth/apple/callback", post(auth::apple_callback))
        .route("/api/v1/auth/passkey/register/start", post(auth::passkey_register_start))
        .route("/api/v1/auth/passkey/register/finish", post(auth::passkey_register_finish))
        .route("/api/v1/auth/passkey/login/start", post(auth::passkey_login_start))
        .route("/api/v1/auth/passkey/login/finish", post(auth::passkey_login_finish))
        .route("/api/v1/me/passkeys", get(auth::list_my_passkeys))
        .route("/api/v1/me/passkeys/{id}", delete(auth::delete_my_passkey))
        // User collections, history & pgvector recommendations
        .route(
            "/api/v1/me/collections",
            get(user_routes::list_collections).post(user_routes::create_collection),
        )
        .route(
            "/api/v1/me/collections/{id}",
            patch(user_routes::update_collection).delete(user_routes::delete_collection),
        )
        .route(
            "/api/v1/me/collections/{id}/items",
            get(user_routes::get_collection_items),
        )
        .route(
            "/api/v1/me/collections/{id}/items/{object_id}",
            put(user_routes::put_collection_item).delete(user_routes::delete_collection_item),
        )
        .route(
            "/api/v1/me/saved/{object_id}",
            post(user_routes::quick_save_object).delete(user_routes::quick_unsave_object),
        )
        .route(
            "/api/v1/me/objects/{object_id}/collections",
            get(user_routes::object_collections),
        )
        .route(
            "/api/v1/collections/shared/{slug}",
            get(user_routes::get_shared_collection),
        )
        .route(
            "/api/v1/me/history",
            get(user_routes::get_history).delete(user_routes::delete_history),
        )
        .route("/api/v1/me/history/{object_id}", post(user_routes::post_history))
        .route("/api/v1/me/recommendations", get(user_routes::get_recommendations))
        .with_state(state)
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
}
