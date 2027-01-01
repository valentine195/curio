use crate::state::AppState;
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{Datelike, Duration, Utc};
use curio_db::exhibitions::CURATED_EXHIBITIONS;
use curio_db::users::get_public_collection_by_slug;
use sqlx::Row;
use uuid::Uuid;

const SITEMAP_CHUNK_SIZE: i64 = 5_000;

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub async fn robots_txt(State(state): State<AppState>) -> Response {
    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let body = format!(
        "User-agent: *\nAllow: /\nDisallow: /api/\nDisallow: /saved\nDisallow: /signin\n\nSitemap: {base}/sitemap.xml\n"
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400"),
    );
    (StatusCode::OK, headers, body).into_response()
}

pub async fn sitemap_index(State(state): State<AppState>) -> Response {
    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*)::bigint FROM objects WHERE is_archived = false")
        .fetch_one(&state.pool)
        .await
        .unwrap_or(0);
    let pages = ((total + SITEMAP_CHUNK_SIZE - 1) / SITEMAP_CHUNK_SIZE).max(1);
    let today = Utc::now().format("%Y-%m-%d").to_string();

    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
"#,
    );
    xml.push_str(&format!(
        "  <sitemap><loc>{base}/sitemap-static.xml</loc><lastmod>{today}</lastmod></sitemap>\n"
    ));
    for p in 1..=pages {
        xml.push_str(&format!(
            "  <sitemap><loc>{base}/sitemaps/objects/{p}.xml</loc><lastmod>{today}</lastmod></sitemap>\n"
        ));
    }
    xml.push_str("</sitemapindex>\n");

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    (StatusCode::OK, headers, xml).into_response()
}

pub async fn sitemap_static(State(state): State<AppState>) -> Response {
    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let today = Utc::now().format("%Y-%m-%d").to_string();

    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
"#,
    );

    for (path, prio) in [
        ("/", "1.0"),
        ("/collections", "0.9"),
        ("/timeline", "0.9"),
        ("/exhibitions", "0.9"),
        ("/galleries", "0.8"),
        ("/attribution", "0.5"),
        ("/status", "0.4"),
    ] {
        xml.push_str(&format!(
            "  <url><loc>{base}{path}</loc><lastmod>{today}</lastmod><priority>{prio}</priority></url>\n"
        ));
    }

    for ex in CURATED_EXHIBITIONS {
        xml.push_str(&format!(
            "  <url><loc>{base}/exhibitions/{}</loc><lastmod>{today}</lastmod><priority>0.8</priority></url>\n",
            escape_xml(ex.slug)
        ));
    }

    // Include public community galleries
    if let Ok(rows) = sqlx::query(
        r#"
        SELECT c.slug, c.updated_at
        FROM user_collections c
        WHERE c.is_public = true
          AND EXISTS (SELECT 1 FROM user_collection_items ci WHERE ci.collection_id = c.id)
        ORDER BY c.updated_at DESC
        LIMIT 500
        "#,
    )
    .fetch_all(&state.pool)
    .await
    {
        for r in rows {
            let slug: String = r.get("slug");
            let updated: chrono::DateTime<Utc> = r.get("updated_at");
            xml.push_str(&format!(
                "  <url><loc>{base}/c/{}</loc><lastmod>{}</lastmod><priority>0.7</priority></url>\n",
                escape_xml(&slug),
                updated.format("%Y-%m-%d")
            ));
        }
    }

    xml.push_str("</urlset>\n");

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    (StatusCode::OK, headers, xml).into_response()
}

pub async fn sitemap_objects(
    State(state): State<AppState>,
    Path(page_raw): Path<String>,
) -> Response {
    let page: i64 = page_raw
        .strip_suffix(".xml")
        .unwrap_or(&page_raw)
        .parse()
        .unwrap_or(0);
    if page < 1 || page > 200 {
        return (StatusCode::NOT_FOUND, "Sitemap page not found").into_response();
    }
    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let offset = (page - 1) * SITEMAP_CHUNK_SIZE;

    let rows = match sqlx::query(
        r#"
        SELECT id, updated_at
        FROM objects
        WHERE is_archived = false
        ORDER BY quality_score DESC, id ASC
        LIMIT $1 OFFSET $2
        "#,
    )
    .bind(SITEMAP_CHUNK_SIZE)
    .bind(offset)
    .fetch_all(&state.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "Failed querying sitemap chunk");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Sitemap error").into_response();
        }
    };

    let mut xml = String::with_capacity(rows.len() * 110 + 256);
    xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
"#,
    );
    for r in rows {
        let id: Uuid = r.get("id");
        let updated: chrono::DateTime<Utc> = r.get("updated_at");
        xml.push_str(&format!(
            "  <url><loc>{base}/collections/{id}</loc><lastmod>{}</lastmod></url>\n",
            updated.format("%Y-%m-%d")
        ));
    }
    xml.push_str("</urlset>\n");

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    (StatusCode::OK, headers, xml).into_response()
}

/// Deterministic Atom 1.0 feed of Curio's "Object of the Day" for the past 14 days.
pub async fn atom_feed(State(state): State<AppState>) -> Response {
    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let today = Utc::now().date_naive();

    let mut entries = String::new();
    for days_ago in 0..14i64 {
        let day = today - Duration::days(days_ago);
        let seed = format!("curio-ootd-{}", day.format("%Y-%m-%d"));
        let row = sqlx::query(
            r#"
            SELECT
                o.id,
                o.title,
                o.display_date,
                o.summary,
                s.display_name AS source_name,
                mk.name AS primary_maker,
                md.id AS primary_media_id
            FROM objects o
            JOIN sources s ON s.id = o.source_id
            LEFT JOIN LATERAL (
                SELECT name FROM object_makers
                WHERE object_id = o.id
                ORDER BY position ASC, name ASC
                LIMIT 1
            ) mk ON true
            LEFT JOIN LATERAL (
                SELECT id FROM object_media
                WHERE object_id = o.id
                  AND kind IN ('iiif', 'direct_image')
                  AND status <> 'broken'
                ORDER BY is_primary DESC, position ASC
                LIMIT 1
            ) md ON true
            WHERE o.is_archived = false
              AND o.has_primary_image = true
              AND o.quality_score >= 75
              AND md.id IS NOT NULL
            ORDER BY md5(o.id::text || $1)
            LIMIT 1
            "#,
        )
        .bind(&seed)
        .fetch_optional(&state.pool)
        .await
        .ok()
        .flatten();

        if let Some(r) = row {
            let id: Uuid = r.get("id");
            let title: String = r.get("title");
            let source_name: String = r.get("source_name");
            let display_date: Option<String> = r.get("display_date");
            let summary: Option<String> = r.get("summary");
            let maker: Option<String> = r.get("primary_maker");
            let media_id: Option<Uuid> = r.get("primary_media_id");

            let url = format!("{base}/collections/{id}");
            let published = format!("{}T12:00:00Z", day.format("%Y-%m-%d"));

            let mut parts: Vec<String> = Vec::new();
            if let Some(m) = maker {
                parts.push(m);
            }
            if let Some(d) = display_date {
                parts.push(d);
            }
            parts.push(source_name);
            let meta_line = parts.join(" · ");
            let body_summary = summary
                .map(|s| format!("{meta_line}\n\n{s}"))
                .unwrap_or(meta_line);

            let enclosure = media_id
                .map(|mid| {
                    format!(
                        "    <link rel=\"enclosure\" type=\"image/jpeg\" href=\"{base}/media/{mid}?w=800&amp;fmt=jpeg\"/>\n"
                    )
                })
                .unwrap_or_default();

            entries.push_str(&format!(
                "  <entry>\n    <id>urn:curio:ootd:{day}:{id}</id>\n    <title>{title}</title>\n    <link rel=\"alternate\" href=\"{url}\"/>\n{enclosure}    <updated>{published}</updated>\n    <summary>{summary}</summary>\n  </entry>\n",
                day = day.format("%Y-%m-%d"),
                title = escape_xml(&title),
                url = escape_xml(&url),
                enclosure = enclosure,
                published = published,
                summary = escape_xml(&body_summary),
            ));
        }
    }

    let updated_now = format!("{}T12:00:00Z", today.format("%Y-%m-%d"));
    let year = today.year();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <id>{base}/feed.xml</id>
  <title>Curio — Object of the Day</title>
  <subtitle>Daily museum discoveries across ten open collections.</subtitle>
  <link rel="self" href="{base}/feed.xml"/>
  <link rel="alternate" href="{base}/"/>
  <updated>{updated_now}</updated>
  <rights>Catalog records and imagery belong to their respective museums and rights holders ({year}).</rights>
{entries}</feed>
"#
    );

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/atom+xml; charset=utf-8"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=3600"),
    );
    (StatusCode::OK, headers, xml).into_response()
}

/// Server-rendered OpenGraph HTML preview for shared `/c/:slug` community collections.
pub async fn shared_collection_opengraph(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Response {
    let col = match get_public_collection_by_slug(&state.pool, &slug).await {
        Ok(Some(c)) => c,
        Ok(None) => return (StatusCode::NOT_FOUND, "Collection not found").into_response(),
        Err(e) => {
            tracing::error!(error = %e, "Failed loading shared collection for OpenGraph");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Internal error").into_response();
        }
    };

    let base = state.auth_config.public_base_url.trim_end_matches('/');
    let canonical_url = format!("{base}/c/{}", col.slug);
    let page_title = format!("{} · Curio Gallery", col.name);
    let description = format!(
        "Curated by {} — {} museum {} across open collections on Curio.",
        col.owner_name,
        col.item_count,
        if col.item_count == 1 { "work" } else { "works" }
    );

    let first_img = col
        .items
        .iter()
        .find_map(|i| i.primary_media_id)
        .map(|mid| format!("{base}/media/{mid}?w=800&fmt=jpeg"));

    let (image_meta, twitter_card) = if let Some(img_url) = first_img {
        let img_esc = escape_xml(&img_url);
        (
            format!(
                "  <meta property=\"og:image\" content=\"{img_esc}\">\n  <meta name=\"twitter:image\" content=\"{img_esc}\">"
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
  <meta property="og:type" content="website">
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
  <p><a href="{url_esc}">View gallery on Curio</a></p>
</body>
</html>"#,
        title_esc = escape_xml(&page_title),
        og_title_esc = escape_xml(&col.name),
        desc_esc = escape_xml(&description),
        url_esc = escape_xml(&canonical_url),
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
        HeaderValue::from_static("public, max-age=1800"),
    );
    (StatusCode::OK, headers, html).into_response()
}
