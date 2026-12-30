use crate::models::ObjectSummary;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub email: Option<String>,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PasskeyRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub credential_id: Vec<u8>,
    pub passkey_json: Value,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasskeySummaryDto {
    pub id: Uuid,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserCollectionDto {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub is_default: bool,
    pub is_public: bool,
    pub item_count: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicCollectionDto {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub owner_name: String,
    pub item_count: i64,
    pub items: Vec<ObjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItemDto {
    pub viewed_at: DateTime<Utc>,
    pub view_count: i32,
    #[serde(flatten)]
    pub object: ObjectSummary,
}

fn row_to_object_summary(row: &sqlx::postgres::PgRow) -> ObjectSummary {
    let primary_media_id: Option<Uuid> = row.get("primary_media_id");
    let primary_image_url = primary_media_id.map(|mid| format!("/media/{mid}?w=400&fmt=webp"));
    ObjectSummary {
        id: row.get("id"),
        source_id: row.get("source_id"),
        source_name: row.get("source_name"),
        external_id: row.get("external_id"),
        title: row.get("title"),
        object_type: row.get("object_type"),
        display_date: row.get("display_date"),
        year_start: row.get("year_start"),
        year_end: row.get("year_end"),
        license: row.get("license"),
        is_public_domain: row.get("is_public_domain"),
        has_primary_image: row.get("has_primary_image"),
        has_3d_model: row.get("has_3d_model"),
        quality_score: row.get("quality_score"),
        primary_maker: row.get("primary_maker"),
        primary_media_id,
        primary_image_url,
        primary_alt_text: row.get("primary_alt_text"),
    }
}

fn make_slug(name: &str) -> String {
    let base: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let prefix = if base.is_empty() {
        "collection".to_string()
    } else {
        base.chars().take(36).collect()
    };
    let short = &Uuid::new_v4().simple().to_string()[..8];
    format!("{prefix}-{short}")
}

/// Finds or creates a user for an OAuth provider identity (`google` or `apple`),
/// automatically linking by verified email when a matching user already exists.
pub async fn upsert_oauth_user(
    pool: &PgPool,
    provider: &str,
    provider_user_id: &str,
    email: Option<&str>,
    display_name: &str,
    avatar_url: Option<&str>,
) -> Result<UserRow, sqlx::Error> {
    let mut tx = pool.begin().await?;

    // 1. Existing oauth_account?
    let existing_user: Option<UserRow> = sqlx::query_as::<_, UserRow>(
        r#"
        SELECT u.id, u.email, u.display_name, u.avatar_url, u.created_at
        FROM oauth_accounts oa
        JOIN users u ON u.id = oa.user_id
        WHERE oa.provider = $1 AND oa.provider_user_id = $2
        "#,
    )
    .bind(provider)
    .bind(provider_user_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(u) = existing_user {
        if let Some(av) = avatar_url
            && u.avatar_url.is_none()
        {
            let _ = sqlx::query("UPDATE users SET avatar_url = $2, updated_at = now() WHERE id = $1")
                .bind(u.id)
                .bind(av)
                .execute(&mut *tx)
                .await;
        }
        tx.commit().await?;
        return Ok(u);
    }

    // 2. Existing user with matching email?
    let clean_email = email.map(|e| e.trim().to_ascii_lowercase()).filter(|e| !e.is_empty());
    let mut user: Option<UserRow> = None;
    if let Some(ref em) = clean_email {
        user = sqlx::query_as::<_, UserRow>(
            "SELECT id, email, display_name, avatar_url, created_at FROM users WHERE lower(email) = $1",
        )
        .bind(em)
        .fetch_optional(&mut *tx)
        .await?;
    }

    let user = match user {
        Some(u) => u,
        None => {
            let name = if display_name.trim().is_empty() {
                clean_email
                    .as_deref()
                    .and_then(|e| e.split('@').next())
                    .unwrap_or("Collector")
                    .to_string()
            } else {
                display_name.trim().to_string()
            };
            sqlx::query_as::<_, UserRow>(
                r#"
                INSERT INTO users (email, display_name, avatar_url)
                VALUES ($1, $2, $3)
                RETURNING id, email, display_name, avatar_url, created_at
                "#,
            )
            .bind(clean_email.as_deref())
            .bind(&name)
            .bind(avatar_url)
            .fetch_one(&mut *tx)
            .await?
        }
    };

    sqlx::query(
        r#"
        INSERT INTO oauth_accounts (user_id, provider, provider_user_id, email)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (provider, provider_user_id) DO NOTHING
        "#,
    )
    .bind(user.id)
    .bind(provider)
    .bind(provider_user_id)
    .bind(clean_email.as_deref())
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    let _ = ensure_default_collection(pool, user.id).await;
    Ok(user)
}

pub async fn create_user(
    pool: &PgPool,
    email: Option<&str>,
    display_name: &str,
) -> Result<UserRow, sqlx::Error> {
    let clean_email = email.map(|e| e.trim().to_ascii_lowercase()).filter(|e| !e.is_empty());
    let name = if display_name.trim().is_empty() {
        "Collector".to_string()
    } else {
        display_name.trim().chars().take(80).collect()
    };
    let user = sqlx::query_as::<_, UserRow>(
        r#"
        INSERT INTO users (email, display_name)
        VALUES ($1, $2)
        RETURNING id, email, display_name, avatar_url, created_at
        "#,
    )
    .bind(clean_email.as_deref())
    .bind(&name)
    .fetch_one(pool)
    .await?;
    let _ = ensure_default_collection(pool, user.id).await;
    Ok(user)
}

pub async fn get_user_by_id(pool: &PgPool, user_id: Uuid) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, email, display_name, avatar_url, created_at FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await
}

pub async fn create_session(
    pool: &PgPool,
    user_id: Uuid,
    token_hash: &[u8],
    ttl_days: i64,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        INSERT INTO user_sessions (user_id, token_hash, expires_at)
        VALUES ($1, $2, now() + make_interval(days => $3))
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(token_hash)
    .bind(ttl_days as i32)
    .fetch_one(pool)
    .await
}

pub async fn get_user_by_session_hash(
    pool: &PgPool,
    token_hash: &[u8],
) -> Result<Option<UserRow>, sqlx::Error> {
    sqlx::query_as::<_, UserRow>(
        r#"
        SELECT u.id, u.email, u.display_name, u.avatar_url, u.created_at
        FROM user_sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.token_hash = $1 AND s.expires_at > now()
        "#,
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

pub async fn delete_session_by_hash(pool: &PgPool, token_hash: &[u8]) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_sessions WHERE token_hash = $1")
        .bind(token_hash)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn save_oauth_state(
    pool: &PgPool,
    state: &str,
    provider: &str,
    pkce_verifier: Option<&str>,
    nonce: Option<&str>,
    return_to: Option<&str>,
) -> Result<(), sqlx::Error> {
    // Opportunistically clean expired states
    let _ = sqlx::query("DELETE FROM oauth_states WHERE expires_at < now()")
        .execute(pool)
        .await;
    sqlx::query(
        r#"
        INSERT INTO oauth_states (state, provider, pkce_verifier, nonce, return_to, expires_at)
        VALUES ($1, $2, $3, $4, $5, now() + interval '15 minutes')
        "#,
    )
    .bind(state)
    .bind(provider)
    .bind(pkce_verifier)
    .bind(nonce)
    .bind(return_to)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn consume_oauth_state(
    pool: &PgPool,
    state: &str,
    provider: &str,
) -> Result<Option<(Option<String>, Option<String>, Option<String>)>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        DELETE FROM oauth_states
        WHERE state = $1 AND provider = $2 AND expires_at > now()
        RETURNING pkce_verifier, nonce, return_to
        "#,
    )
    .bind(state)
    .bind(provider)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| (r.get("pkce_verifier"), r.get("nonce"), r.get("return_to"))))
}

pub async fn save_webauthn_challenge(
    pool: &PgPool,
    kind: &str,
    user_id: Option<Uuid>,
    display_name: Option<&str>,
    state_json: &Value,
) -> Result<Uuid, sqlx::Error> {
    let _ = sqlx::query("DELETE FROM webauthn_challenges WHERE expires_at < now()")
        .execute(pool)
        .await;
    sqlx::query_scalar(
        r#"
        INSERT INTO webauthn_challenges (kind, user_id, display_name, state_json, expires_at)
        VALUES ($1, $2, $3, $4, now() + interval '10 minutes')
        RETURNING id
        "#,
    )
    .bind(kind)
    .bind(user_id)
    .bind(display_name)
    .bind(state_json)
    .fetch_one(pool)
    .await
}

pub async fn consume_webauthn_challenge(
    pool: &PgPool,
    id: Uuid,
    kind: &str,
) -> Result<Option<(Option<Uuid>, Option<String>, Value)>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        DELETE FROM webauthn_challenges
        WHERE id = $1 AND kind = $2 AND expires_at > now()
        RETURNING user_id, display_name, state_json
        "#,
    )
    .bind(id)
    .bind(kind)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| (r.get("user_id"), r.get("display_name"), r.get("state_json"))))
}

pub async fn insert_passkey(
    pool: &PgPool,
    user_id: Uuid,
    credential_id: &[u8],
    passkey_json: &Value,
    label: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        INSERT INTO user_passkeys (user_id, credential_id, passkey_json, label)
        VALUES ($1, $2, $3, $4)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(credential_id)
    .bind(passkey_json)
    .bind(label)
    .fetch_one(pool)
    .await
}

pub async fn list_user_passkeys(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<PasskeyRow>, sqlx::Error> {
    sqlx::query_as::<_, PasskeyRow>(
        r#"
        SELECT id, user_id, credential_id, passkey_json, label, created_at, last_used_at
        FROM user_passkeys
        WHERE user_id = $1
        ORDER BY created_at DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn find_passkey_by_credential_id(
    pool: &PgPool,
    credential_id: &[u8],
) -> Result<Option<PasskeyRow>, sqlx::Error> {
    sqlx::query_as::<_, PasskeyRow>(
        r#"
        SELECT id, user_id, credential_id, passkey_json, label, created_at, last_used_at
        FROM user_passkeys
        WHERE credential_id = $1
        "#,
    )
    .bind(credential_id)
    .fetch_optional(pool)
    .await
}

pub async fn update_passkey_json(
    pool: &PgPool,
    id: Uuid,
    passkey_json: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE user_passkeys SET passkey_json = $2, last_used_at = now() WHERE id = $1",
    )
    .bind(id)
    .bind(passkey_json)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn delete_user_passkey(
    pool: &PgPool,
    user_id: Uuid,
    passkey_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let rows = sqlx::query("DELETE FROM user_passkeys WHERE id = $1 AND user_id = $2")
        .bind(passkey_id)
        .bind(user_id)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(rows > 0)
}

pub async fn ensure_default_collection(pool: &PgPool, user_id: Uuid) -> Result<Uuid, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM user_collections WHERE user_id = $1 AND is_default = true LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    {
        return Ok(id);
    }

    let slug = make_slug("saved");
    sqlx::query_scalar(
        r#"
        INSERT INTO user_collections (user_id, name, slug, is_default, is_public)
        VALUES ($1, 'Saved', $2, true, false)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(&slug)
    .fetch_one(pool)
    .await
}

pub async fn list_user_collections(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<UserCollectionDto>, sqlx::Error> {
    let _ = ensure_default_collection(pool, user_id).await?;
    let rows = sqlx::query(
        r#"
        SELECT
            c.id,
            c.name,
            c.slug,
            c.is_default,
            c.is_public,
            c.created_at,
            c.updated_at,
            COUNT(ci.object_id)::bigint AS item_count
        FROM user_collections c
        LEFT JOIN user_collection_items ci ON ci.collection_id = c.id
        WHERE c.user_id = $1
        GROUP BY c.id
        ORDER BY c.is_default DESC, c.created_at ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| UserCollectionDto {
            id: r.get("id"),
            name: r.get("name"),
            slug: r.get("slug"),
            is_default: r.get("is_default"),
            is_public: r.get("is_public"),
            item_count: r.get("item_count"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect())
}

pub async fn create_user_collection(
    pool: &PgPool,
    user_id: Uuid,
    name: &str,
    is_public: bool,
) -> Result<UserCollectionDto, sqlx::Error> {
    let clean: String = name.trim().chars().take(80).collect();
    let final_name = if clean.is_empty() {
        "Untitled Collection".to_string()
    } else {
        clean
    };
    let slug = make_slug(&final_name);
    let r = sqlx::query(
        r#"
        INSERT INTO user_collections (user_id, name, slug, is_default, is_public)
        VALUES ($1, $2, $3, false, $4)
        RETURNING id, name, slug, is_default, is_public, created_at, updated_at
        "#,
    )
    .bind(user_id)
    .bind(&final_name)
    .bind(&slug)
    .bind(is_public)
    .fetch_one(pool)
    .await?;

    Ok(UserCollectionDto {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        is_default: r.get("is_default"),
        is_public: r.get("is_public"),
        item_count: 0,
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    })
}

pub async fn update_user_collection(
    pool: &PgPool,
    user_id: Uuid,
    collection_id: Uuid,
    name: Option<&str>,
    is_public: Option<bool>,
) -> Result<Option<UserCollectionDto>, sqlx::Error> {
    let clean_name: Option<String> = name
        .map(|n| n.trim().chars().take(80).collect::<String>())
        .filter(|n| !n.is_empty());

    let row = sqlx::query(
        r#"
        UPDATE user_collections
        SET name = COALESCE($3, name),
            is_public = COALESCE($4, is_public),
            updated_at = now()
        WHERE id = $1 AND user_id = $2
        RETURNING id, name, slug, is_default, is_public, created_at, updated_at
        "#,
    )
    .bind(collection_id)
    .bind(user_id)
    .bind(clean_name.as_deref())
    .bind(is_public)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };
    let item_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM user_collection_items WHERE collection_id = $1",
    )
    .bind(collection_id)
    .fetch_one(pool)
    .await?;

    Ok(Some(UserCollectionDto {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        is_default: r.get("is_default"),
        is_public: r.get("is_public"),
        item_count,
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }))
}

pub async fn delete_user_collection(
    pool: &PgPool,
    user_id: Uuid,
    collection_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let rows = sqlx::query(
        "DELETE FROM user_collections WHERE id = $1 AND user_id = $2 AND is_default = false",
    )
    .bind(collection_id)
    .bind(user_id)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(rows > 0)
}

pub async fn list_collection_items(
    pool: &PgPool,
    collection_id: Uuid,
    limit: i64,
) -> Result<Vec<ObjectSummary>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            o.id, o.source_id, s.display_name AS source_name, o.external_id,
            o.title, o.object_type, o.display_date, o.year_start, o.year_end,
            o.license::text AS license, o.is_public_domain, o.has_primary_image,
            o.has_3d_model, o.quality_score,
            (
                SELECT m.name FROM object_makers m
                WHERE m.object_id = o.id ORDER BY m.position ASC LIMIT 1
            ) AS primary_maker,
            pm.id AS primary_media_id,
            pm.alt_text AS primary_alt_text
        FROM user_collection_items ci
        JOIN objects o ON o.id = ci.object_id AND o.is_archived = false
        JOIN sources s ON s.id = o.source_id
        LEFT JOIN LATERAL (
            SELECT id, alt_text FROM object_media
            WHERE object_id = o.id AND kind IN ('iiif', 'direct_image') AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC LIMIT 1
        ) pm ON true
        WHERE ci.collection_id = $1
        ORDER BY ci.added_at DESC
        LIMIT $2
        "#,
    )
    .bind(collection_id)
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await?;

    Ok(rows.iter().map(row_to_object_summary).collect())
}

pub async fn get_user_collection(
    pool: &PgPool,
    user_id: Uuid,
    collection_id: Uuid,
) -> Result<Option<UserCollectionDto>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT
            c.id, c.name, c.slug, c.is_default, c.is_public, c.created_at, c.updated_at,
            COUNT(ci.object_id)::bigint AS item_count
        FROM user_collections c
        LEFT JOIN user_collection_items ci ON ci.collection_id = c.id
        WHERE c.id = $1 AND c.user_id = $2
        GROUP BY c.id
        "#,
    )
    .bind(collection_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| UserCollectionDto {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        is_default: r.get("is_default"),
        is_public: r.get("is_public"),
        item_count: r.get("item_count"),
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    }))
}

pub async fn get_public_collection_by_slug(
    pool: &PgPool,
    slug: &str,
) -> Result<Option<PublicCollectionDto>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT c.id, c.name, c.slug, u.display_name AS owner_name
        FROM user_collections c
        JOIN users u ON u.id = c.user_id
        WHERE c.slug = $1 AND c.is_public = true
        "#,
    )
    .bind(slug)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };
    let id: Uuid = r.get("id");
    let items = list_collection_items(pool, id, 100).await?;
    Ok(Some(PublicCollectionDto {
        id,
        name: r.get("name"),
        slug: r.get("slug"),
        owner_name: r.get("owner_name"),
        item_count: items.len() as i64,
        items,
    }))
}

pub async fn add_item_to_collection(
    pool: &PgPool,
    user_id: Uuid,
    collection_id: Uuid,
    object_id: Uuid,
    note: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let owned: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM user_collections WHERE id = $1 AND user_id = $2",
    )
    .bind(collection_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    if owned.is_none() {
        return Ok(false);
    }

    sqlx::query(
        r#"
        INSERT INTO user_collection_items (collection_id, object_id, note)
        VALUES ($1, $2, $3)
        ON CONFLICT (collection_id, object_id) DO UPDATE SET
            note = COALESCE(EXCLUDED.note, user_collection_items.note),
            added_at = now()
        "#,
    )
    .bind(collection_id)
    .bind(object_id)
    .bind(note)
    .execute(pool)
    .await?;

    let _ = sqlx::query("UPDATE user_collections SET updated_at = now() WHERE id = $1")
        .bind(collection_id)
        .execute(pool)
        .await;
    Ok(true)
}

pub async fn remove_item_from_collection(
    pool: &PgPool,
    user_id: Uuid,
    collection_id: Uuid,
    object_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        DELETE FROM user_collection_items ci
        USING user_collections c
        WHERE ci.collection_id = c.id
          AND c.id = $1
          AND c.user_id = $2
          AND ci.object_id = $3
        "#,
    )
    .bind(collection_id)
    .bind(user_id)
    .bind(object_id)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(rows > 0)
}

pub async fn list_user_saved_object_ids(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT DISTINCT ci.object_id
        FROM user_collection_items ci
        JOIN user_collections c ON c.id = ci.collection_id
        WHERE c.user_id = $1
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
}

pub async fn list_object_collection_ids(
    pool: &PgPool,
    user_id: Uuid,
    object_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT c.id
        FROM user_collection_items ci
        JOIN user_collections c ON c.id = ci.collection_id
        WHERE c.user_id = $1 AND ci.object_id = $2
        "#,
    )
    .bind(user_id)
    .bind(object_id)
    .fetch_all(pool)
    .await
}

pub async fn record_view_history(
    pool: &PgPool,
    user_id: Uuid,
    object_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO user_view_history (user_id, object_id, viewed_at, view_count)
        VALUES ($1, $2, now(), 1)
        ON CONFLICT (user_id, object_id) DO UPDATE SET
            viewed_at = now(),
            view_count = user_view_history.view_count + 1
        "#,
    )
    .bind(user_id)
    .bind(object_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_view_history(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<HistoryItemDto>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        SELECT
            h.viewed_at,
            h.view_count,
            o.id, o.source_id, s.display_name AS source_name, o.external_id,
            o.title, o.object_type, o.display_date, o.year_start, o.year_end,
            o.license::text AS license, o.is_public_domain, o.has_primary_image,
            o.has_3d_model, o.quality_score,
            (
                SELECT m.name FROM object_makers m
                WHERE m.object_id = o.id ORDER BY m.position ASC LIMIT 1
            ) AS primary_maker,
            pm.id AS primary_media_id,
            pm.alt_text AS primary_alt_text
        FROM user_view_history h
        JOIN objects o ON o.id = h.object_id AND o.is_archived = false
        JOIN sources s ON s.id = o.source_id
        LEFT JOIN LATERAL (
            SELECT id, alt_text FROM object_media
            WHERE object_id = o.id AND kind IN ('iiif', 'direct_image') AND status <> 'broken'
            ORDER BY is_primary DESC, position ASC LIMIT 1
        ) pm ON true
        WHERE h.user_id = $1
        ORDER BY h.viewed_at DESC
        LIMIT $2
        "#,
    )
    .bind(user_id)
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?;

    Ok(rows
        .iter()
        .map(|r| HistoryItemDto {
            viewed_at: r.get("viewed_at"),
            view_count: r.get("view_count"),
            object: row_to_object_summary(r),
        })
        .collect())
}

pub async fn clear_view_history(pool: &PgPool, user_id: Uuid) -> Result<u64, sqlx::Error> {
    let rows = sqlx::query("DELETE FROM user_view_history WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(rows)
}

/// Computes personalized recommendations using the pgvector centroid (`AVG(embedding)`)
/// of the user's recently saved and viewed objects, excluding items already saved/viewed
/// and capping at 2 results per museum for cross-collection diversity.
pub async fn recommend_for_user(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<ObjectSummary>, sqlx::Error> {
    let limit = limit.clamp(1, 24);
    let rows = sqlx::query(
        r#"
        WITH seed_ids AS (
            (
                SELECT ci.object_id
                FROM user_collection_items ci
                JOIN user_collections c ON c.id = ci.collection_id
                WHERE c.user_id = $1
                ORDER BY ci.added_at DESC
                LIMIT 15
            )
            UNION
            (
                SELECT h.object_id
                FROM user_view_history h
                WHERE h.user_id = $1
                ORDER BY h.viewed_at DESC
                LIMIT 15
            )
        ),
        profile AS (
            SELECT AVG(o.embedding) AS centroid
            FROM seed_ids s
            JOIN objects o ON o.id = s.object_id
            WHERE o.embedding IS NOT NULL AND o.is_archived = false
        ),
        seen_all AS (
            SELECT ci.object_id
            FROM user_collection_items ci
            JOIN user_collections c ON c.id = ci.collection_id
            WHERE c.user_id = $1
            UNION
            SELECT object_id FROM user_view_history WHERE user_id = $1
        ),
        ranked AS (
            SELECT
                o.id, o.source_id, s.display_name AS source_name, o.external_id,
                o.title, o.object_type, o.display_date, o.year_start, o.year_end,
                o.license::text AS license, o.is_public_domain, o.has_primary_image,
                o.has_3d_model, o.quality_score,
                (
                    SELECT m.name FROM object_makers m
                    WHERE m.object_id = o.id ORDER BY m.position ASC LIMIT 1
                ) AS primary_maker,
                pm.id AS primary_media_id,
                pm.alt_text AS primary_alt_text,
                (o.embedding <=> profile.centroid) AS dist,
                ROW_NUMBER() OVER (
                    PARTITION BY o.source_id
                    ORDER BY (o.embedding <=> profile.centroid) ASC, o.quality_score DESC
                ) AS rn_in_source
            FROM objects o
            JOIN profile ON profile.centroid IS NOT NULL
            JOIN sources s ON s.id = o.source_id
            LEFT JOIN LATERAL (
                SELECT id, alt_text FROM object_media
                WHERE object_id = o.id AND kind IN ('iiif', 'direct_image') AND status <> 'broken'
                ORDER BY is_primary DESC, position ASC LIMIT 1
            ) pm ON true
            WHERE o.is_archived = false
              AND o.embedding IS NOT NULL
              AND o.has_primary_image = true
              AND NOT EXISTS (SELECT 1 FROM seen_all sa WHERE sa.object_id = o.id)
        )
        SELECT
            id, source_id, source_name, external_id, title, object_type,
            display_date, year_start, year_end, license, is_public_domain,
            has_primary_image, has_3d_model, quality_score, primary_maker,
            primary_media_id, primary_alt_text
        FROM ranked
        WHERE rn_in_source <= 2
        ORDER BY dist ASC, quality_score DESC
        LIMIT $2
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    Ok(rows.iter().map(row_to_object_summary).collect())
}
