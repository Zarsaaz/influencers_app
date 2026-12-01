//! Auth, sessions, CSRF, `/me` and the `create-admin` command (SPEC §1, §2, §9, §13).

mod common;

use axum::http::{Method, StatusCode};
use axum::routing::get;
use common::{
    ApiRequest, DEAD_REDIS_URL, PASSWORD, TestApp, spawn_app, spawn_app_with, token_in,
    unique_email,
};
use domain::Role;
use integrations::{InMemoryMailer, OutgoingEmail};
use serde_json::json;
use server::admin::{CreateAdminError, CreateAdminOutcome, create_admin};
use server::auth::{AdminUser, AuthUser, BrandUser, CreatorUser, VerifiedBrand};
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use time::OffsetDateTime;
use tower::ServiceExt as _;
use uuid::Uuid;

const NEW_PASSWORD: &str = "Lassi-Lover-Lahore-9";

/// Redis key of the session behind a cookie token.
fn session_key(token: &str) -> String {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(token)
        .expect("session tokens are base64url");
    format!("sess:{}", hex::encode(Sha256::digest(bytes)))
}

async fn redis_ttl(app: &TestApp, key: &str) -> i64 {
    let mut conn = app.state.redis.clone();
    redis::cmd("TTL")
        .arg(key)
        .query_async(&mut conn)
        .await
        .expect("redis TTL")
}

/// Inserts a creator (Instagram-only account) directly; returns its id.
async fn insert_creator(db: &PgPool, email: Option<&str>, onboarded: bool) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO users (id, role, email) VALUES ($1, 'creator', $2)")
        .bind(id)
        .bind(email)
        .execute(db)
        .await
        .expect("insert creator");
    sqlx::query(
        r"
        INSERT INTO creator_profiles (user_id, display_name, niche, city, rate_reel_paisa,
                                      paid_only, onboarded_at, realness, engagement_rate)
        VALUES ($1, 'Sana', 'fashion', 'Lahore', 1500000, true,
                CASE WHEN $2 THEN now() END, 78, 4.25)
        ",
    )
    .bind(id)
    .bind(onboarded)
    .execute(db)
    .await
    .expect("insert creator");
    let username = format!("sana{}", &id.simple().to_string()[..8]);
    sqlx::query(
        r"
        INSERT INTO instagram_accounts (user_id, ig_user_id, username, name, account_type,
                                        followers_count, follows_count, media_count)
        VALUES ($1, $2, $3, 'Sana K', 'MEDIA_CREATOR', 12000, 300, 210)
        ",
    )
    .bind(id)
    .bind(id.to_string())
    .bind(username)
    .execute(db)
    .await
    .expect("insert creator");
    id
}

// ---------------------------------------------------------------- signup

#[sqlx::test(migrations = "../../migrations")]
async fn signup_creates_a_signed_in_brand_and_sends_verification(db: PgPool) {
    let app = spawn_app(db).await;
    let email = unique_email("signup");
    let res = app
        .signup_brand(
            &format!("  {} ", email.to_uppercase()),
            PASSWORD,
            "  Chai   Co. ",
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );

    // Cookie: HttpOnly, Lax, whole site, 30 days; not Secure in the test environment.
    let cookie = res.session_set_cookie().expect("session cookie");
    assert!(cookie.contains("; HttpOnly"), "{cookie}");
    assert!(cookie.contains("; SameSite=Lax"), "{cookie}");
    assert!(cookie.contains("; Path=/"), "{cookie}");
    assert!(cookie.contains("; Max-Age=2592000"), "{cookie}");
    assert!(!cookie.contains("Secure"), "{cookie}");
    let token = res.session_token().unwrap();
    assert_eq!(token.len(), 43);

    let me = res.json();
    let user_id: Uuid = me["user"]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(user_id.get_version_num(), 7, "ids are UUIDv7");
    assert_eq!(me["user"]["role"], "brand");
    assert_eq!(me["user"]["email"], email.as_str());
    assert_eq!(me["user"]["email_verified_at"], json!(null));
    assert_eq!(me["user"]["status"], "active");
    assert!(me["user"]["created_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(me["brand_profile"]["brand_name"], "Chai Co.");
    assert_eq!(me["brand_profile"]["verified_at"], json!(null));
    assert_eq!(me["creator_profile"], json!(null));
    assert_eq!(me["instagram"], json!(null));
    assert_eq!(me["wallet"], json!({"sparks": 0}));
    assert_eq!(me["passes"], json!([]));
    assert_eq!(me["onboarding_complete"], true);

    // Stored: argon2id hash, wallet, one 24h verify token (hash only).
    let (hash, last_login): (String, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT password_hash, last_login_at FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(hash.starts_with("$argon2id$"), "{hash}");
    assert!(last_login.is_some());
    assert_eq!(
        app.count("SELECT count(*) FROM wallets WHERE sparks = 0")
            .await,
        1
    );
    let (purpose, hours): (String, f64) = sqlx::query_as(
        "SELECT purpose, extract(epoch FROM expires_at - created_at)::float8 / 3600 FROM email_tokens",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(purpose, "verify");
    assert!((23.9..=24.1).contains(&hours), "{hours}");

    // Verification email, English + Roman Urdu, linking to the website.
    let emails = app.emails_to(&email).await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].subject.contains("Confirm your email"));
    assert!(emails[0].text_body.contains("Hi Chai Co.!"));
    assert!(emails[0].text_body.contains("Assalam-o-Alaikum"));
    let link_token = token_in(&emails[0].text_body, "/verify-email").unwrap();
    let stored_hash: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM email_tokens")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_ne!(
        stored_hash,
        link_token.as_bytes(),
        "only the hash is stored"
    );

    // The cookie works.
    let res = app.me(&token).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json(), me);
}

#[sqlx::test(migrations = "../../migrations")]
async fn signup_validation_errors_are_422(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.signup_brand("not-an-email", "short", "X").await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(res.session_set_cookie().is_none());
    let body = res.json();
    let mut fields: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap())
        .collect();
    fields.sort_unstable();
    assert_eq!(fields, ["brand_name", "email", "password"]);

    // Missing fields are validation errors too, not `invalid_body`.
    let res = app.post_json("/api/v1/auth/brand/signup", &json!({})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"].as_array().unwrap().len(), 3);

    // Common passwords are refused.
    let res = app
        .signup_brand(&unique_email("common"), "Pakistan786", "Chai Co.")
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "password");

    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
    app.settle().await;
    assert_eq!(app.mailer.sent(), Vec::<OutgoingEmail>::new());
}

#[sqlx::test(migrations = "../../migrations")]
async fn signup_with_a_taken_email_is_409(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("taken").await;
    let res = app
        .signup_brand(
            &brand.email.to_uppercase(),
            "Another-Strong-Pass-1",
            "Other Co.",
        )
        .await;
    res.assert_problem(StatusCode::CONFLICT, "email_taken");
    assert!(res.session_set_cookie().is_none());
    assert_eq!(app.count("SELECT count(*) FROM users").await, 1);
    assert_eq!(app.count("SELECT count(*) FROM brand_profiles").await, 1);
    assert_eq!(app.emails_to(&brand.email).await.len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn signup_is_rate_limited_per_ip(db: PgPool) {
    let app = spawn_app(db).await;
    for i in 0..5 {
        let res = app
            .signup_brand(&unique_email(&format!("ip{i}")), PASSWORD, "Chai Co.")
            .await;
        assert_eq!(res.status, StatusCode::CREATED, "signup {i}");
    }
    let res = app
        .signup_brand(&unique_email("ip5"), PASSWORD, "Chai Co.")
        .await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after: u64 = res.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=3600).contains(&retry_after), "{retry_after}");
    assert_eq!(app.count("SELECT count(*) FROM users").await, 5);
}

#[sqlx::test(migrations = "../../migrations")]
async fn signup_succeeds_when_mail_delivery_fails(db: PgPool) {
    let app = spawn_app_with(db, &common::redis_url(), InMemoryMailer::failing()).await;
    let res = app
        .signup_brand(&unique_email("nomail"), PASSWORD, "Chai Co.")
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    app.settle().await;
    assert_eq!(app.count("SELECT count(*) FROM users").await, 1);
}

// ---------------------------------------------------------------- sign-in

#[sqlx::test(migrations = "../../migrations")]
async fn signin_issues_a_fresh_session_and_ends_the_old_one(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("signin").await;
    sqlx::query("UPDATE users SET last_login_at = NULL")
        .execute(&app.db)
        .await
        .unwrap();

    // Signing in with an existing cookie rotates it.
    let res = app
        .call(
            ApiRequest::post("/api/v1/auth/signin")
                .cookie(&brand.token)
                .json(&json!({"email": format!(" {} ", brand.email.to_uppercase()), "password": PASSWORD})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let new_token = res.session_token().unwrap();
    assert_ne!(new_token, brand.token);
    assert_eq!(res.json()["user"]["id"], brand.user_id.to_string());
    assert_eq!(res.json()["brand_profile"]["brand_name"], "Chai Co.");

    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    assert_eq!(app.me(&new_token).await.status, StatusCode::OK);
    assert_eq!(
        app.count("SELECT count(*) FROM users WHERE last_login_at IS NOT NULL")
            .await,
        1
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn wrong_password_and_unknown_email_look_the_same(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("wrongpw").await;

    let wrong = app.signin(&brand.email, "Not-The-Password-1").await;
    wrong.assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert!(wrong.session_set_cookie().is_none());

    let unknown = app.signin(&unique_email("ghost"), PASSWORD).await;
    unknown.assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert_eq!(wrong.body, unknown.body);

    // Missing fields are a 422, not a credentials check.
    let res = app
        .post_json("/api/v1/auth/signin", &json!({"email": ""}))
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn suspended_accounts_cannot_sign_in(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("suspended").await;
    sqlx::query("UPDATE users SET status = 'suspended', suspended_reason = 'spam'")
        .execute(&app.db)
        .await
        .unwrap();

    app.signin(&brand.email, PASSWORD)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "account_suspended");
    // The status is only revealed to someone who knows the password.
    app.signin(&brand.email, "Not-The-Password-1")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
}

#[sqlx::test(migrations = "../../migrations")]
async fn creators_cannot_use_password_sign_in(db: PgPool) {
    let app = spawn_app(db).await;
    let email = unique_email("creator");
    insert_creator(&app.db, Some(&email), true).await;
    app.signin(&email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
}

#[sqlx::test(migrations = "../../migrations")]
async fn signin_is_rate_limited_per_email(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("limited").await;
    for _ in 0..5 {
        app.signin(&brand.email, "Not-The-Password-1")
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    }
    // Even the right password is refused now, from any IP.
    let elsewhere = spawn_app(app.db.clone()).await;
    let res = elsewhere.signin(&brand.email, PASSWORD).await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after: u64 = res.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=900).contains(&retry_after), "{retry_after}");
    // The limit is per email: other accounts are unaffected (case-insensitively the same email is).
    app.signin(&brand.email.to_uppercase(), PASSWORD)
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    app.signin(&unique_email("other"), PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
}

#[sqlx::test(migrations = "../../migrations")]
async fn signin_is_rate_limited_per_ip(db: PgPool) {
    let app = spawn_app(db).await;
    for i in 0..10 {
        app.signin(&unique_email(&format!("spray{i}")), PASSWORD)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    }
    app.signin(&unique_email("spray10"), PASSWORD)
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
}

#[sqlx::test(migrations = "../../migrations")]
async fn auth_fails_closed_when_redis_is_down(db: PgPool) {
    let healthy = spawn_app(db.clone()).await;
    let brand = healthy.signup("redisdown").await;

    let app = spawn_app_with(db, DEAD_REDIS_URL, InMemoryMailer::new()).await;
    app.signin(&brand.email, PASSWORD)
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable");
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable");
    app.signup_brand(&unique_email("redisdown2"), PASSWORD, "Chai Co.")
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable");
    assert_eq!(app.count("SELECT count(*) FROM users").await, 1);
}

// ---------------------------------------------------------------- sessions

#[sqlx::test(migrations = "../../migrations")]
async fn sessions_live_in_redis_with_idle_and_absolute_expiry(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("ttl").await;
    let key = session_key(&brand.token);
    let week = 7 * 24 * 60 * 60;

    let ttl = redis_ttl(&app, &key).await;
    assert!((week - 60..=week).contains(&ttl), "{ttl}");
    let mut conn = app.state.redis.clone();
    let members: Vec<String> = redis::cmd("SMEMBERS")
        .arg(format!("user_sess:{}", brand.user_id))
        .query_async(&mut conn)
        .await
        .unwrap();
    assert_eq!(members, [key.trim_start_matches("sess:")]);
    let raw: String = redis::cmd("GET")
        .arg(&key)
        .query_async(&mut conn)
        .await
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(data["user_id"], brand.user_id.to_string());
    assert_eq!(data["role"], "brand");
    assert!(data["created_at"].is_i64());

    // Using the session refreshes the idle TTL.
    let _: () = redis::cmd("EXPIRE")
        .arg(&key)
        .arg(100)
        .query_async(&mut conn)
        .await
        .unwrap();
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);
    assert!(redis_ttl(&app, &key).await > week - 60);

    // Sessions older than 30 days are rejected and deleted, however active.
    let old = json!({
        "user_id": brand.user_id,
        "role": "brand",
        "created_at": OffsetDateTime::now_utc().unix_timestamp() - 31 * 24 * 60 * 60,
    });
    let _: () = redis::cmd("SET")
        .arg(&key)
        .arg(old.to_string())
        .query_async(&mut conn)
        .await
        .unwrap();
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    assert_eq!(redis_ttl(&app, &key).await, -2, "the key is gone");
}

#[sqlx::test(migrations = "../../migrations")]
async fn signout_ends_the_session_and_clears_the_cookie(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("signout").await;
    let res = app
        .call(ApiRequest::post("/api/v1/auth/signout").cookie(&brand.token))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let cookie = res.session_set_cookie().unwrap();
    assert!(cookie.starts_with("dp_session=;"), "{cookie}");
    assert!(cookie.contains("Max-Age=0"), "{cookie}");
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    assert_eq!(redis_ttl(&app, &session_key(&brand.token)).await, -2);

    // Idempotent: no cookie, or an already-ended one, is still 204.
    assert_eq!(
        app.call(ApiRequest::post("/api/v1/auth/signout"))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        app.call(ApiRequest::post("/api/v1/auth/signout").cookie(&brand.token))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

// ---------------------------------------------------------------- /me

#[sqlx::test(migrations = "../../migrations")]
async fn me_requires_a_valid_session(db: PgPool) {
    let app = spawn_app(db).await;
    app.get("/api/v1/me")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.me("garbage")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.me(&"A".repeat(43))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn suspended_users_are_rejected_and_their_sessions_revoked(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("suspend-me").await;
    sqlx::query("UPDATE users SET status = 'suspended'")
        .execute(&app.db)
        .await
        .unwrap();
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "account_suspended");

    sqlx::query("UPDATE users SET status = 'active'")
        .execute(&app.db)
        .await
        .unwrap();
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn me_for_creators_includes_profile_and_instagram(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = insert_creator(&app.db, None, false).await;
    let token = app
        .state
        .sessions
        .create(creator, Role::Creator)
        .await
        .unwrap();

    let res = app.me(&token).await;
    assert_eq!(res.status, StatusCode::OK);
    let me = res.json();
    assert_eq!(me["user"]["role"], "creator");
    assert_eq!(me["user"]["email"], json!(null));
    assert_eq!(me["brand_profile"], json!(null));
    assert_eq!(me["creator_profile"]["display_name"], "Sana");
    assert_eq!(me["creator_profile"]["rate_reel_paisa"], 1_500_000);
    assert_eq!(me["creator_profile"]["engagement_rate"], 4.25);
    assert_eq!(me["creator_profile"]["realness"], 78);
    assert_eq!(me["instagram"]["account_type"], "MEDIA_CREATOR");
    assert_eq!(me["instagram"]["followers_count"], 12000);
    assert_eq!(me["wallet"], json!({"sparks": 0}));
    assert_eq!(me["onboarding_complete"], false);

    sqlx::query("UPDATE creator_profiles SET onboarded_at = now()")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(app.me(&token).await.json()["onboarding_complete"], true);
}

#[sqlx::test(migrations = "../../migrations")]
async fn me_lists_only_active_passes(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("passes").await;
    for (starts, ends) in [
        ("-40 days", "-10 days"),
        ("-1 day", "29 days"),
        ("1 day", "31 days"),
    ] {
        sqlx::query(
            "INSERT INTO passes (id, user_id, kind, starts_at, ends_at) VALUES ($1, $2, 'brand_pass', now() + $3::interval, now() + $4::interval)",
        )
        .bind(Uuid::now_v7())
        .bind(brand.user_id)
        .bind(starts)
        .bind(ends)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let passes = app.me(&brand.token).await.json()["passes"].clone();
    assert_eq!(passes.as_array().unwrap().len(), 1, "{passes}");
    assert_eq!(passes[0]["kind"], "brand_pass");
}

// ---------------------------------------------------------------- role extractors

#[sqlx::test(migrations = "../../migrations")]
async fn role_extractors_enforce_roles_and_verified_email(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("roles").await;
    let creator_id = insert_creator(&app.db, None, true).await;
    let creator = app
        .state
        .sessions
        .create(creator_id, Role::Creator)
        .await
        .unwrap();

    let router = axum::Router::new()
        .route("/any", get(|_: AuthUser| async { "ok" }))
        .route("/brand", get(|_: BrandUser| async { "ok" }))
        .route("/creator", get(|_: CreatorUser| async { "ok" }))
        .route("/admin", get(|_: AdminUser| async { "ok" }))
        .route("/verified-brand", get(|_: VerifiedBrand| async { "ok" }))
        .with_state(app.state.clone());
    let status = |path: &'static str, token: String| {
        let router = router.clone();
        async move {
            let request = ApiRequest::get(path).cookie(&token).build();
            router.oneshot(request).await.unwrap().status()
        }
    };

    assert_eq!(status("/any", brand.token.clone()).await, StatusCode::OK);
    assert_eq!(status("/any", creator.clone()).await, StatusCode::OK);
    assert_eq!(status("/brand", brand.token.clone()).await, StatusCode::OK);
    assert_eq!(
        status("/brand", creator.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(status("/creator", creator.clone()).await, StatusCode::OK);
    assert_eq!(
        status("/creator", brand.token.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status("/admin", brand.token.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        status("/any", "nope".into()).await,
        StatusCode::UNAUTHORIZED
    );

    // Brands must verify their email for gated actions (403 `email_unverified`).
    let request = ApiRequest::get("/verified-brand")
        .cookie(&brand.token)
        .build();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
        "email_unverified"
    );
    assert_eq!(
        status("/verified-brand", creator.clone()).await,
        StatusCode::FORBIDDEN
    );

    let token = app.token_from_email(&brand.email, "/verify-email").await;
    let res = app
        .post_json("/api/v1/auth/verify-email", &json!({"token": token}))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        status("/verified-brand", brand.token.clone()).await,
        StatusCode::OK
    );
}

// ---------------------------------------------------------------- email verification

#[sqlx::test(migrations = "../../migrations")]
async fn verify_email_works_once(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("verify").await;
    let token = app.token_from_email(&brand.email, "/verify-email").await;

    // No session needed: the link may be opened on another device.
    let res = app
        .post_json("/api/v1/auth/verify-email", &json!({"token": token}))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let verified_at = app.me(&brand.token).await.json()["user"]["email_verified_at"].clone();
    assert!(verified_at.is_string(), "{verified_at}");

    app.post_json("/api/v1/auth/verify-email", &json!({"token": token}))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
}

#[sqlx::test(migrations = "../../migrations")]
async fn verify_email_rejects_expired_unknown_and_malformed_tokens(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("verify-bad").await;
    let token = app.token_from_email(&brand.email, "/verify-email").await;

    sqlx::query("UPDATE email_tokens SET expires_at = now() - interval '1 second'")
        .execute(&app.db)
        .await
        .unwrap();
    app.post_json("/api/v1/auth/verify-email", &json!({"token": token}))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");

    for bad in [
        json!({"token": "A".repeat(43)}),
        json!({"token": "garbage"}),
        json!({}),
    ] {
        app.post_json("/api/v1/auth/verify-email", &bad)
            .await
            .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
    }
    assert_eq!(
        app.count("SELECT count(*) FROM users WHERE email_verified_at IS NOT NULL")
            .await,
        0
    );

    // A reset token can't verify an email.
    app.post_json(
        "/api/v1/auth/forgot-password",
        &json!({"email": brand.email}),
    )
    .await;
    let reset = app.token_from_email(&brand.email, "/reset-password").await;
    app.post_json("/api/v1/auth/verify-email", &json!({"token": reset}))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
}

#[sqlx::test(migrations = "../../migrations")]
async fn resend_verification_replaces_the_link(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("resend").await;
    let first = app.token_from_email(&brand.email, "/verify-email").await;

    let res = app
        .call(ApiRequest::post("/api/v1/auth/resend-verification").cookie(&brand.token))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(app.emails_to(&brand.email).await.len(), 2);
    let second = app.token_from_email(&brand.email, "/verify-email").await;
    assert_ne!(first, second);

    app.post_json("/api/v1/auth/verify-email", &json!({"token": first}))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
    let res = app
        .post_json("/api/v1/auth/verify-email", &json!({"token": second}))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    // Already verified: still 202, nothing sent.
    let res = app
        .call(ApiRequest::post("/api/v1/auth/resend-verification").cookie(&brand.token))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(app.emails_to(&brand.email).await.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn resend_verification_needs_a_session_and_is_rate_limited(db: PgPool) {
    let app = spawn_app(db).await;
    app.call(ApiRequest::post("/api/v1/auth/resend-verification"))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");

    let brand = app.signup("resend-limit").await;
    for _ in 0..3 {
        let res = app
            .call(ApiRequest::post("/api/v1/auth/resend-verification").cookie(&brand.token))
            .await;
        assert_eq!(res.status, StatusCode::ACCEPTED);
    }
    app.call(ApiRequest::post("/api/v1/auth/resend-verification").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(app.emails_to(&brand.email).await.len(), 4);
}

// ---------------------------------------------------------------- password reset

#[sqlx::test(migrations = "../../migrations")]
async fn forgot_password_is_always_202_and_only_mails_real_accounts(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("forgot").await;
    let ghost = unique_email("ghost");

    let unknown = app
        .post_json("/api/v1/auth/forgot-password", &json!({"email": ghost}))
        .await;
    assert_eq!(unknown.status, StatusCode::ACCEPTED);
    assert_eq!(app.emails_to(&ghost).await, Vec::<OutgoingEmail>::new());

    let known = app
        .post_json(
            "/api/v1/auth/forgot-password",
            &json!({"email": brand.email.to_uppercase()}),
        )
        .await;
    assert_eq!(known.status, StatusCode::ACCEPTED);
    assert_eq!(known.body, unknown.body);
    let emails = app.emails_to(&brand.email).await;
    assert_eq!(emails.len(), 2, "verify + reset");
    assert!(emails[1].subject.contains("Reset your"));
    assert!(emails[1].text_body.contains("1 ghante"));
    assert!(token_in(&emails[1].text_body, "/reset-password").is_some());
    let hours: f64 = sqlx::query_scalar(
        "SELECT extract(epoch FROM expires_at - created_at)::float8 / 3600 FROM email_tokens WHERE purpose = 'reset'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!((0.95..=1.05).contains(&hours), "{hours}");

    // Creators (no password) get nothing either.
    let creator_email = unique_email("creator");
    insert_creator(&app.db, Some(&creator_email), true).await;
    let res = app
        .post_json(
            "/api/v1/auth/forgot-password",
            &json!({"email": creator_email}),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(
        app.emails_to(&creator_email).await,
        Vec::<OutgoingEmail>::new()
    );

    // Malformed addresses are a validation error.
    app.post_json("/api/v1/auth/forgot-password", &json!({"email": "nope"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[sqlx::test(migrations = "../../migrations")]
async fn forgot_password_is_rate_limited_per_email(db: PgPool) {
    let app = spawn_app(db).await;
    let ghost = unique_email("ghost-limit");
    for _ in 0..3 {
        let res = app
            .post_json("/api/v1/auth/forgot-password", &json!({"email": ghost}))
            .await;
        assert_eq!(res.status, StatusCode::ACCEPTED);
    }
    app.post_json("/api/v1/auth/forgot-password", &json!({"email": ghost}))
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
}

#[sqlx::test(migrations = "../../migrations")]
async fn reset_password_works_once_and_ends_every_session(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("reset").await;
    let other_device = app
        .signin(&brand.email, PASSWORD)
        .await
        .session_token()
        .unwrap();
    app.post_json(
        "/api/v1/auth/forgot-password",
        &json!({"email": brand.email}),
    )
    .await;
    let token = app.token_from_email(&brand.email, "/reset-password").await;

    let res = app
        .post_json(
            "/api/v1/auth/reset-password",
            &json!({"token": token, "password": NEW_PASSWORD}),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    for session in [&brand.token, &other_device] {
        app.me(session)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
    app.signin(&brand.email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    let res = app.signin(&brand.email, NEW_PASSWORD).await;
    assert_eq!(res.status, StatusCode::OK);
    // Using the emailed link proved the address works.
    assert!(res.json()["user"]["email_verified_at"].is_string());

    app.post_json(
        "/api/v1/auth/reset-password",
        &json!({"token": token, "password": "Yet-Another-Pass-77"}),
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
}

#[sqlx::test(migrations = "../../migrations")]
async fn reset_password_checks_the_password_before_using_the_token(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("reset-rules").await;
    app.post_json(
        "/api/v1/auth/forgot-password",
        &json!({"email": brand.email}),
    )
    .await;
    let token = app.token_from_email(&brand.email, "/reset-password").await;

    let res = app
        .post_json(
            "/api/v1/auth/reset-password",
            &json!({"token": token, "password": "password123"}),
        )
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "password");

    app.post_json(
        "/api/v1/auth/reset-password",
        &json!({"token": "garbage", "password": NEW_PASSWORD}),
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");

    // The token survived the rejected attempt, but not its expiry.
    sqlx::query(
        "UPDATE email_tokens SET expires_at = now() - interval '1 second' WHERE purpose = 'reset'",
    )
    .execute(&app.db)
    .await
    .unwrap();
    app.post_json(
        "/api/v1/auth/reset-password",
        &json!({"token": token, "password": NEW_PASSWORD}),
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "invalid_token");
    sqlx::query(
        "UPDATE email_tokens SET expires_at = now() + interval '1 hour' WHERE purpose = 'reset'",
    )
    .execute(&app.db)
    .await
    .unwrap();
    let res = app
        .post_json(
            "/api/v1/auth/reset-password",
            &json!({"token": token, "password": NEW_PASSWORD}),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    // The session store must be reachable, or nothing changes.
    app.post_json(
        "/api/v1/auth/forgot-password",
        &json!({"email": brand.email}),
    )
    .await;
    let token = app.token_from_email(&brand.email, "/reset-password").await;
    let down = spawn_app_with(app.db.clone(), DEAD_REDIS_URL, InMemoryMailer::new()).await;
    down.post_json(
        "/api/v1/auth/reset-password",
        &json!({"token": token, "password": "Yet-Another-Pass-77"}),
    )
    .await
    .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable");
    assert_eq!(
        app.signin(&brand.email, NEW_PASSWORD).await.status,
        StatusCode::OK
    );
}

// ---------------------------------------------------------------- password change

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_rotates_this_session_and_ends_the_others(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("change").await;
    let other_device = app
        .signin(&brand.email, PASSWORD)
        .await
        .session_token()
        .unwrap();

    let res = app
        .call(
            ApiRequest::post("/api/v1/me/password")
                .cookie(&brand.token)
                .json(&json!({"current_password": PASSWORD, "new_password": NEW_PASSWORD})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let rotated = res.session_token().expect("a fresh cookie");
    assert_ne!(rotated, brand.token);

    for old in [&brand.token, &other_device] {
        app.me(old)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
    assert_eq!(app.me(&rotated).await.status, StatusCode::OK);
    app.signin(&brand.email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert_eq!(
        app.signin(&brand.email, NEW_PASSWORD).await.status,
        StatusCode::OK
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_validates_input(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("change-bad").await;
    let change = |current: &str, new: &str| {
        ApiRequest::post("/api/v1/me/password")
            .cookie(&brand.token)
            .json(&json!({"current_password": current, "new_password": new}))
    };

    let res = app.call(change("Not-The-Password-1", NEW_PASSWORD)).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "current_password");

    let res = app.call(change(PASSWORD, "qwertyuiop")).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "new_password");

    // Nothing changed and the session still works.
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);
    assert_eq!(
        app.signin(&brand.email, PASSWORD).await.status,
        StatusCode::OK
    );

    app.call(ApiRequest::post("/api/v1/me/password").json(&json!({})))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn creators_have_no_password_to_change(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = insert_creator(&app.db, None, true).await;
    let token = app
        .state
        .sessions
        .create(creator, Role::Creator)
        .await
        .unwrap();
    app.call(
        ApiRequest::post("/api/v1/me/password")
            .cookie(&token)
            .json(&json!({"current_password": "x", "new_password": NEW_PASSWORD})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}

// ---------------------------------------------------------------- CSRF

#[sqlx::test(migrations = "../../migrations")]
async fn state_changing_requests_need_the_website_origin(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("csrf").await;
    let signin = |origin: Option<&str>| {
        ApiRequest::post("/api/v1/auth/signin")
            .origin(origin)
            .json(&json!({"email": brand.email, "password": PASSWORD}))
    };

    app.call(signin(None))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    app.call(signin(Some("https://evil.example")))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    app.call(signin(Some("null")))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    // Without Origin, a same-site Referer is accepted.
    let res = app
        .call(signin(None).header("referer", "http://localhost:3000/signin?next=/brand"))
        .await;
    assert_eq!(res.status, StatusCode::OK);

    // A cross-site signout can't end the session either.
    app.call(
        ApiRequest::post("/api/v1/auth/signout")
            .cookie(&brand.token)
            .origin(Some("https://evil.example")),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);

    // Reads need no Origin.
    let res = app
        .call(ApiRequest::new(Method::GET, "/api/v1/me").cookie(&brand.token))
        .await;
    assert_eq!(res.status, StatusCode::OK);
}

// ---------------------------------------------------------------- create-admin

#[sqlx::test(migrations = "../../migrations")]
async fn create_admin_creates_then_resets(db: PgPool) {
    let app = spawn_app(db).await;
    let email = unique_email("admin");

    let created = create_admin(&app.db, &format!(" {} ", email.to_uppercase()), PASSWORD)
        .await
        .unwrap();
    let CreateAdminOutcome::Created(id) = created else {
        panic!("expected Created, got {created:?}");
    };
    let res = app.signin(&email, PASSWORD).await;
    assert_eq!(res.status, StatusCode::OK);
    let me = res.json();
    assert_eq!(me["user"]["id"], id.to_string());
    assert_eq!(me["user"]["role"], "admin");
    assert!(me["user"]["email_verified_at"].is_string());
    assert_eq!(me["onboarding_complete"], true);
    assert_eq!(me["brand_profile"], json!(null));

    // Running it again resets the password (and reactivates a suspended admin).
    sqlx::query("UPDATE users SET status = 'suspended'")
        .execute(&app.db)
        .await
        .unwrap();
    let updated = create_admin(&app.db, &email, NEW_PASSWORD).await.unwrap();
    assert_eq!(updated, CreateAdminOutcome::Updated(id));
    app.signin(&email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert_eq!(
        app.signin(&email, NEW_PASSWORD).await.status,
        StatusCode::OK
    );

    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_log WHERE target_id = $1 ORDER BY created_at")
            .bind(id)
            .fetch_all(&app.db)
            .await
            .unwrap();
    assert_eq!(actions, ["admin.create", "admin.reset_password"]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_admin_validates_and_never_converts_other_accounts(db: PgPool) {
    let app = spawn_app(db).await;
    let error = create_admin(&app.db, "not-an-email", "short")
        .await
        .unwrap_err();
    let CreateAdminError::Invalid(errors) = error else {
        panic!("expected Invalid, got {error:?}");
    };
    assert_eq!(errors.len(), 2);

    let brand = app.signup("not-admin").await;
    let error = create_admin(&app.db, &brand.email, NEW_PASSWORD)
        .await
        .unwrap_err();
    assert!(
        matches!(error, CreateAdminError::EmailInUse(Role::Brand)),
        "{error:?}"
    );
    assert_eq!(
        app.count("SELECT count(*) FROM users WHERE role = 'admin'")
            .await,
        0
    );
    assert_eq!(
        app.signin(&brand.email, PASSWORD).await.status,
        StatusCode::OK
    );
}
