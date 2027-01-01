use curio_sources::build_connector;
use serde_json::Value;
use std::path::PathBuf;

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("tests/fixtures")
}

fn load_source_fixtures(source_id: &str) -> Vec<(String, Value)> {
    let dir = fixtures_root().join(source_id);
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    assert_eq!(
        paths.len(),
        15,
        "expected 15 golden fixtures for {source_id}, found {}",
        paths.len()
    );
    paths
        .into_iter()
        .map(|p| {
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            let raw: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            (name, raw)
        })
        .collect()
}

fn assert_common_invariants(source_id: &str, obj: &curio_core::CanonicalObject) {
    assert_eq!(obj.source_id, source_id);
    assert!(!obj.external_id.trim().is_empty());
    assert!(!obj.title.trim().is_empty(), "blank title for {}", obj.external_id);
    assert!(
        (0..=100).contains(&obj.quality_score),
        "quality score out of range for {}",
        obj.external_id
    );
    assert!(obj.attributes.is_object(), "attributes must be JSON object");

    for m in &obj.media {
        assert!(
            !m.url.to_ascii_lowercase().contains("undefined"),
            "undefined in media url for {}",
            obj.external_id
        );
        if let Some(ref alt) = m.alt_text {
            assert!(
                !alt.to_ascii_lowercase().contains("undefined"),
                "undefined in alt_text for {}",
                obj.external_id
            );
        }
    }
}

#[test]
fn test_all_150_golden_fixtures_normalize_cleanly() {
    let mut total = 0usize;

    for source_id in [
        "nasm", "nmah", "chndm", "nmnh", "aic", "va", "smg", "cma", "met", "mia",
    ] {
        let connector = build_connector(source_id, 5.0).unwrap();
        let fixtures = load_source_fixtures(source_id);
        let mut normalized = Vec::new();

        for (name, raw) in fixtures {
            let obj = connector
                .normalize(&raw)
                .unwrap_or_else(|e| panic!("{source_id}/{name} failed to normalize: {e}"));
            assert_common_invariants(source_id, &obj);
            normalized.push(obj);
            total += 1;
        }

        // Source-specific diversity invariants
        match source_id {
            "nasm" => {
                assert!(
                    normalized.iter().any(|o| o.has_3d_model),
                    "NASM fixtures must include at least one 3D Voyager model"
                );
                assert!(
                    normalized.iter().any(|o| !o.has_primary_image),
                    "NASM fixtures must include at least one missing-image object"
                );
            }
            "nmah" => {
                assert!(
                    normalized.iter().any(|o| o.has_3d_model),
                    "NMAH fixtures must include at least one 3D model"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "NMAH fixtures must include items with images"
                );
                assert!(
                    normalized.iter().any(|o| !o.makers.is_empty()),
                    "NMAH fixtures must include makers"
                );
            }
            "chndm" => {
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "CHNDM fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "CHNDM fixtures must include items with images"
                );
                assert!(
                    normalized.iter().any(|o| !o.makers.is_empty()),
                    "CHNDM fixtures must include makers"
                );
            }
            "nmnh" => {
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "NMNH fixtures must include items with images"
                );
                assert!(
                    normalized.iter().any(|o| o.is_public_domain),
                    "NMNH fixtures must include public-domain items"
                );
            }
            "aic" => {
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "AIC fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| !o.is_public_domain),
                    "AIC fixtures must include restricted/non-public-domain items"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "AIC fixtures must include IIIF image items"
                );
            }
            "va" => {
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "V&A fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| !o.has_primary_image),
                    "V&A fixtures must include missing-image items"
                );
            }
            "smg" => {
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "SMG fixtures must include items with images"
                );
                assert!(
                    normalized.iter().any(|o| !o.makers.is_empty()),
                    "SMG fixtures must include makers"
                );
            }
            "cma" => {
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "CMA fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "CMA fixtures must include items with images"
                );
                assert!(
                    normalized.iter().any(|o| !o.makers.is_empty()),
                    "CMA fixtures must include makers"
                );
            }
            "met" => {
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "Met fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| !o.is_public_domain),
                    "Met fixtures must include non-public-domain items"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "Met fixtures must include items with images"
                );
            }
            "mia" => {
                assert!(
                    normalized.iter().any(|o| o.has_3d_model),
                    "Mia fixtures must include Sketchfab 3D models"
                );
                assert!(
                    normalized.iter().any(|o| o.year_start.is_some_and(|y| y < 0)),
                    "Mia fixtures must include BCE dates"
                );
                assert!(
                    normalized.iter().any(|o| !o.is_public_domain),
                    "Mia fixtures must include non-public-domain items"
                );
                assert!(
                    normalized.iter().any(|o| o.has_primary_image),
                    "Mia fixtures must include items with images"
                );
            }
            _ => unreachable!(),
        }

        insta::assert_json_snapshot!(format!("{source_id}_fixtures"), normalized);
    }

    assert_eq!(total, 150);
}
