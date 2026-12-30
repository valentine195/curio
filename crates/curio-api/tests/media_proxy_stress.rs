use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    routing::get,
    Router,
};
use curio_api::{
    build_router,
    state::{AppState, DiskLruCache},
};
use curio_db::{connect, run_migrations};
use image::{ImageBuffer, ImageFormat, Rgb};
use serde_json::json;
use std::io::Cursor;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

fn test_db_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://curio:curio@localhost:5432/curio".to_string())
}

fn make_sample_png_bytes() -> Vec<u8> {
    let img: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::from_fn(32, 32, |x, y| {
        Rgb([(x * 8) as u8, (y * 8) as u8, 128])
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    buf.into_inner()
}

#[tokio::test]
async fn test_media_proxy_discrete_widths_and_ssrf_rejection() {
    let pool = connect(&test_db_url()).await.unwrap();
    run_migrations(&pool).await.unwrap();
    let cache_dir = std::env::temp_dir().join(format!("curio-stress-ssrf-{}", Uuid::new_v4()));
    let state = AppState::new(pool.clone(), cache_dir.clone(), 10 * 1024 * 1024, 2).unwrap();
    let app = build_router(state);

    let random_id = Uuid::new_v4();

    // 1. Discrete width bucket enforcement
    for bad_w in ["0", "100", "200", "500", "1200", "3200"] {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/media/{random_id}?w={bad_w}&fmt=webp"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::BAD_REQUEST,
            "width {bad_w} must be rejected"
        );
    }

    // 2. Arbitrary URL in query string is never honored; non-existent media_id -> 404
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/media/{random_id}?w=400&fmt=webp&url=http://169.254.169.254/latest/meta-data/"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);

    // 3. Disallowed host in DB -> 403 Forbidden
    let src_id = format!("test_ssrf_{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO sources (id, display_name, base_url, allowed_media_hosts) VALUES ($1, 'Test', 'https://example.com', ARRAY['allowed.example.com'])",
    )
    .bind(&src_id)
    .execute(&pool)
    .await
    .unwrap();

    let raw_id: Uuid = sqlx::query_scalar(
        "INSERT INTO raw_objects (source_id, external_id, payload, payload_hash) VALUES ($1, 'ext-1', '{}'::jsonb, E'\\\\x00') RETURNING id",
    )
    .bind(&src_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let obj_id: Uuid = sqlx::query_scalar(
        "INSERT INTO objects (raw_object_id, source_id, external_id, source_url, title) VALUES ($1, $2, 'ext-1', 'https://example.com/1', 'SSRF Test') RETURNING id",
    )
    .bind(raw_id)
    .bind(&src_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    for evil_url in [
        "http://169.254.169.254/latest/meta-data/",
        "https://evil.example.com/image.jpg",
        "file:///etc/passwd",
    ] {
        let mid: Uuid = sqlx::query_scalar(
            "INSERT INTO object_media (object_id, kind, url, license, is_primary, position) VALUES ($1, 'direct_image', $2, 'unknown', false, 0) RETURNING id",
        )
        .bind(obj_id)
        .bind(evil_url)
        .fetch_one(&pool)
        .await
        .unwrap();

        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/media/{mid}?w=400&fmt=webp"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            resp.status(),
            StatusCode::FORBIDDEN,
            "evil URL {evil_url} must be rejected with 403"
        );
    }

    // Cleanup
    sqlx::query("DELETE FROM raw_objects WHERE source_id = $1")
        .bind(&src_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM sources WHERE id = $1")
        .bind(&src_id)
        .execute(&pool)
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(&cache_dir);
}

#[tokio::test]
async fn test_media_proxy_singleflight_coalescing() {
    let pool = connect(&test_db_url()).await.unwrap();
    run_migrations(&pool).await.unwrap();

    // Start local mock upstream server with hit counter + 150ms latency
    let hits = Arc::new(AtomicUsize::new(0));
    let png_bytes = Arc::new(make_sample_png_bytes());
    let hits_srv = hits.clone();
    let png_srv = png_bytes.clone();

    let mock_router = Router::new().route(
        "/slow.png",
        get(move || {
            let hits = hits_srv.clone();
            let png = png_srv.clone();
            async move {
                hits.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(150)).await;
                ([(header::CONTENT_TYPE, "image/png")], (*png).clone())
            }
        }),
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server_handle = tokio::spawn(async move {
        axum::serve(listener, mock_router).await.unwrap();
    });

    // Seed synthetic source allowing 127.0.0.1
    let src_id = format!("test_sf_{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO sources (id, display_name, base_url, allowed_media_hosts) VALUES ($1, 'Singleflight Test', 'http://127.0.0.1', ARRAY['127.0.0.1'])",
    )
    .bind(&src_id)
    .execute(&pool)
    .await
    .unwrap();

    let raw_id: Uuid = sqlx::query_scalar(
        "INSERT INTO raw_objects (source_id, external_id, payload, payload_hash) VALUES ($1, 'sf-1', $2, E'\\\\x01') RETURNING id",
    )
    .bind(&src_id)
    .bind(json!({"id": "sf-1"}))
    .fetch_one(&pool)
    .await
    .unwrap();

    let obj_id: Uuid = sqlx::query_scalar(
        "INSERT INTO objects (raw_object_id, source_id, external_id, source_url, title) VALUES ($1, $2, 'sf-1', 'http://127.0.0.1/1', 'Singleflight Test') RETURNING id",
    )
    .bind(raw_id)
    .bind(&src_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let upstream_url = format!("http://{addr}/slow.png");
    let media_id: Uuid = sqlx::query_scalar(
        "INSERT INTO object_media (object_id, kind, url, license, is_primary, position) VALUES ($1, 'direct_image', $2, 'cc0', true, 0) RETURNING id",
    )
    .bind(obj_id)
    .bind(&upstream_url)
    .fetch_one(&pool)
    .await
    .unwrap();

    let cache_dir = std::env::temp_dir().join(format!("curio-stress-sf-{}", Uuid::new_v4()));
    let state = AppState::new(pool.clone(), cache_dir.clone(), 10 * 1024 * 1024, 4).unwrap();
    let app = build_router(state);

    // Fire 20 concurrent requests for the exact same (media_id, w=400, fmt=webp)
    let futs = (0..20).map(|_| {
        let app = app.clone();
        let uri = format!("/media/{media_id}?w=400&fmt=webp");
        async move {
            let resp = app
                .oneshot(Request::builder().uri(&uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
            assert_eq!(
                resp.headers().get(header::CONTENT_TYPE).unwrap(),
                "image/webp"
            );
            axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .unwrap()
        }
    });

    let bodies = futures::future::join_all(futs).await;
    assert_eq!(bodies.len(), 20);
    assert!(!bodies[0].is_empty());
    for b in &bodies[1..] {
        assert_eq!(b, &bodies[0], "all coalesced responses must match");
    }

    // Upstream must have been hit EXACTLY ONCE!
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "20 concurrent requests must coalesce into exactly 1 upstream fetch"
    );

    // Cleanup
    server_handle.abort();
    sqlx::query("DELETE FROM raw_objects WHERE source_id = $1")
        .bind(&src_id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM sources WHERE id = $1")
        .bind(&src_id)
        .execute(&pool)
        .await
        .unwrap();
    let _ = std::fs::remove_dir_all(&cache_dir);
}

#[tokio::test]
async fn test_disk_lru_cache_eviction() {
    let dir = std::env::temp_dir().join(format!("curio-stress-lru-{}", Uuid::new_v4()));
    let max_bytes = 5_000u64; // 5 KB cap
    let cache = DiskLruCache::new(dir.clone(), max_bytes).unwrap();
    let payload = vec![42u8; 1_024]; // 1 KB per entry

    for i in 0..8 {
        cache.put(&format!("entry_{i}.webp"), &payload).await.unwrap();
        // Ensure distinct filesystem mtime ordering
        tokio::time::sleep(Duration::from_millis(25)).await;
        if i == 2 {
            // Touch entry_0 so it becomes newer than entry_1
            assert!(cache.get("entry_0.webp").await.is_some());
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    let mut total_bytes = 0u64;
    let mut remaining_files = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let meta = entry.metadata().unwrap();
        if meta.is_file() {
            total_bytes += meta.len();
            remaining_files.push(entry.file_name().to_string_lossy().into_owned());
        }
    }

    assert!(
        total_bytes <= max_bytes,
        "disk cache exceeded cap: {total_bytes} > {max_bytes}"
    );
    assert!(
        remaining_files.len() <= 4,
        "expected LRU eviction down to <= 4 files, got {:?}",
        remaining_files
    );
    assert!(
        remaining_files.contains(&"entry_7.webp".to_string()),
        "newest entry must be retained"
    );
    assert!(
        !remaining_files.contains(&"entry_1.webp".to_string()),
        "oldest untouched entry must be evicted"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
