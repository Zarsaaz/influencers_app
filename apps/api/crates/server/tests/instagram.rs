//! Creator sign-in with Instagram (mock provider), the mock consent page, token
//! storage and `POST /me/instagram/refresh` (SPEC §1, §8, §9).

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use base64::Engine as _;
use common::{
    APP_ORIGIN, ApiRequest, deployed_config, mock_instagram, spawn_app, spawn_app_with_config,
    spawn_app_with_instagram, test_config, test_config_with,
};
use integrations::instagram::{MOCK_PERSONAS, MockLogin, MockStyle};
use integrations::{
    AccountType, InstagramMedia, InstagramProfile, InstagramProvider, InstagramToken, ProviderError,
};
use secrecy::{ExposeSecret as _, SecretString};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

fn location(res: &common::TestResponse) -> &str {
    res.header("location").expect("location header")
}

fn clears_state_cookie(res: &common::TestResponse) -> bool {
    res.headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.starts_with("dp_ig_state=;") && v.contains("Max-Age=0"))
}

// ---------------------------------------------------------------- start

#[sqlx::test(migrations = "../../migrations")]
async fn start_redirects_to_the_mock_consent_page_with_a_bound_state(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .get("/api/v1/auth/instagram/start?next=/creator/deals")
        .await;
    assert_eq!(res.status, StatusCode::FOUND);
    let url = Url::parse(location(&res)).unwrap();
    assert_eq!(
        format!("{}{}", url.origin().ascii_serialization(), url.path()),
        format!("{APP_ORIGIN}/api/v1/dev/instagram/authorize")
    );
    let query: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(query["scope"], "instagram_business_basic");
    assert_eq!(query["response_type"], "code");
    assert_eq!(
        query["redirect_uri"],
        format!("{APP_ORIGIN}/api/v1/auth/instagram/callback")
    );
    let state = &query["state"];
    assert_eq!(state.len(), 43);

    let cookie = res
        .headers
        .get_all("set-cookie")
        .iter()
        .find_map(|v| v.to_str().ok().filter(|v| v.starts_with("dp_ig_state=")))
        .unwrap()
        .to_owned();
    assert_eq!(
        cookie,
        format!(
            "dp_ig_state={state}; HttpOnly; SameSite=Lax; Path=/api/v1/auth/instagram; Max-Age=600"
        )
    );

    // Redis keeps only the hash, for 10 minutes, with the sanitized `next`.
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(state)
        .unwrap();
    let key = format!("oauth:ig:{}", hex::encode(Sha256::digest(raw)));
    let mut conn = app.state.redis.clone();
    let (value, ttl): (String, i64) = redis::pipe()
        .cmd("GET")
        .arg(&key)
        .cmd("TTL")
        .arg(&key)
        .query_async(&mut conn)
        .await
        .unwrap();
    assert_eq!(value, r#"{"next":"/creator/deals"}"#);
    assert!((590..=600).contains(&ttl), "{ttl}");
}

// ---------------------------------------------------------------- callback: success

#[sqlx::test(migrations = "../../migrations")]
async fn new_creator_gets_an_account_a_session_and_onboarding(db: PgPool) {
    let app = spawn_app(db).await;
    let login = MOCK_PERSONAS[0].login();
    let res = app.ig_login(&login, Some("/creator/deals")).await;
    assert_eq!(res.status, StatusCode::FOUND);
    // Not onboarded yet: `next` waits.
    assert_eq!(location(&res), format!("{APP_ORIGIN}/creator/onboarding"));
    assert!(clears_state_cookie(&res));
    let cookie = res.session_set_cookie().expect("session cookie");
    assert!(
        cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"),
        "{cookie}"
    );
    let token = res.session_token().unwrap();

    let me = app.me(&token).await.json();
    assert_eq!(me["user"]["role"], "creator");
    assert_eq!(me["user"]["email"], json!(null));
    assert_eq!(me["onboarding_complete"], false);
    assert_eq!(me["wallet"], json!({"sparks": 0}));
    assert_eq!(me["brand_profile"], json!(null));
    let ig = &me["instagram"];
    assert_eq!(ig["username"], "sana.styles");
    assert_eq!(ig["name"], "Sana Khan");
    assert_eq!(ig["account_type"], "MEDIA_CREATOR");
    assert_eq!(ig["followers_count"], 12_400);
    assert!(ig["last_synced_at"].is_string());
    assert_eq!(ig["sync_error"], json!(null));
    let profile = &me["creator_profile"];
    assert_eq!(profile["display_name"], "Sana Khan");
    assert_eq!(profile["niche"], json!(null));
    assert_eq!(profile["onboarded_at"], json!(null));
    let realness = profile["realness"].as_i64().unwrap();
    assert!((75..=100).contains(&realness), "{realness}");
    assert!(profile["engagement_rate"].as_f64().unwrap() > 0.0);

    // Media, today's snapshot and the breakdown are stored.
    let user_id: Uuid = me["user"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(app.count("SELECT count(*) FROM ig_media").await, 25);
    let (snap_realness, taken_on): (i16, time::Date) =
        sqlx::query_as("SELECT realness, taken_on FROM ig_snapshots WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(i64::from(snap_realness), realness);
    assert_eq!(
        taken_on,
        domain::calendar::karachi_date(OffsetDateTime::now_utc())
    );
    let breakdown: serde_json::Value =
        sqlx::query_scalar("SELECT realness_breakdown FROM creator_profiles WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(breakdown["score"], realness);
    assert_eq!(breakdown["factors"].as_array().unwrap().len(), 5);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_access_token_is_encrypted_at_rest(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    let (enc, expires_at): (Vec<u8>, OffsetDateTime) = sqlx::query_as(
        "SELECT access_token_enc, token_expires_at FROM instagram_accounts WHERE user_id = $1",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(!String::from_utf8_lossy(&enc).contains("mock-ig-token"));
    let token = app
        .state
        .token_cipher
        .decrypt(&enc, &server::crypto::instagram_token_aad(creator.user_id))
        .unwrap();
    assert!(token.expose_secret().starts_with("mock-ig-token:v1:"));
    // Bound to its user: the same bytes don't decrypt for anyone else.
    assert!(
        app.state
            .token_cipher
            .decrypt(&enc, &server::crypto::instagram_token_aad(Uuid::now_v7()))
            .is_err()
    );
    // Long-lived: about 60 days.
    let days = (expires_at - OffsetDateTime::now_utc()).whole_days();
    assert!((59..=60).contains(&days), "{days}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn returning_creators_keep_their_account_and_go_to_next(db: PgPool) {
    let app = spawn_app(db).await;
    let first = app.onboarded_creator(0).await;
    // Rename on our side; Instagram data must not overwrite it.
    app.call(
        ApiRequest::new(axum::http::Method::PATCH, "/api/v1/me/creator-profile")
            .cookie(&first.token)
            .json(&json!({"display_name": "Sana K."})),
    )
    .await;

    let res = app
        .ig_login(&MOCK_PERSONAS[0].login(), Some("/creator/deals?tab=active"))
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/creator/deals?tab=active")
    );
    let token = res.session_token().unwrap();
    assert_ne!(token, first.token);
    let me = app.me(&token).await.json();
    assert_eq!(me["user"]["id"], first.user_id.to_string());
    assert_eq!(me["creator_profile"]["display_name"], "Sana K.");
    assert_eq!(me["onboarding_complete"], true);
    assert_eq!(app.count("SELECT count(*) FROM users").await, 1);
    assert_eq!(app.count("SELECT count(*) FROM wallets").await, 1);

    // Without `next`, onboarded creators land on the dashboard.
    let res = app.ig_login(&MOCK_PERSONAS[0].login(), None).await;
    assert_eq!(location(&res), format!("{APP_ORIGIN}/creator"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn next_is_sanitized(db: PgPool) {
    let app = spawn_app(db).await;
    app.onboarded_creator(0).await;
    for bad in [
        "//evil.example/x",
        "https://evil.example/",
        "/\\evil.example",
        "javascript:alert(1)",
        "creator",
    ] {
        let res = app.ig_login(&MOCK_PERSONAS[0].login(), Some(bad)).await;
        assert_eq!(location(&res), format!("{APP_ORIGIN}/creator"), "{bad}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn signing_in_replaces_any_previous_session(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let start = app.ig_start(None).await;
    let code = MOCK_PERSONAS[1].login().code();
    let res = app
        .ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&start.state),
            Some(&brand.token),
        )
        .await;
    let token = res.session_token().expect("creator session");
    assert_eq!(app.me(&brand.token).await.status, StatusCode::UNAUTHORIZED);
    let me = app.me(&token).await.json();
    assert_eq!(me["user"]["role"], "creator");
    // The brand account was not linked to Instagram.
    assert_eq!(
        app.count("SELECT count(*) FROM instagram_accounts i JOIN users u ON u.id = i.user_id WHERE u.role = 'brand'")
            .await,
        0
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn custom_mock_accounts_and_suspicious_personas(db: PgPool) {
    let app = spawn_app(db).await;
    let login =
        MockLogin::new("new.face", 3_200, AccountType::Business, MockStyle::Natural).unwrap();
    let token = app.ig_login(&login, None).await.session_token().unwrap();
    let me = app.me(&token).await.json();
    assert_eq!(me["instagram"]["username"], "new.face");
    assert_eq!(me["instagram"]["name"], "New Face");
    assert_eq!(me["instagram"]["account_type"], "BUSINESS");
    assert_eq!(me["creator_profile"]["display_name"], "New Face");

    let suspicious = app.creator(4).await;
    let me = app.me(&suspicious.token).await.json();
    assert!(me["creator_profile"]["realness"].as_i64().unwrap() < 50);
}

// ---------------------------------------------------------------- callback: refusals

#[sqlx::test(migrations = "../../migrations")]
async fn personal_accounts_are_turned_away(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .ig_login(&MOCK_PERSONAS[6].login(), Some("/creator"))
        .await;
    assert_eq!(res.status, StatusCode::FOUND);
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_personal_account")
    );
    assert!(res.session_token().is_none());
    assert!(clears_state_cookie(&res));
    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
    assert_eq!(
        app.count("SELECT count(*) FROM instagram_accounts").await,
        0
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn bad_reused_unbound_and_expired_states_are_refused(db: PgPool) {
    let app = spawn_app(db).await;
    let code = MOCK_PERSONAS[0].login().code();
    let ig_state = format!("{APP_ORIGIN}/signin?error=ig_state");

    // Unknown state (well-formed, with a matching cookie).
    let fake = "A".repeat(43);
    let res = app
        .ig_callback(&[("code", &code), ("state", &fake)], Some(&fake), None)
        .await;
    assert_eq!(location(&res), ig_state);
    assert!(res.session_token().is_none());

    // Missing state.
    let res = app.ig_callback(&[("code", &code)], None, None).await;
    assert_eq!(location(&res), ig_state);

    // A real state without the browser cookie (someone else's link) or with another.
    let start = app.ig_start(None).await;
    let res = app
        .ig_callback(&[("code", &code), ("state", &start.state)], None, None)
        .await;
    assert_eq!(location(&res), ig_state);
    let res = app
        .ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&fake),
            None,
        )
        .await;
    assert_eq!(location(&res), ig_state);
    // ...which did not burn it: the right browser can still finish.
    let res = app
        .ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert!(
        res.session_token().is_some(),
        "{:?}",
        res.header("location")
    );

    // Reuse.
    let res = app
        .ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert_eq!(location(&res), ig_state);

    // Expired (Redis dropped it).
    let start = app.ig_start(None).await;
    let mut conn = app.state.redis.clone();
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(&start.state)
        .unwrap();
    let key = format!("oauth:ig:{}", hex::encode(Sha256::digest(raw)));
    let _: () = redis::cmd("DEL")
        .arg(&key)
        .query_async(&mut conn)
        .await
        .unwrap();
    let res = app
        .ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert_eq!(location(&res), ig_state);
}

#[sqlx::test(migrations = "../../migrations")]
async fn cancelled_or_failed_instagram_logins_go_back_to_signin(db: PgPool) {
    let app = spawn_app(db).await;
    let start = app.ig_start(None).await;
    let res = app
        .ig_callback(
            &[
                ("error", "access_denied"),
                ("error_reason", "user_denied"),
                ("state", &start.state),
            ],
            Some(&start.state),
            None,
        )
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_denied")
    );

    // A code the provider rejects.
    let start = app.ig_start(None).await;
    let res = app
        .ig_callback(
            &[("code", "not-a-mock-code"), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_failed")
    );

    // No code at all.
    let start = app.ig_start(None).await;
    let res = app
        .ig_callback(&[("state", &start.state)], Some(&start.state), None)
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_failed")
    );
    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
}

/// Instagram that answers the token exchange but fails afterwards.
struct BrokenInstagram;

#[async_trait]
impl InstagramProvider for BrokenInstagram {
    fn authorize_url(&self, state: &str) -> Url {
        Url::parse(&format!(
            "https://www.instagram.com/oauth/authorize?state={state}"
        ))
        .expect("url")
    }
    async fn exchange_code(&self, _code: &str) -> Result<InstagramToken, ProviderError> {
        Ok(InstagramToken {
            access_token: SecretString::from("short"),
            user_id: None,
            expires_in: None,
        })
    }
    async fn long_lived_token(&self, _t: &SecretString) -> Result<InstagramToken, ProviderError> {
        Ok(InstagramToken {
            access_token: SecretString::from("long"),
            user_id: None,
            expires_in: None,
        })
    }
    async fn refresh_token(&self, _t: &SecretString) -> Result<InstagramToken, ProviderError> {
        Err(ProviderError::Unavailable("down".into()))
    }
    async fn fetch_profile(&self, _t: &SecretString) -> Result<InstagramProfile, ProviderError> {
        Err(ProviderError::Unavailable("HTTP 503".into()))
    }
    async fn fetch_media(&self, _t: &SecretString) -> Result<Vec<InstagramMedia>, ProviderError> {
        Err(ProviderError::Unavailable("HTTP 503".into()))
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn provider_failures_redirect_with_ig_failed(db: PgPool) {
    let app = spawn_app_with_instagram(
        db,
        test_config(&common::redis_url()),
        Arc::new(BrokenInstagram),
    )
    .await;
    let start = app.ig_start(None).await;
    assert!(
        start
            .location
            .starts_with("https://www.instagram.com/oauth/authorize")
    );
    let res = app
        .ig_callback(
            &[("code", "real-code"), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_failed")
    );
    assert!(res.session_token().is_none());
    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn suspended_creators_cannot_sign_in(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(creator.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    let res = app.ig_login(&MOCK_PERSONAS[0].login(), None).await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=account_suspended")
    );
    assert!(res.session_token().is_none());
}

#[sqlx::test(migrations = "../../migrations")]
async fn anonymized_accounts_start_over_as_new_creators(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    sqlx::query("UPDATE users SET deleted_at = now() WHERE id = $1")
        .bind(creator.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    let res = app.ig_login(&MOCK_PERSONAS[0].login(), None).await;
    assert_eq!(location(&res), format!("{APP_ORIGIN}/creator/onboarding"));
    let me = app.me(&res.session_token().unwrap()).await.json();
    assert_ne!(me["user"]["id"], creator.user_id.to_string());
    assert_eq!(me["instagram"]["username"], "sana.styles");
}

// ---------------------------------------------------------------- deployed environments

#[sqlx::test(migrations = "../../migrations")]
async fn mock_instagram_fails_closed_when_deployed(db: PgPool) {
    // Startup refuses mock providers in production/staging without the opt-in...
    let redis = server::state::connect_redis(&SecretString::from(common::redis_url())).unwrap();
    let mailer = Arc::new(integrations::InMemoryMailer::new());
    for env in ["production", "staging"] {
        let refused = server::state::AppState::new(
            Arc::new(deployed_config(env, &[])),
            db.clone(),
            redis.clone(),
            mailer.clone(),
        );
        let err = refused.err().expect("refused").to_string();
        assert!(err.contains("ALLOW_MOCK_PROVIDERS"), "{err}");
    }
    // ...accepts them with it...
    assert!(
        server::state::AppState::new(
            Arc::new(deployed_config(
                "production",
                &[("ALLOW_MOCK_PROVIDERS", "true")]
            )),
            db.clone(),
            redis.clone(),
            mailer.clone(),
        )
        .is_ok()
    );

    // ...and even if a mock provider gets wired up anyway, sign-in refuses it.
    let app = spawn_app_with_instagram(db, deployed_config("staging", &[]), mock_instagram()).await;
    let res = app.get("/api/v1/auth/instagram/start").await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_failed")
    );
    let state = "A".repeat(43);
    let code = MOCK_PERSONAS[0].login().code();
    let res = app
        .ig_callback(&[("code", &code), ("state", &state)], Some(&state), None)
        .await;
    assert_eq!(
        location(&res),
        format!("{APP_ORIGIN}/signin?error=ig_failed")
    );
    assert!(res.session_token().is_none());
    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
}

// ---------------------------------------------------------------- mock consent page

#[sqlx::test(migrations = "../../migrations")]
async fn mock_consent_page_lists_personas_and_continues(db: PgPool) {
    let app = spawn_app(db).await;
    let start = app.ig_start(None).await;
    let path = start.location.strip_prefix(APP_ORIGIN).unwrap();
    let res = app.get(path).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.header("content-type").unwrap().starts_with("text/html"));
    let csp = res.header("content-security-policy").unwrap();
    assert!(csp.contains("default-src 'none'"), "{csp}");
    let html = String::from_utf8(res.body.to_vec()).unwrap();
    for persona in &MOCK_PERSONAS {
        assert!(
            html.contains(&format!("@{}", persona.username)),
            "{}",
            persona.username
        );
    }
    assert!(html.contains("PERSONAL"));
    assert!(html.contains(&format!("state={}", start.state)));
    assert!(html.contains("error=access_denied"));

    // The custom form redirects to the callback with an encoded code.
    let res = app
        .get(&format!(
            "/api/v1/dev/instagram/authorize?state={}&username=My.Handle&followers=7%2C500&account_type=BUSINESS&style=natural",
            start.state
        ))
        .await;
    assert_eq!(res.status, StatusCode::FOUND);
    let to = Url::parse(location(&res)).unwrap();
    assert_eq!(to.path(), "/api/v1/auth/instagram/callback");
    let query: std::collections::HashMap<_, _> = to.query_pairs().into_owned().collect();
    assert_eq!(query["code"], "mock-v1:BUSINESS:7500:natural:my.handle");
    assert_eq!(query["state"], start.state);
    let res = app
        .ig_callback(
            &[("code", &query["code"]), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await;
    assert!(res.session_token().is_some());

    // Invalid input re-renders with an error (escaped).
    let res = app
        .get("/api/v1/dev/instagram/authorize?state=abc&username=%3Cscript%3E&followers=10")
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let html = String::from_utf8(res.body.to_vec()).unwrap();
    assert!(html.contains("role=\"alert\""));
    assert!(!html.contains("<script>"));
    assert!(html.contains("&lt;script&gt;"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn mock_consent_page_validates_its_input(db: PgPool) {
    let app = spawn_app(db).await;
    app.get("/api/v1/dev/instagram/authorize")
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    app.get("/api/v1/dev/instagram/authorize?state=a%20b")
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    app.get(
        "/api/v1/dev/instagram/authorize?state=abc&redirect_uri=https%3A%2F%2Fevil.example%2Fcb",
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
}

#[sqlx::test(migrations = "../../migrations")]
async fn mock_consent_page_follows_the_mock_provider(db: PgPool) {
    // Live provider.
    let live = test_config_with(
        &common::redis_url(),
        &[
            ("INSTAGRAM_PROVIDER", "live"),
            ("INSTAGRAM_APP_ID", "1234567890"),
            ("INSTAGRAM_APP_SECRET", "app-secret"),
        ],
    );
    let app = spawn_app_with_config(db.clone(), live).await;
    app.get("/api/v1/dev/instagram/authorize?state=abc")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Live start goes to Instagram itself.
    let start = app.ig_start(None).await;
    assert!(
        start
            .location
            .starts_with("https://www.instagram.com/oauth/authorize?client_id=1234567890&"),
        "{}",
        start.location
    );

    // A demo deployment (ALLOW_MOCK_PROVIDERS=true) serves the consent page, since the
    // mock provider sends creators there. (Without the flag, startup refuses
    // INSTAGRAM_PROVIDER=mock in staging/production.)
    let staging = deployed_config("staging", &[("ALLOW_MOCK_PROVIDERS", "true")]);
    let app = spawn_app_with_config(db, staging).await;
    let page = app.get("/api/v1/dev/instagram/authorize?state=abc").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.header("content-type")
            .is_some_and(|value| value.starts_with("text/html")),
        "{:?}",
        page.header("content-type")
    );
}

// ---------------------------------------------------------------- refresh

#[sqlx::test(migrations = "../../migrations")]
async fn refresh_resyncs_in_the_background_and_is_rate_limited(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    sqlx::query(
        "UPDATE instagram_accounts SET followers_count = 1, last_synced_at = now() - interval '3 days', sync_error = 'old' WHERE user_id = $1",
    )
    .bind(creator.user_id)
    .execute(&app.db)
    .await
    .unwrap();

    let res = app
        .call(ApiRequest::post("/api/v1/me/instagram/refresh").cookie(&creator.token))
        .await;
    assert_eq!(
        res.status,
        StatusCode::ACCEPTED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    app.settle().await;
    let me = app.me(&creator.token).await.json();
    assert_eq!(me["instagram"]["followers_count"], 12_400);
    assert_eq!(me["instagram"]["sync_error"], json!(null));

    let res = app
        .call(ApiRequest::post("/api/v1/me/instagram/refresh").cookie(&creator.token))
        .await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
}

#[sqlx::test(migrations = "../../migrations")]
async fn refresh_is_for_creators_only(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    app.call(ApiRequest::post("/api/v1/me/instagram/refresh").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(ApiRequest::post("/api/v1/me/instagram/refresh"))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // CSRF applies.
    let creator = app.creator(1).await;
    app.call(
        ApiRequest::post("/api/v1/me/instagram/refresh")
            .cookie(&creator.token)
            .origin(None),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
}
