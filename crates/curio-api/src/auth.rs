use crate::state::AppState;
use axum::{
    extract::{Form, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::Engine;
use curio_db::users::{
    consume_oauth_state, consume_webauthn_challenge, create_session, create_user,
    delete_session_by_hash, delete_user_passkey, find_passkey_by_credential_id, get_user_by_id,
    get_user_by_session_hash, insert_passkey, list_user_passkeys, list_user_saved_object_ids,
    save_oauth_state, save_webauthn_challenge, update_passkey_json, upsert_oauth_user,
    PasskeySummaryDto, UserRow,
};
use jsonwebtoken::{
    decode, decode_header, encode, jwk::JwkSet, Algorithm, DecodingKey, EncodingKey, Header,
    Validation,
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;
use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyRegistration, PublicKeyCredential,
    RegisterPublicKeyCredential,
};

pub const SESSION_COOKIE_NAME: &str = "curio_session";
const SESSION_TTL_DAYS: i64 = 30;

fn random_b64url(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn sha256_bytes(input: &str) -> Vec<u8> {
    Sha256::digest(input.as_bytes()).to_vec()
}

fn extract_cookie_token(headers: &HeaderMap) -> Option<String> {
    for val in headers.get_all(header::COOKIE) {
        let Ok(s) = val.to_str() else { continue };
        for part in s.split(';') {
            let trimmed = part.trim();
            if let Some(rest) = trimmed.strip_prefix(SESSION_COOKIE_NAME)
                && let Some(token) = rest.strip_prefix('=')
                && !token.trim().is_empty()
            {
                return Some(token.trim().to_string());
            }
        }
    }
    None
}

pub async fn current_user(state: &AppState, headers: &HeaderMap) -> Option<UserRow> {
    let token = extract_cookie_token(headers)?;
    let hash = sha256_bytes(&token);
    get_user_by_session_hash(&state.pool, &hash)
        .await
        .ok()
        .flatten()
}

async fn create_session_cookie_header(
    state: &AppState,
    user_id: Uuid,
) -> Result<HeaderValue, sqlx::Error> {
    let raw_token = random_b64url(32);
    let hash = sha256_bytes(&raw_token);
    create_session(&state.pool, user_id, &hash, SESSION_TTL_DAYS).await?;
    let secure = if state.auth_config.cookie_secure {
        "; Secure"
    } else {
        ""
    };
    let max_age = SESSION_TTL_DAYS * 86400;
    let cookie = format!(
        "{SESSION_COOKIE_NAME}={raw_token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    );
    Ok(HeaderValue::from_str(&cookie).unwrap())
}

fn clear_session_cookie_header(secure: bool) -> HeaderValue {
    let sec = if secure { "; Secure" } else { "" };
    let cookie =
        format!("{SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{sec}");
    HeaderValue::from_str(&cookie).unwrap()
}

fn sanitize_return_to(raw: Option<&str>) -> String {
    match raw.map(str::trim) {
        Some(p) if p.starts_with('/') && !p.starts_with("//") => p.to_string(),
        _ => "/".to_string(),
    }
}

pub async fn auth_providers(State(state): State<AppState>) -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(json!({
            "google": state.auth_config.google_enabled(),
            "apple": state.auth_config.apple_enabled(),
            "passkeys": true,
        })),
    )
}

pub async fn auth_me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (
            StatusCode::OK,
            Json(json!({
                "user": null,
                "passkey_count": 0,
                "saved_object_ids": [],
            })),
        )
            .into_response();
    };

    let passkeys = list_user_passkeys(&state.pool, user.id)
        .await
        .unwrap_or_default();
    let saved_ids = list_user_saved_object_ids(&state.pool, user.id)
        .await
        .unwrap_or_default();

    (
        StatusCode::OK,
        Json(json!({
            "user": user,
            "passkey_count": passkeys.len(),
            "saved_object_ids": saved_ids,
        })),
    )
        .into_response()
}

pub async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = extract_cookie_token(&headers) {
        let hash = sha256_bytes(&token);
        let _ = delete_session_by_hash(&state.pool, &hash).await;
    }
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(
        header::SET_COOKIE,
        clear_session_cookie_header(state.auth_config.cookie_secure),
    );
    (StatusCode::OK, resp_headers, Json(json!({ "ok": true }))).into_response()
}

// ---------------------------------------------------------------------------
// Google OAuth 2.0 (Authorization Code + PKCE S256)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct OAuthStartParams {
    pub return_to: Option<String>,
}

pub async fn google_start(
    State(state): State<AppState>,
    Query(params): Query<OAuthStartParams>,
) -> Response {
    let Some(ref client_id) = state.auth_config.google_client_id else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({ "error": "Google sign-in is not configured" })),
        )
            .into_response();
    };

    let oauth_state = random_b64url(24);
    let pkce_verifier = random_b64url(32);
    let pkce_challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(Sha256::digest(pkce_verifier.as_bytes()));
    let return_to = sanitize_return_to(params.return_to.as_deref());

    if let Err(e) = save_oauth_state(
        &state.pool,
        &oauth_state,
        "google",
        Some(&pkce_verifier),
        None,
        Some(&return_to),
    )
    .await
    {
        tracing::error!(error = %e, "Failed saving Google OAuth state");
        return (StatusCode::INTERNAL_SERVER_ERROR, "OAuth init failed").into_response();
    }

    let redirect_uri = format!(
        "{}/api/v1/auth/google/callback",
        state.auth_config.public_base_url
    );
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", "openid email profile")
        .append_pair("state", &oauth_state)
        .append_pair("code_challenge", &pkce_challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "select_account");

    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::LOCATION, HeaderValue::from_str(url.as_str()).unwrap());
    (StatusCode::FOUND, hdrs).into_response()
}

#[derive(Debug, Deserialize)]
pub struct GoogleCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct GoogleUserInfo {
    sub: String,
    email: Option<String>,
    name: Option<String>,
    picture: Option<String>,
}

pub async fn google_callback(
    State(state): State<AppState>,
    Query(q): Query<GoogleCallbackQuery>,
) -> Response {
    if q.error.is_some() {
        return redirect_with_error("/signin?error=google_cancelled");
    }
    let (Some(code), Some(oauth_state)) = (q.code, q.state) else {
        return redirect_with_error("/signin?error=google_invalid");
    };
    let (Some(client_id), Some(client_secret)) = (
        &state.auth_config.google_client_id,
        &state.auth_config.google_client_secret,
    ) else {
        return redirect_with_error("/signin?error=google_unconfigured");
    };

    let Ok(Some((pkce_verifier, _, return_to))) =
        consume_oauth_state(&state.pool, &oauth_state, "google").await
    else {
        return redirect_with_error("/signin?error=state_expired");
    };

    let redirect_uri = format!(
        "{}/api/v1/auth/google/callback",
        state.auth_config.public_base_url
    );
    let mut form = vec![
        ("code", code.as_str()),
        ("client_id", client_id.as_str()),
        ("client_secret", client_secret.as_str()),
        ("redirect_uri", redirect_uri.as_str()),
        ("grant_type", "authorization_code"),
    ];
    let verifier_owned = pkce_verifier.unwrap_or_default();
    if !verifier_owned.is_empty() {
        form.push(("code_verifier", verifier_owned.as_str()));
    }

    let token_resp = match state
        .http
        .post("https://oauth2.googleapis.com/token")
        .form(&form)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<GoogleTokenResponse>().await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!(error = %e, "Failed parsing Google token response");
                return redirect_with_error("/signin?error=google_token");
            }
        },
        Ok(r) => {
            tracing::error!(status = %r.status(), "Google token exchange failed");
            return redirect_with_error("/signin?error=google_token");
        }
        Err(e) => {
            tracing::error!(error = %e, "Google token request failed");
            return redirect_with_error("/signin?error=google_token");
        }
    };

    let userinfo = match state
        .http
        .get("https://openidconnect.googleapis.com/v1/userinfo")
        .bearer_auth(&token_resp.access_token)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<GoogleUserInfo>().await {
            Ok(u) => u,
            Err(e) => {
                tracing::error!(error = %e, "Failed parsing Google userinfo");
                return redirect_with_error("/signin?error=google_profile");
            }
        },
        _ => return redirect_with_error("/signin?error=google_profile"),
    };

    let display = userinfo
        .name
        .as_deref()
        .or(userinfo.email.as_deref())
        .unwrap_or("Collector");
    let Ok(user) = upsert_oauth_user(
        &state.pool,
        "google",
        &userinfo.sub,
        userinfo.email.as_deref(),
        display,
        userinfo.picture.as_deref(),
    )
    .await
    else {
        return redirect_with_error("/signin?error=account_error");
    };

    let Ok(cookie) = create_session_cookie_header(&state, user.id).await else {
        return redirect_with_error("/signin?error=session_error");
    };

    let dest = sanitize_return_to(return_to.as_deref());
    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::SET_COOKIE, cookie);
    hdrs.insert(header::LOCATION, HeaderValue::from_str(&dest).unwrap());
    (StatusCode::FOUND, hdrs).into_response()
}

// ---------------------------------------------------------------------------
// Sign in with Apple (OAuth 2.0 + ES256 client_secret + JWKS id_token verify)
// ---------------------------------------------------------------------------

pub async fn apple_start(
    State(state): State<AppState>,
    Query(params): Query<OAuthStartParams>,
) -> Response {
    let Some(ref client_id) = state.auth_config.apple_client_id else {
        return (
            StatusCode::NOT_IMPLEMENTED,
            Json(json!({ "error": "Sign in with Apple is not configured" })),
        )
            .into_response();
    };

    let oauth_state = random_b64url(24);
    let nonce = random_b64url(24);
    let return_to = sanitize_return_to(params.return_to.as_deref());

    if let Err(e) = save_oauth_state(
        &state.pool,
        &oauth_state,
        "apple",
        None,
        Some(&nonce),
        Some(&return_to),
    )
    .await
    {
        tracing::error!(error = %e, "Failed saving Apple OAuth state");
        return (StatusCode::INTERNAL_SERVER_ERROR, "OAuth init failed").into_response();
    }

    let redirect_uri = format!(
        "{}/api/v1/auth/apple/callback",
        state.auth_config.public_base_url
    );
    let mut url = Url::parse("https://appleid.apple.com/auth/authorize").unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("response_mode", "form_post")
        .append_pair("scope", "name email")
        .append_pair("state", &oauth_state)
        .append_pair("nonce", &nonce);

    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::LOCATION, HeaderValue::from_str(url.as_str()).unwrap());
    (StatusCode::FOUND, hdrs).into_response()
}

#[derive(Debug, Deserialize)]
pub struct AppleCallbackForm {
    pub code: Option<String>,
    pub state: Option<String>,
    pub user: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
struct AppleClientSecretClaims<'a> {
    iss: &'a str,
    iat: usize,
    exp: usize,
    aud: &'a str,
    sub: &'a str,
}

#[derive(Debug, Deserialize)]
struct AppleTokenResponse {
    id_token: String,
}

#[derive(Debug, Deserialize)]
struct AppleIdTokenClaims {
    sub: String,
    email: Option<String>,
    nonce: Option<String>,
}

pub async fn apple_callback(
    State(state): State<AppState>,
    Form(form): Form<AppleCallbackForm>,
) -> Response {
    if form.error.is_some() {
        return redirect_303("/signin?error=apple_cancelled");
    }
    let (Some(code), Some(oauth_state)) = (form.code, form.state) else {
        return redirect_303("/signin?error=apple_invalid");
    };
    let (Some(client_id), Some(team_id), Some(key_id), Some(pem)) = (
        &state.auth_config.apple_client_id,
        &state.auth_config.apple_team_id,
        &state.auth_config.apple_key_id,
        &state.auth_config.apple_private_key_pem,
    ) else {
        return redirect_303("/signin?error=apple_unconfigured");
    };

    let Ok(Some((_, expected_nonce, return_to))) =
        consume_oauth_state(&state.pool, &oauth_state, "apple").await
    else {
        return redirect_303("/signin?error=state_expired");
    };

    // Build ES256 client_secret JWT for Apple token endpoint
    let now = chrono::Utc::now().timestamp() as usize;
    let mut jwt_header = Header::new(Algorithm::ES256);
    jwt_header.kid = Some(key_id.clone());
    let claims = AppleClientSecretClaims {
        iss: team_id,
        iat: now,
        exp: now + 300,
        aud: "https://appleid.apple.com",
        sub: client_id,
    };
    let Ok(encoding_key) = EncodingKey::from_ec_pem(pem.as_bytes()) else {
        tracing::error!("Invalid APPLE_PRIVATE_KEY EC PEM");
        return redirect_303("/signin?error=apple_key");
    };
    let Ok(client_secret) = encode(&jwt_header, &claims, &encoding_key) else {
        return redirect_303("/signin?error=apple_jwt");
    };

    let redirect_uri = format!(
        "{}/api/v1/auth/apple/callback",
        state.auth_config.public_base_url
    );
    let token_resp = match state
        .http
        .post("https://appleid.apple.com/auth/token")
        .form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("code", code.as_str()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", redirect_uri.as_str()),
        ])
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<AppleTokenResponse>().await {
            Ok(t) => t,
            Err(_) => return redirect_303("/signin?error=apple_token"),
        },
        _ => return redirect_303("/signin?error=apple_token"),
    };

    // Verify Apple id_token against Apple's public JWKS
    let Ok(id_header) = decode_header(&token_resp.id_token) else {
        return redirect_303("/signin?error=apple_id_token");
    };
    let Some(kid) = id_header.kid else {
        return redirect_303("/signin?error=apple_id_token");
    };
    let jwks: JwkSet = match state
        .http
        .get("https://appleid.apple.com/auth/keys")
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => match r.json::<JwkSet>().await {
            Ok(j) => j,
            Err(_) => return redirect_303("/signin?error=apple_jwks"),
        },
        _ => return redirect_303("/signin?error=apple_jwks"),
    };
    let Some(jwk) = jwks.find(&kid) else {
        return redirect_303("/signin?error=apple_jwks_kid");
    };
    let Ok(decoding_key) = DecodingKey::from_jwk(jwk) else {
        return redirect_303("/signin?error=apple_jwks_key");
    };
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&[client_id.as_str()]);
    validation.set_issuer(&["https://appleid.apple.com"]);
    let Ok(token_data) = decode::<AppleIdTokenClaims>(&token_resp.id_token, &decoding_key, &validation) else {
        return redirect_303("/signin?error=apple_verify");
    };

    if let Some(ref exp_nonce) = expected_nonce
        && token_data.claims.nonce.as_deref() != Some(exp_nonce.as_str())
    {
        return redirect_303("/signin?error=apple_nonce");
    }

    // Apple sends `user` JSON (firstName/lastName) only on first authorization
    let apple_name = form
        .user
        .as_deref()
        .and_then(|u| serde_json::from_str::<Value>(u).ok())
        .and_then(|v| {
            let first = v.pointer("/name/firstName").and_then(Value::as_str).unwrap_or("");
            let last = v.pointer("/name/lastName").and_then(Value::as_str).unwrap_or("");
            let joined = format!("{first} {last}").trim().to_string();
            (!joined.is_empty()).then_some(joined)
        });

    let display = apple_name
        .as_deref()
        .or(token_data.claims.email.as_deref())
        .unwrap_or("Collector");
    let Ok(user) = upsert_oauth_user(
        &state.pool,
        "apple",
        &token_data.claims.sub,
        token_data.claims.email.as_deref(),
        display,
        None,
    )
    .await
    else {
        return redirect_303("/signin?error=account_error");
    };

    let Ok(cookie) = create_session_cookie_header(&state, user.id).await else {
        return redirect_303("/signin?error=session_error");
    };

    let dest = sanitize_return_to(return_to.as_deref());
    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::SET_COOKIE, cookie);
    hdrs.insert(header::LOCATION, HeaderValue::from_str(&dest).unwrap());
    (StatusCode::SEE_OTHER, hdrs).into_response()
}

fn redirect_with_error(loc: &str) -> Response {
    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::LOCATION, HeaderValue::from_str(loc).unwrap());
    (StatusCode::FOUND, hdrs).into_response()
}

fn redirect_303(loc: &str) -> Response {
    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::LOCATION, HeaderValue::from_str(loc).unwrap());
    (StatusCode::SEE_OTHER, hdrs).into_response()
}

// ---------------------------------------------------------------------------
// WebAuthn Passkeys (Discoverable / Resident Credentials)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct PasskeyRegisterStartBody {
    pub display_name: Option<String>,
    pub label: Option<String>,
}

pub async fn passkey_register_start(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PasskeyRegisterStartBody>,
) -> Response {
    let existing_user = current_user(&state, &headers).await;

    let (user_id, user_name, display_name, exclude_ids) = if let Some(ref u) = existing_user {
        let pks = list_user_passkeys(&state.pool, u.id).await.unwrap_or_default();
        let excluded: Vec<_> = pks
            .into_iter()
            .filter_map(|row| serde_json::from_value::<Passkey>(row.passkey_json).ok())
            .map(|pk| pk.cred_id().clone())
            .collect();
        let uname = u.email.clone().unwrap_or_else(|| u.display_name.clone());
        (u.id, uname, u.display_name.clone(), Some(excluded))
    } else {
        let name = body
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Collector")
            .chars()
            .take(60)
            .collect::<String>();
        let new_uid = Uuid::new_v4();
        (new_uid, name.clone(), name, None)
    };

    let (ccr, reg_state) = match state.webauthn.start_passkey_registration(
        user_id,
        &user_name,
        &display_name,
        exclude_ids,
    ) {
        Ok(pair) => pair,
        Err(e) => {
            tracing::error!(error = %e, "start_passkey_registration failed");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to start passkey registration" })),
            )
                .into_response();
        }
    };

    let state_json = match serde_json::to_value(&reg_state) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "Failed serializing passkey reg state");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to serialize registration challenge" })),
            )
                .into_response();
        }
    };

    let meta_name = serde_json::json!({
        "display_name": display_name,
        "label": body.label.unwrap_or_else(|| "Passkey".to_string()),
        "existing_user_id": existing_user.as_ref().map(|u| u.id),
    })
    .to_string();

    let challenge_id = match save_webauthn_challenge(
        &state.pool,
        "register",
        existing_user.as_ref().map(|u| u.id),
        Some(&meta_name),
        &state_json,
    )
    .await
    {
        Ok(id) => id,
        Err(e) => {
            tracing::error!(error = %e, "Failed saving webauthn registration challenge");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed saving challenge" })),
            )
                .into_response();
        }
    };

    (
        StatusCode::OK,
        Json(json!({
            "challenge_id": challenge_id,
            "options": ccr,
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct PasskeyRegisterFinishBody {
    pub challenge_id: Uuid,
    pub credential: RegisterPublicKeyCredential,
    pub label: Option<String>,
}

pub async fn passkey_register_finish(
    State(state): State<AppState>,
    Json(body): Json<PasskeyRegisterFinishBody>,
) -> Response {
    let Ok(Some((existing_uid, meta_str, state_json))) =
        consume_webauthn_challenge(&state.pool, body.challenge_id, "register").await
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Registration challenge expired or invalid" })),
        )
            .into_response();
    };

    let reg_state: PasskeyRegistration = match serde_json::from_value(state_json) {
        Ok(s) => s,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Corrupt registration challenge" })),
            )
                .into_response();
        }
    };

    let passkey = match state
        .webauthn
        .finish_passkey_registration(&body.credential, &reg_state)
    {
        Ok(pk) => pk,
        Err(e) => {
            tracing::warn!(error = %e, "Passkey registration verification failed");
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Passkey verification failed" })),
            )
                .into_response();
        }
    };

    let meta: Value = meta_str
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| json!({}));

    let user = if let Some(uid) = existing_uid {
        match get_user_by_id(&state.pool, uid).await {
            Ok(Some(u)) => u,
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "User not found" })),
                )
                    .into_response();
            }
        }
    } else {
        let name = meta
            .get("display_name")
            .and_then(Value::as_str)
            .unwrap_or("Collector");
        match create_user(&state.pool, None, name).await {
            Ok(u) => u,
            Err(e) => {
                tracing::error!(error = %e, "Failed creating passkey user");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "Failed creating account" })),
                )
                    .into_response();
            }
        }
    };

    let label = body
        .label
        .as_deref()
        .or_else(|| meta.get("label").and_then(Value::as_str))
        .unwrap_or("Passkey")
        .trim()
        .chars()
        .take(60)
        .collect::<String>();

    let passkey_val = serde_json::to_value(&passkey).unwrap();
    if let Err(e) = insert_passkey(
        &state.pool,
        user.id,
        passkey.cred_id().as_ref(),
        &passkey_val,
        &label,
    )
    .await
    {
        tracing::error!(error = %e, "Failed storing passkey");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed storing passkey" })),
        )
            .into_response();
    }

    let Ok(cookie) = create_session_cookie_header(&state, user.id).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed creating session" })),
        )
            .into_response();
    };

    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::SET_COOKIE, cookie);
    (StatusCode::OK, hdrs, Json(json!({ "user": user }))).into_response()
}

pub async fn passkey_login_start(State(state): State<AppState>) -> Response {
    let (rcr, auth_state) = match state.webauthn.start_discoverable_authentication() {
        Ok(pair) => pair,
        Err(e) => {
            tracing::error!(error = %e, "start_discoverable_authentication failed");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to start passkey sign-in" })),
            )
                .into_response();
        }
    };

    let state_json = match serde_json::to_value(&auth_state) {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to serialize login challenge" })),
            )
                .into_response();
        }
    };

    let challenge_id =
        match save_webauthn_challenge(&state.pool, "authenticate", None, None, &state_json).await {
            Ok(id) => id,
            Err(e) => {
                tracing::error!(error = %e, "Failed saving passkey login challenge");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "Failed saving challenge" })),
                )
                    .into_response();
            }
        };

    (
        StatusCode::OK,
        Json(json!({
            "challenge_id": challenge_id,
            "options": rcr,
        })),
    )
        .into_response()
}

#[derive(Debug, Deserialize)]
pub struct PasskeyLoginFinishBody {
    pub challenge_id: Uuid,
    pub credential: PublicKeyCredential,
}

pub async fn passkey_login_finish(
    State(state): State<AppState>,
    Json(body): Json<PasskeyLoginFinishBody>,
) -> Response {
    let Ok(Some((_, _, state_json))) =
        consume_webauthn_challenge(&state.pool, body.challenge_id, "authenticate").await
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Sign-in challenge expired or invalid" })),
        )
            .into_response();
    };

    let auth_state: DiscoverableAuthentication = match serde_json::from_value(state_json) {
        Ok(s) => s,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Corrupt sign-in challenge" })),
            )
                .into_response();
        }
    };

    let (_user_uid, cred_id) = match state
        .webauthn
        .identify_discoverable_authentication(&body.credential)
    {
        Ok(pair) => pair,
        Err(e) => {
            tracing::warn!(error = %e, "identify_discoverable_authentication failed");
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Unknown passkey credential" })),
            )
                .into_response();
        }
    };

    let Ok(Some(pk_row)) = find_passkey_by_credential_id(&state.pool, cred_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Passkey not recognized" })),
        )
            .into_response();
    };

    let mut passkey: Passkey = match serde_json::from_value(pk_row.passkey_json) {
        Ok(p) => p,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Stored passkey data corrupt" })),
            )
                .into_response();
        }
    };

    let auth_result = match state.webauthn.finish_discoverable_authentication_v2(
        &body.credential,
        auth_state,
        &passkey,
    ) {
        Ok(res) => res,
        Err(e) => {
            tracing::warn!(error = %e, "Passkey authentication failed");
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Passkey sign-in failed" })),
            )
                .into_response();
        }
    };

    if auth_result.needs_update() {
        passkey.update_credential(&auth_result);
    }
    if let Ok(updated_val) = serde_json::to_value(&passkey) {
        let _ = update_passkey_json(&state.pool, pk_row.id, &updated_val).await;
    }

    let Ok(Some(user)) = get_user_by_id(&state.pool, pk_row.user_id).await else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Account not found" })),
        )
            .into_response();
    };

    let Ok(cookie) = create_session_cookie_header(&state, user.id).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed creating session" })),
        )
            .into_response();
    };

    let mut hdrs = HeaderMap::new();
    hdrs.insert(header::SET_COOKIE, cookie);
    (StatusCode::OK, hdrs, Json(json!({ "user": user }))).into_response()
}

pub async fn list_my_passkeys(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Sign in required" })))
            .into_response();
    };
    match list_user_passkeys(&state.pool, user.id).await {
        Ok(rows) => {
            let items: Vec<PasskeySummaryDto> = rows
                .into_iter()
                .map(|r| PasskeySummaryDto {
                    id: r.id,
                    label: r.label,
                    created_at: r.created_at,
                    last_used_at: r.last_used_at,
                })
                .collect();
            (StatusCode::OK, Json(json!({ "items": items }))).into_response()
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed listing passkeys" })),
        )
            .into_response(),
    }
}

pub async fn delete_my_passkey(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(passkey_id): Path<Uuid>,
) -> Response {
    let Some(user) = current_user(&state, &headers).await else {
        return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Sign in required" })))
            .into_response();
    };
    match delete_user_passkey(&state.pool, user.id, passkey_id).await {
        Ok(true) => (StatusCode::OK, Json(json!({ "deleted": true }))).into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, Json(json!({ "error": "Passkey not found" })))
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed deleting passkey" })),
        )
            .into_response(),
    }
}
