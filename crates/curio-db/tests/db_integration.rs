use curio_core::{
    canonical_json_sha256, CanonicalMaker, CanonicalMedia, CanonicalObject, CanonicalTag,
    IngestionMode, LicenseType, MediaKind, RawRecord,
};
use curio_db::{
    connect,
    ingestion::{
        check_and_touch_raw_hash, create_ingestion_run, fetch_raw_objects_chunk,
        finish_ingestion_run, list_sources, mark_media_broken, tombstone_missing_objects,
        upsert_raw_and_canonical, HashCheckResult, UpsertOutcome,
    },
    queue::{claim_next_job, complete_job, enqueue_job, fail_job},
    run_migrations,
    search::{get_object_by_id_or_external, search_objects, suggest, ObjectLookupResult, SearchQuery},
};
use serde_json::json;

fn test_db_url() -> String {
    std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://curio:curio@localhost:5432/curio".to_string())
}

#[tokio::test]
async fn test_migrations_queue_ingestion_and_search() {
    let pool = connect(&test_db_url())
        .await
        .expect("Postgres should be running via docker compose");
    run_migrations(&pool)
        .await
        .expect("migrations should run cleanly");

    // Clean any test artifacts from prior runs
    let test_prefix = "test-db-int-";
    sqlx::query("DELETE FROM raw_objects WHERE external_id LIKE $1")
        .bind(format!("{test_prefix}%"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ingestion_jobs WHERE payload->>'test_tag' = 'db_integration'")
        .execute(&pool)
        .await
        .unwrap();

    // 1. Verify seeded sources
    let sources = list_sources(&pool).await.unwrap();
    let ids: Vec<&str> = sources.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "aic", "chndm", "cma", "met", "mia", "nasm", "nmah", "nmnh", "smg", "va"
        ]
    );

    // 2. Verify SKIP LOCKED queue & per-source exclusivity
    let j1 = enqueue_job(
        &pool,
        "sync_delta",
        Some("nasm"),
        json!({"test_tag": "db_integration", "n": 1}),
        None,
    )
    .await
    .unwrap();
    let j2 = enqueue_job(
        &pool,
        "sync_delta",
        Some("nasm"),
        json!({"test_tag": "db_integration", "n": 2}),
        None,
    )
    .await
    .unwrap();
    let j3 = enqueue_job(
        &pool,
        "sync_delta",
        Some("aic"),
        json!({"test_tag": "db_integration", "n": 3}),
        None,
    )
    .await
    .unwrap();

    let c1 = claim_next_job(&pool, "worker-a").await.unwrap().unwrap();
    assert_eq!(c1.id, j1);
    assert_eq!(c1.source_id.as_deref(), Some("nasm"));

    // While j1 (nasm) is running, j2 (nasm) must NOT be claimed; j3 (aic) should be claimed instead.
    let c2 = claim_next_job(&pool, "worker-b").await.unwrap().unwrap();
    assert_eq!(c2.id, j3);
    assert_eq!(c2.source_id.as_deref(), Some("aic"));

    // No other source is eligible while j1 and j3 are running.
    let c3 = claim_next_job(&pool, "worker-c").await.unwrap();
    assert!(c3.is_none());

    complete_job(&pool, j1).await.unwrap();
    fail_job(&pool, j3, "transient error", 60).await.unwrap();

    // Now j2 (nasm) becomes claimable.
    let c4 = claim_next_job(&pool, "worker-a").await.unwrap().unwrap();
    assert_eq!(c4.id, j2);
    complete_job(&pool, j2).await.unwrap();

    // 3. Verify hash-gated upsert, legacy lookup, search, and tombstoning
    let run1 = create_ingestion_run(&pool, "nasm", IngestionMode::Backfill)
        .await
        .unwrap();
    let ext_id = format!("{test_prefix}ld1-apollo11");
    let raw_payload = json!({"id": ext_id, "title": "Apollo 11 Command Module Columbia"});
    let hash = canonical_json_sha256(&raw_payload);
    let rec = RawRecord {
        external_id: ext_id.clone(),
        payload: raw_payload.clone(),
    };
    let canonical = CanonicalObject {
        source_id: "nasm".into(),
        external_id: ext_id.clone(),
        source_url: "https://airandspace.si.edu/collection-objects/apollo-11".into(),
        title: "Apollo 11 Command Module Columbia".into(),
        object_type: Some("spacecraft".into()),
        display_date: Some("1969".into()),
        year_start: Some(1969),
        year_end: Some(1969),
        summary: Some(
            "The command module that carried the Apollo 11 crew to the Moon and back.".into(),
        ),
        medium: Some("Aluminum, titanium, steel".into()),
        dimensions_display: Some("323 x 391 cm".into()),
        license: LicenseType::Cc0,
        is_public_domain: true,
        has_primary_image: true,
        has_3d_model: true,
        quality_score: 100,
        attributes: json!({"unit": ["NASM"]}),
        makers: vec![CanonicalMaker {
            name: "North American Rockwell".into(),
            sort_name: Some("North American Rockwell".into()),
            role: "manufacturer".into(),
            qualifier: None,
            position: 0,
        }],
        media: vec![
            CanonicalMedia {
                kind: MediaKind::DirectImage,
                url: "https://ids.si.edu/ids/deliveryService?id=NASM-A19700102000".into(),
                iiif_base_url: None,
                alt_text: Some("Apollo 11 Command Module".into()),
                width: Some(1200),
                height: Some(900),
                license: LicenseType::Cc0,
                is_primary: true,
                position: 0,
            },
            CanonicalMedia {
                kind: MediaKind::Model3d,
                url: "https://3d.si.edu/object/3d/apollo-11".into(),
                iiif_base_url: None,
                alt_text: Some("3D model".into()),
                width: None,
                height: None,
                license: LicenseType::Cc0,
                is_primary: false,
                position: 1,
            },
        ],
        tags: vec![CanonicalTag {
            tag: "spaceflight".into(),
            vocabulary: "subject".into(),
        }],
    };

    assert_eq!(
        check_and_touch_raw_hash(&pool, "nasm", &ext_id, &hash, run1)
            .await
            .unwrap(),
        HashCheckResult::ChangedOrNew
    );
    let outcome = upsert_raw_and_canonical(&pool, run1, &rec, &hash, &canonical)
        .await
        .unwrap();
    assert_eq!(outcome, UpsertOutcome::Inserted);

    // Second check with identical hash should be Unchanged
    assert_eq!(
        check_and_touch_raw_hash(&pool, "nasm", &ext_id, &hash, run1)
            .await
            .unwrap(),
        HashCheckResult::Unchanged
    );

    // Legacy external_id lookup returns LegacyRedirect
    let lookup = get_object_by_id_or_external(&pool, &ext_id)
        .await
        .unwrap()
        .unwrap();
    let canonical_uuid = match lookup {
        ObjectLookupResult::LegacyRedirect { canonical_id } => canonical_id,
        _ => panic!("expected LegacyRedirect"),
    };

    // UUID lookup returns full detail
    let detail = match get_object_by_id_or_external(&pool, &canonical_uuid.to_string())
        .await
        .unwrap()
        .unwrap()
    {
        ObjectLookupResult::Found(d) => d,
        _ => panic!("expected Found"),
    };
    assert_eq!(detail.title, "Apollo 11 Command Module Columbia");
    assert_eq!(detail.makers.len(), 1);
    assert_eq!(detail.media.len(), 2);
    assert!(detail.attribution_text.contains("North American Rockwell"));

    // Search & Suggest
    let search_res = search_objects(
        &pool,
        &SearchQuery {
            q: Some("Apollo 11".into()),
            has_3d: Some(true),
            limit: 10,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(search_res.items.iter().any(|i| i.id == canonical_uuid));

    let suggestions = suggest(&pool, "Rockwell", 5).await.unwrap();
    assert!(suggestions.iter().any(|s| s.text == "North American Rockwell"));

    // Mark primary image broken -> has_primary_image becomes false
    let primary_media_id = detail.media[0].id;
    mark_media_broken(&pool, primary_media_id).await.unwrap();
    let updated_detail = match get_object_by_id_or_external(&pool, &canonical_uuid.to_string())
        .await
        .unwrap()
        .unwrap()
    {
        ObjectLookupResult::Found(d) => d,
        _ => panic!("expected Found"),
    };
    assert!(!updated_detail.has_primary_image);

    // Fetch raw chunks using keyset pagination
    let mut found_in_chunks = false;
    let mut after_id = None;
    loop {
        let chunk = fetch_raw_objects_chunk(&pool, Some("nasm"), after_id, 500)
            .await
            .unwrap();
        if chunk.is_empty() {
            break;
        }
        if chunk.iter().any(|r| r.external_id == ext_id) {
            found_in_chunks = true;
            break;
        }
        after_id = chunk.last().map(|r| r.id);
    }
    assert!(found_in_chunks);

    // Tombstoning with a new run_id archives unseen records
    let run2 = create_ingestion_run(&pool, "nasm", IngestionMode::Backfill)
        .await
        .unwrap();
    let archived = tombstone_missing_objects(&pool, "nasm", run2)
        .await
        .unwrap();
    assert!(archived >= 1);

    // Restore real seeded nasm rows so the test leaves seeded data untouched
    sqlx::query("UPDATE objects SET is_archived = false WHERE source_id = 'nasm' AND external_id NOT LIKE $1")
        .bind(format!("{test_prefix}%"))
        .execute(&pool)
        .await
        .unwrap();
    finish_ingestion_run(&pool, run1, "completed", 0, None)
        .await
        .unwrap();
    finish_ingestion_run(&pool, run2, "completed", archived as i64, None)
        .await
        .unwrap();

    // Clean up test rows
    sqlx::query("DELETE FROM raw_objects WHERE external_id LIKE $1")
        .bind(format!("{test_prefix}%"))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ingestion_jobs WHERE payload->>'test_tag' = 'db_integration'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ingestion_runs WHERE id IN ($1, $2)")
        .bind(run1)
        .bind(run2)
        .execute(&pool)
        .await
        .unwrap();
}
