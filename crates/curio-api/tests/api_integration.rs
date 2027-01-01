use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use curio_api::{build_router, state::AppState};
use curio_db::{connect, run_migrations};
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

fn test_db_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://curio:curio@localhost:5432/curio".to_string())
}

async fn test_app() -> (axum::Router, curio_db::PgPool) {
    let pool = connect(&test_db_url())
        .await
        .expect("Postgres should be running");
    run_migrations(&pool).await.unwrap();
    let cache_dir = std::env::temp_dir().join(format!("curio-api-test-{}", Uuid::new_v4()));
    let state = AppState::new(pool.clone(), cache_dir, 50 * 1024 * 1024, 2).unwrap();
    (build_router(state), pool)
}

#[tokio::test]
async fn test_health_search_legacy_redirect_and_media_proxy() {
    let (app, pool) = test_app().await;

    // 1. /healthz and /readyz
    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/healthz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(Request::builder().uri("/readyz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. /api/v1/objects discovery sort (requires seeded data from Phase 2)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/objects?limit=12")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body_bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body_bytes).unwrap();
    let items = json["items"].as_array().unwrap();
    assert!(!items.is_empty(), "expected seeded objects in DB");
    for item in items {
        let title = item["title"].as_str().unwrap();
        assert!(!title.trim().is_empty(), "discovery sort must have no blank titles");
    }
    assert!(json["facets"]["sources"].as_array().unwrap().len() >= 1);

    // 3. Legacy external_id lookup -> 301 redirect -> 200 detail
    let sample_ext_id = items[0]["external_id"].as_str().unwrap();
    let sample_uuid = items[0]["id"].as_str().unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/objects/{sample_ext_id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(
        resp.headers()
            .get(header::LOCATION)
            .unwrap()
            .to_str()
            .unwrap(),
        format!("/api/v1/objects/{sample_uuid}")
    );

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/objects/{sample_uuid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let detail: Value = serde_json::from_slice(
        &axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!detail["attribution_text"].as_str().unwrap().is_empty());

    // 4. /api/v1/objects/{id}/related, /api/v1/status/ingestion and /api/v1/suggest
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/objects/{sample_uuid}/related?limit=6"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/status/ingestion")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/suggest?q=a")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 4b. Timeline endpoint (era histogram + side-by-side museum lanes)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/timeline?era=late-19th&per_museum=3")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let tl_body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let tl_json: Value = serde_json::from_slice(&tl_body).unwrap();
    assert_eq!(tl_json["from"], 1850);
    assert_eq!(tl_json["to"], 1899);
    assert_eq!(tl_json["active_era"], "late-19th");
    assert_eq!(tl_json["eras"].as_array().unwrap().len(), 10);
    assert_eq!(tl_json["eras"][0]["bins"].as_array().unwrap().len(), 10);

    // 4c. Exhibitions index & detail endpoints
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exhibitions")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ex_body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let ex_json: Value = serde_json::from_slice(&ex_body).unwrap();
    assert_eq!(ex_json["exhibitions"].as_array().unwrap().len(), 8);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exhibitions/earth-kiln-and-glaze")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 4d. SEO endpoints (robots.txt, sitemap.xml, Atom feed)
    for path in ["/robots.txt", "/sitemap.xml", "/sitemap-static.xml", "/feed.xml"] {
        let resp = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "SEO path {path} failed");
    }

    // 5. Media proxy width/format validation
    let random_id = Uuid::new_v4();
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/media/{random_id}?w=999&fmt=webp"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/media/{random_id}?w=400&fmt=gif"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 6. SSRF rejection test: insert a media row pointing to AWS metadata IP
    let sample_obj_uuid = Uuid::parse_str(sample_uuid).unwrap();
    let evil_media_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO object_media (object_id, kind, url, license, is_primary, position, status)
        VALUES ($1, 'direct_image', 'http://169.254.169.254/latest/meta-data/', 'unknown', false, 99, 'pending')
        RETURNING id
        "#,
    )
    .bind(sample_obj_uuid)
    .fetch_one(&pool)
    .await
    .unwrap();

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/media/{evil_media_id}?w=400&fmt=webp"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    sqlx::query("DELETE FROM object_media WHERE id = $1")
        .bind(evil_media_id)
        .execute(&pool)
        .await
        .unwrap();

    // 7. Cached real media proxy response (MISS then HIT)
    let real_media_id: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT m.id
        FROM object_media m
        JOIN objects o ON o.id = m.object_id
        WHERE m.kind = 'iiif' AND m.iiif_base_url IS NOT NULL AND o.source_id = 'va'
        LIMIT 1
        "#,
    )
    .fetch_optional(&pool)
    .await
    .unwrap();

    if let Some(mid) = real_media_id {
        let uri = format!("/media/{mid}?w=400&fmt=webp");
        let resp1 = app
            .clone()
            .oneshot(Request::builder().uri(&uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp1.status(), StatusCode::OK);
        assert_eq!(
            resp1.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/webp"
        );
        assert_eq!(
            resp1.headers().get("x-curio-cache").unwrap(),
            "MISS"
        );
        assert_eq!(
            resp1.headers().get(header::CACHE_CONTROL).unwrap(),
            "public, max-age=604800, immutable"
        );

        let resp2 = app
            .clone()
            .oneshot(Request::builder().uri(&uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp2.status(), StatusCode::OK);
        assert_eq!(
            resp2.headers().get("x-curio-cache").unwrap(),
            "HIT"
        );
    }
}
