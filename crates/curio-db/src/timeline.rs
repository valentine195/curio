use crate::models::ObjectSummary;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, QueryBuilder, Row};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
pub struct EraDefinition {
    pub slug: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub year_min: i32,
    pub year_max: i32,
}

pub const TIMELINE_ERAS: &[EraDefinition] = &[
    EraDefinition {
        slug: "antiquity",
        label: "Ancient World",
        short_label: "Pre-500 BCE",
        year_min: -4000,
        year_max: -501,
    },
    EraDefinition {
        slug: "classical",
        label: "Classical Antiquity",
        short_label: "500–1 BCE",
        year_min: -500,
        year_max: 0,
    },
    EraDefinition {
        slug: "first-millennium",
        label: "First Millennium",
        short_label: "1–999 CE",
        year_min: 1,
        year_max: 999,
    },
    EraDefinition {
        slug: "medieval",
        label: "Medieval & Silk Road",
        short_label: "1000–1499",
        year_min: 1000,
        year_max: 1499,
    },
    EraDefinition {
        slug: "early-modern",
        label: "Renaissance & Baroque",
        short_label: "1500–1699",
        year_min: 1500,
        year_max: 1699,
    },
    EraDefinition {
        slug: "enlightenment",
        label: "Age of Enlightenment",
        short_label: "1700–1799",
        year_min: 1700,
        year_max: 1799,
    },
    EraDefinition {
        slug: "early-19th",
        label: "Early Industrial Era",
        short_label: "1800–1849",
        year_min: 1800,
        year_max: 1849,
    },
    EraDefinition {
        slug: "late-19th",
        label: "Gilded & Victorian",
        short_label: "1850–1899",
        year_min: 1850,
        year_max: 1899,
    },
    EraDefinition {
        slug: "early-20th",
        label: "Early 20th Century",
        short_label: "1900–1949",
        year_min: 1900,
        year_max: 1949,
    },
    EraDefinition {
        slug: "modern",
        label: "Space Age & Modern",
        short_label: "1950–Present",
        year_min: 1950,
        year_max: 2030,
    },
];

pub fn find_era(slug: &str) -> Option<&'static EraDefinition> {
    TIMELINE_ERAS
        .iter()
        .find(|e| e.slug.eq_ignore_ascii_case(slug.trim()))
}

#[derive(Debug, Clone, Default)]
pub struct TimelineQuery {
    pub era: Option<String>,
    pub from: Option<i32>,
    pub to: Option<i32>,
    pub sources: Vec<String>,
    pub q: Option<String>,
    pub public_domain: Option<bool>,
    pub has_3d: Option<bool>,
    pub per_museum: i64,
}

fn push_timeline_filters<'a>(qb: &mut QueryBuilder<'a, Postgres>, query: &'a TimelineQuery) {
    if !query.sources.is_empty() {
        qb.push(" AND o.source_id = ANY(");
        qb.push_bind(&query.sources);
        qb.push(")");
    }
    if query.public_domain == Some(true) {
        qb.push(" AND o.is_public_domain = true");
    }
    if query.has_3d == Some(true) {
        qb.push(" AND o.has_3d_model = true");
    }
    if let Some(ref q) = query.q {
        let trimmed = q.trim();
        if !trimmed.is_empty() {
            qb.push(" AND (o.search_vector @@ websearch_to_tsquery('english', ");
            qb.push_bind(trimmed);
            qb.push(") OR o.title ILIKE ");
            qb.push_bind(format!("%{trimmed}%"));
            qb.push(")");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEraBucket {
    pub slug: String,
    pub label: String,
    pub short_label: String,
    pub year_min: i32,
    pub year_max: i32,
    pub count: i64,
    pub museum_count: i64,
    pub bins: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineMuseumLane {
    pub source_id: String,
    pub source_name: String,
    pub total_count: i64,
    pub items: Vec<ObjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineResponse {
    pub from: i32,
    pub to: i32,
    pub active_era: Option<String>,
    pub total_in_window: i64,
    pub total_dated: i64,
    pub eras: Vec<TimelineEraBucket>,
    pub museums: Vec<TimelineMuseumLane>,
    pub chronological: Vec<ObjectSummary>,
}

pub async fn get_timeline(
    pool: &PgPool,
    query: &TimelineQuery,
) -> Result<TimelineResponse, sqlx::Error> {
    let per_museum = query.per_museum.clamp(1, 6);

    // Resolve active window: explicit from/to wins, then named era, else default to late-19th (all 10 museums)
    let (from, to, active_era) = if let (Some(f), Some(t)) = (query.from, query.to) {
        let lo = f.min(t).clamp(-5000, 2030);
        let hi = f.max(t).clamp(-5000, 2030);
        let matched = TIMELINE_ERAS
            .iter()
            .find(|e| e.year_min == lo && e.year_max == hi)
            .map(|e| e.slug.to_string());
        (lo, hi, matched)
    } else if let Some(ref slug) = query.era
        && let Some(era) = find_era(slug)
    {
        (era.year_min, era.year_max, Some(era.slug.to_string()))
    } else {
        let def = find_era("late-19th").unwrap();
        (def.year_min, def.year_max, Some(def.slug.to_string()))
    };

    // 1. Real year-level histogram across the catalog (10 sub-bins per era + exact museum counts)
    let mut qb_eras = QueryBuilder::<Postgres>::new(
        r#"
        SELECT o.year_start, o.source_id, COUNT(*)::bigint AS total
        FROM objects o
        WHERE o.is_archived = false
          AND o.year_start IS NOT NULL
          AND o.year_start BETWEEN -4000 AND 2030
        "#,
    );
    push_timeline_filters(&mut qb_eras, query);
    qb_eras.push(" GROUP BY o.year_start, o.source_id");

    let era_rows = qb_eras.build().fetch_all(pool).await?;
    let mut era_totals = vec![0i64; TIMELINE_ERAS.len()];
    let mut era_museums: Vec<std::collections::HashSet<String>> =
        vec![std::collections::HashSet::new(); TIMELINE_ERAS.len()];
    let mut era_bins: Vec<[i64; 10]> = vec![[0i64; 10]; TIMELINE_ERAS.len()];
    let mut total_dated = 0i64;

    for r in era_rows {
        let year: i32 = r.get("year_start");
        let source_id: String = r.get("source_id");
        let cnt: i64 = r.get("total");
        total_dated += cnt;

        if let Some((idx, def)) = TIMELINE_ERAS
            .iter()
            .enumerate()
            .find(|(_, e)| year >= e.year_min && year <= e.year_max)
        {
            era_totals[idx] += cnt;
            era_museums[idx].insert(source_id);
            let span = (def.year_max - def.year_min + 1).max(1) as f64;
            let bin = (((year - def.year_min) as f64 / span) * 10.0)
                .floor()
                .clamp(0.0, 9.0) as usize;
            era_bins[idx][bin] += cnt;
        }
    }

    let eras: Vec<TimelineEraBucket> = TIMELINE_ERAS
        .iter()
        .enumerate()
        .map(|(idx, e)| TimelineEraBucket {
            slug: e.slug.to_string(),
            label: e.label.to_string(),
            short_label: e.short_label.to_string(),
            year_min: e.year_min,
            year_max: e.year_max,
            count: era_totals[idx],
            museum_count: era_museums[idx].len() as i64,
            bins: era_bins[idx].to_vec(),
        })
        .collect();

    // 2. Per-museum counts in the active window
    let mut qb_counts = QueryBuilder::<Postgres>::new(
        r#"
        SELECT o.source_id, s.display_name AS source_name, COUNT(*)::bigint AS total_count
        FROM objects o
        JOIN sources s ON s.id = o.source_id
        WHERE o.is_archived = false
          AND o.year_start IS NOT NULL
          AND o.year_start >= 
        "#,
    );
    qb_counts.push_bind(from);
    qb_counts.push(" AND o.year_start <= ");
    qb_counts.push_bind(to);
    push_timeline_filters(&mut qb_counts, query);
    qb_counts.push(" GROUP BY o.source_id, s.display_name ORDER BY total_count DESC, o.source_id ASC");

    let count_rows = qb_counts.build().fetch_all(pool).await?;
    let mut total_in_window = 0i64;
    let mut lane_order: Vec<(String, String, i64)> = Vec::with_capacity(count_rows.len());
    for r in count_rows {
        let sid: String = r.get("source_id");
        let sname: String = r.get("source_name");
        let cnt: i64 = r.get("total_count");
        total_in_window += cnt;
        lane_order.push((sid, sname, cnt));
    }

    // 3. Top `per_museum` visual artifacts per museum in the active window
    let mut qb_items = QueryBuilder::<Postgres>::new(
        r#"
        WITH ranked AS (
            SELECT
                o.id,
                o.source_id,
                s.display_name AS source_name,
                o.external_id,
                o.title,
                o.object_type,
                o.display_date,
                o.year_start,
                o.year_end,
                o.license::text AS license,
                o.is_public_domain,
                o.has_primary_image,
                o.has_3d_model,
                o.quality_score,
                ROW_NUMBER() OVER (
                    PARTITION BY o.source_id
                    ORDER BY o.has_primary_image DESC, o.quality_score DESC, o.year_start ASC, o.id ASC
                ) AS rn
            FROM objects o
            JOIN sources s ON s.id = o.source_id
            WHERE o.is_archived = false
              AND o.year_start IS NOT NULL
              AND o.year_start >= 
        "#,
    );
    qb_items.push_bind(from);
    qb_items.push(" AND o.year_start <= ");
    qb_items.push_bind(to);
    push_timeline_filters(&mut qb_items, query);
    qb_items.push(
        r#"
        )
        SELECT
            r.id,
            r.source_id,
            r.source_name,
            r.external_id,
            r.title,
            r.object_type,
            r.display_date,
            r.year_start,
            r.year_end,
            r.license,
            r.is_public_domain,
            r.has_primary_image,
            r.has_3d_model,
            r.quality_score,
            mk.name AS primary_maker,
            md.id AS primary_media_id,
            md.alt_text AS primary_alt_text
        FROM ranked r
        LEFT JOIN LATERAL (
            SELECT name FROM object_makers
            WHERE object_id = r.id
            ORDER BY position ASC, name ASC
            LIMIT 1
        ) mk ON true
        LEFT JOIN LATERAL (
            SELECT id, alt_text FROM object_media
            WHERE object_id = r.id
              AND kind IN ('iiif', 'direct_image')
              AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC
            LIMIT 1
        ) md ON true
        WHERE r.rn <= 
        "#,
    );
    qb_items.push_bind(per_museum);
    qb_items.push(" ORDER BY r.source_id ASC, r.rn ASC");

    let item_rows = qb_items.build().fetch_all(pool).await?;
    let mut by_source: HashMap<String, Vec<ObjectSummary>> = HashMap::new();
    let mut chronological: Vec<ObjectSummary> = Vec::with_capacity(item_rows.len());

    for r in item_rows {
        let primary_media_id: Option<Uuid> = r.get("primary_media_id");
        let obj = ObjectSummary {
            id: r.get("id"),
            source_id: r.get("source_id"),
            source_name: r.get("source_name"),
            external_id: r.get("external_id"),
            title: r.get("title"),
            object_type: r.get("object_type"),
            display_date: r.get("display_date"),
            year_start: r.get("year_start"),
            year_end: r.get("year_end"),
            license: r.get("license"),
            is_public_domain: r.get("is_public_domain"),
            has_primary_image: r.get("has_primary_image"),
            has_3d_model: r.get("has_3d_model"),
            quality_score: r.get("quality_score"),
            primary_maker: r.get("primary_maker"),
            primary_media_id,
            primary_image_url: primary_media_id.map(|id| format!("/media/{id}?w=400&fmt=webp")),
            primary_alt_text: r.get("primary_alt_text"),
        };
        chronological.push(obj.clone());
        by_source.entry(obj.source_id.clone()).or_default().push(obj);
    }

    chronological.sort_by(|a, b| {
        a.year_start
            .unwrap_or(i32::MAX)
            .cmp(&b.year_start.unwrap_or(i32::MAX))
            .then_with(|| b.quality_score.cmp(&a.quality_score))
            .then_with(|| a.title.cmp(&b.title))
    });

    let museums: Vec<TimelineMuseumLane> = lane_order
        .into_iter()
        .map(|(source_id, source_name, total_count)| {
            let items = by_source.remove(&source_id).unwrap_or_default();
            TimelineMuseumLane {
                source_id,
                source_name,
                total_count,
                items,
            }
        })
        .collect();

    Ok(TimelineResponse {
        from,
        to,
        active_era,
        total_in_window,
        total_dated,
        eras,
        museums,
        chronological,
    })
}
