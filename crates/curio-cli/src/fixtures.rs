use anyhow::{Context, Result};
use reqwest::Client;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use tokio_util_line_reader::stream_lines;

const USER_AGENT: &str = "Curio/2.0 (+https://curio.javalent.com)";

const AIC_FIELDS: &str = "id,title,artist_title,artist_display,artist_titles,date_display,date_start,date_end,medium_display,dimensions,dimensions_detail,artwork_type_title,department_title,classification_title,classification_titles,is_public_domain,image_id,alt_image_ids,thumbnail,description,short_description,credit_line,place_of_origin,style_title,subject_titles,term_titles,material_titles,technique_titles,copyright_notice,api_link,updated_at";

mod tokio_util_line_reader {
    use anyhow::Result;
    use futures::StreamExt;

    pub async fn stream_lines<F>(
        resp: reqwest::Response,
        mut on_line: F,
    ) -> Result<()>
    where
        F: FnMut(&str) -> bool,
    {
        let mut stream = resp.bytes_stream();
        let mut buf = Vec::<u8>::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            buf.extend_from_slice(&chunk);
            while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
                let line_bytes: Vec<u8> = buf.drain(..=pos).collect();
                let line = String::from_utf8_lossy(&line_bytes);
                let trimmed = line.trim();
                if !trimmed.is_empty() && !on_line(trimmed) {
                    return Ok(());
                }
            }
        }
        if !buf.is_empty() {
            let line = String::from_utf8_lossy(&buf);
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                let _ = on_line(trimmed);
            }
        }
        Ok(())
    }
}

pub async fn pull_fixtures(source: &str, count: usize, out_dir: &Path) -> Result<()> {
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(std::time::Duration::from_secs(60))
        .build()?;

    let sources: Vec<&str> = match source {
        "all" => vec!["nasm", "smg", "va", "aic", "cma"],
        "nasm" | "smg" | "va" | "aic" | "cma" => vec![source],
        other => {
            anyhow::bail!("Unknown source '{other}'. Expected nasm, smg, va, aic, cma, or all.")
        }
    };

    for src in sources {
        tracing::info!(source = src, count, "Pulling golden fixtures");
        let records = match src {
            "nasm" => pull_nasm(&client, count).await?,
            "smg" => pull_smg(&client, count).await?,
            "va" => pull_va(&client, count).await?,
            "aic" => pull_aic(&client, count).await?,
            "cma" => pull_cma(&client, count).await?,
            _ => unreachable!(),
        };

        let dir = out_dir.join(src);
        std::fs::create_dir_all(&dir)?;

        // Clean existing JSON files in dir before writing fresh fixtures
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.path().extension().and_then(|e| e.to_str()) == Some("json") {
                std::fs::remove_file(entry.path())?;
            }
        }

        for (idx, (id, val)) in records.into_iter().enumerate() {
            let safe_id: String = id
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(48)
                .collect();
            let filename = format!("{:02}_{}.json", idx + 1, safe_id);
            let path = dir.join(filename);
            let pretty = serde_json::to_string_pretty(&val)?;
            std::fs::write(&path, format!("{pretty}\n"))?;
        }
        tracing::info!(source = src, dir = %dir.display(), "Wrote golden fixtures");
    }

    Ok(())
}

async fn pull_nasm(client: &Client, count: usize) -> Result<Vec<(String, Value)>> {
    let index_url =
        "https://smithsonian-open-access.s3-us-west-2.amazonaws.com/metadata/edan/nasm/index.txt";
    let index_text = client
        .get(index_url)
        .send()
        .await
        .context("fetching NASM S3 index.txt")?
        .error_for_status()?
        .text()
        .await?;

    let urls: Vec<String> = index_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    anyhow::ensure!(!urls.is_empty(), "NASM index.txt was empty");

    let mut picked: Vec<(String, Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let mut fallback_candidates: Vec<(String, Value)> = Vec::new();
    let mut got_3d = 0usize;
    let mut got_no_img = 0usize;
    let mut got_dims = 0usize;
    let mut got_maker = 0usize;
    let mut got_multi_phys = 0usize;
    let mut scanned = 0usize;

    for url in urls.iter().take(80) {
        if picked.len() >= count && got_3d >= 2 && got_no_img >= 2 {
            break;
        }
        tracing::info!(url, picked = picked.len(), got_3d, "Scanning NASM NDJSON shard");
        let resp = client.get(url).send().await?.error_for_status()?;
        stream_lines(resp, |line| {
            scanned += 1;
            let Ok(val) = serde_json::from_str::<Value>(line) else {
                return true;
            };
            let Some(id) = val.get("id").and_then(Value::as_str) else {
                return true;
            };
            if seen.contains(id) {
                return true;
            }

            let media = val
                .pointer("/content/descriptiveNonRepeating/online_media/media")
                .and_then(Value::as_array);
            let has_3d = media.is_some_and(|arr| {
                arr.iter().any(|m| {
                    m.get("type")
                        .and_then(Value::as_str)
                        .is_some_and(|t| t.to_ascii_lowercase().contains("3d"))
                        || m.get("content")
                            .and_then(Value::as_str)
                            .is_some_and(|c| c.contains("3d.si.edu"))
                })
            });
            let has_img = media.is_some_and(|arr| !arr.is_empty());
            let phys_count = val
                .pointer("/content/freetext/physicalDescription")
                .and_then(Value::as_array)
                .map(|a| a.len())
                .unwrap_or(0);
            let has_maker = val
                .pointer("/content/freetext/name")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty());
            let has_dims = val
                .pointer("/content/freetext/physicalDescription")
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    arr.iter().any(|x| {
                        x.get("label")
                            .and_then(Value::as_str)
                            .is_some_and(|l| l.eq_ignore_ascii_case("Dimensions"))
                    })
                });

            let mut take = false;
            if has_3d && got_3d < 3 {
                got_3d += 1;
                take = true;
            } else if !has_img && got_no_img < 2 {
                got_no_img += 1;
                take = true;
            } else if phys_count >= 2 && got_multi_phys < 3 {
                got_multi_phys += 1;
                take = true;
            } else if has_dims && got_dims < 3 {
                got_dims += 1;
                take = true;
            } else if has_maker && got_maker < 2 {
                got_maker += 1;
                take = true;
            } else if fallback_candidates.len() < count {
                fallback_candidates.push((id.to_string(), val.clone()));
            }

            if take && picked.len() < count {
                seen.insert(id.to_string());
                picked.push((id.to_string(), val));
            }
            !(picked.len() >= count) && !(got_3d >= 3 && got_no_img >= 2 && got_multi_phys >= 3 && got_dims >= 3 && got_maker >= 2)
        })
        .await?;
        if picked.len() >= count || (got_3d >= 3 && got_no_img >= 2 && got_multi_phys >= 3 && got_dims >= 3 && got_maker >= 2) {
            break;
        }
    }

    for (id, val) in fallback_candidates {
        if picked.len() >= count {
            break;
        }
        if seen.insert(id.clone()) {
            picked.push((id, val));
        }
    }
    tracing::info!(scanned, picked = picked.len(), got_3d, got_no_img, "Finished NASM fixture scan");

    anyhow::ensure!(
        picked.len() == count,
        "Expected {count} NASM fixtures, got {}",
        picked.len()
    );
    Ok(picked)
}

async fn pull_aic(client: &Client, count: usize) -> Result<Vec<(String, Value)>> {
    let queries = [
        // BCE dates
        format!(
            "https://api.artic.edu/api/v1/artworks/search?query[range][date_start][lt]=0&limit=4&fields={AIC_FIELDS}"
        ),
        // Restricted / non-public-domain
        format!(
            "https://api.artic.edu/api/v1/artworks/search?query[term][is_public_domain]=false&limit=4&fields={AIC_FIELDS}"
        ),
        // Workshop / attributed makers
        format!(
            "https://api.artic.edu/api/v1/artworks/search?q=workshop&limit=4&fields={AIC_FIELDS}"
        ),
        // Missing image (search then filter for image_id == null)
        format!(
            "https://api.artic.edu/api/v1/artworks/search?q=fragment&limit=25&fields={AIC_FIELDS}"
        ),
        // General rich records
        format!("https://api.artic.edu/api/v1/artworks?page=1&limit=15&fields={AIC_FIELDS}"),
    ];

    let mut picked: Vec<(String, Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (q_idx, url) in queries.iter().enumerate() {
        let resp: Value = client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let Some(data) = resp.get("data").and_then(Value::as_array) else {
            continue;
        };
        let mut added_for_query = 0usize;
        let cap = match q_idx {
            0 => 3, // BCE
            1 => 3, // restricted
            2 => 3, // workshop
            3 => 2, // missing image
            _ => count,
        };
        for item in data {
            if picked.len() >= count || added_for_query >= cap {
                break;
            }
            if q_idx == 3 && !item.get("image_id").is_none_or(Value::is_null) {
                continue;
            }
            let Some(id) = item.get("id").and_then(Value::as_i64) else {
                continue;
            };
            let id_str = id.to_string();
            if seen.insert(id_str.clone()) {
                picked.push((id_str, item.clone()));
                added_for_query += 1;
            }
        }
    }

    anyhow::ensure!(
        picked.len() == count,
        "Expected {count} AIC fixtures, got {}",
        picked.len()
    );
    Ok(picked)
}

async fn pull_va(client: &Client, count: usize) -> Result<Vec<(String, Value)>> {
    let queries = [
        // BCE dates
        "https://api.vam.ac.uk/v2/objects/search?year_made_to=-1&page_size=5&data_profile=full",
        // Missing images
        "https://api.vam.ac.uk/v2/objects/search?images_exist=0&page_size=5&data_profile=full",
        // Workshop / attributed
        "https://api.vam.ac.uk/v2/objects/search?q=workshop&page_size=5&data_profile=full",
        // Contemporary / likely restricted
        "https://api.vam.ac.uk/v2/objects/search?year_made_from=2000&images_exist=1&page_size=5&data_profile=full",
        // General rich records with images
        "https://api.vam.ac.uk/v2/objects/search?images_exist=1&page_size=15&data_profile=full",
    ];

    let mut picked: Vec<(String, Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (q_idx, url) in queries.iter().enumerate() {
        let resp: Value = client
            .get(*url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let Some(records) = resp.get("records").and_then(Value::as_array) else {
            continue;
        };
        let mut added_for_query = 0usize;
        let cap = match q_idx {
            0 => 3, // BCE
            1 => 2, // missing images
            2 => 3, // workshop
            3 => 3, // modern
            _ => count,
        };
        for item in records {
            if picked.len() >= count || added_for_query >= cap {
                break;
            }
            let Some(id) = item.get("systemNumber").and_then(Value::as_str) else {
                continue;
            };
            if seen.insert(id.to_string()) {
                picked.push((id.to_string(), item.clone()));
                added_for_query += 1;
            }
        }
    }

    anyhow::ensure!(
        picked.len() == count,
        "Expected {count} V&A fixtures, got {}",
        picked.len()
    );
    Ok(picked)
}

async fn pull_smg(client: &Client, count: usize) -> Result<Vec<(String, Value)>> {
    let queries = [
        // Missing image
        "https://collection.sciencemuseumgroup.org.uk/search/objects?filter[has_image]=false&page[size]=5",
        // Ancient / BCE
        "https://collection.sciencemuseumgroup.org.uk/search/objects?q=roman&page[size]=5",
        // Manufacturers & multi-part dimensions
        "https://collection.sciencemuseumgroup.org.uk/search/objects?q=steam+engine&page[size]=5",
        // Cameras / photography
        "https://collection.sciencemuseumgroup.org.uk/search/objects?q=camera&page[size]=5",
        // General
        "https://collection.sciencemuseumgroup.org.uk/search/objects?page[size]=15",
    ];

    let mut picked: Vec<(String, Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (q_idx, url) in queries.iter().enumerate() {
        let resp: Value = client
            .get(*url)
            .header("Accept", "application/json")
            .header(
                "User-Agent",
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .header("X-Curio-Client", USER_AGENT)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let Some(data) = resp.get("data").and_then(Value::as_array) else {
            continue;
        };
        let mut added_for_query = 0usize;
        let cap = match q_idx {
            0 => 2, // missing image
            1 => 3, // ancient/roman
            2 => 3, // steam engine
            3 => 3, // camera
            _ => count,
        };
        for item in data {
            if picked.len() >= count || added_for_query >= cap {
                break;
            }
            let Some(id) = item.get("id").and_then(Value::as_str) else {
                continue;
            };
            if seen.insert(id.to_string()) {
                picked.push((id.to_string(), item.clone()));
                added_for_query += 1;
            }
        }
    }

    anyhow::ensure!(
        picked.len() == count,
        "Expected {count} SMG fixtures, got {}",
        picked.len()
    );
    Ok(picked)
}

async fn pull_cma(client: &Client, count: usize) -> Result<Vec<(String, Value)>> {
    let queries = [
        // BCE ancient artifacts
        "https://openaccess-api.clevelandart.org/api/artworks/?created_before=-1&has_image=1&limit=5",
        // Missing image
        "https://openaccess-api.clevelandart.org/api/artworks/?has_image=0&limit=4",
        // 3D Sketchfab models (filter for sketchfab_id != null)
        "https://openaccess-api.clevelandart.org/api/artworks/?q=armor&has_image=1&limit=40",
        // Non-CC0 / copyrighted modern works
        "https://openaccess-api.clevelandart.org/api/artworks/?created_after=1970&has_image=1&limit=8",
        // General CC0 highlights
        "https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1&limit=15",
    ];

    let mut picked: Vec<(String, Value)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for (q_idx, url) in queries.iter().enumerate() {
        let resp: Value = client
            .get(*url)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let Some(data) = resp.get("data").and_then(Value::as_array) else {
            continue;
        };
        let mut added_for_query = 0usize;
        let cap = match q_idx {
            0 => 3, // BCE
            1 => 2, // missing image
            2 => 2, // 3D sketchfab if present
            3 => 3, // modern / copyrighted
            _ => count,
        };
        for item in data {
            if picked.len() >= count || added_for_query >= cap {
                break;
            }
            if q_idx == 2
                && item
                    .get("sketchfab_id")
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
            {
                continue;
            }
            let Some(id) = item.get("id").and_then(Value::as_i64) else {
                continue;
            };
            let id_str = id.to_string();
            if seen.insert(id_str.clone()) {
                picked.push((id_str, item.clone()));
                added_for_query += 1;
            }
        }
    }

    anyhow::ensure!(
        picked.len() == count,
        "Expected {count} CMA fixtures, got {}",
        picked.len()
    );
    Ok(picked)
}
