//! The platform owner console (SPEC §17): enabling, sign-in and the `dp_owner`
//! session, the page-view beacon, the analytics flush, the rollup and retention jobs,
//! job runs, captured logs and every dashboard endpoint.

mod common;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};

use axum::http::StatusCode;
use common::{
    ApiRequest, OWNER_EMAIL, OWNER_PASSWORD, PROBLEM_JSON, Stage, TestApp, deployed_config,
    offer_body, spawn_app, spawn_app_with_config, spawn_owner_app,
};
use serde_json::{Value, json};
use server::analytics::counters::{self, Cell};
use server::analytics::minute_label;
use server::jobs::{self, Job};
use server::logs::{CaptureLayer, LogEntry};
use sqlx::PgPool;
use time::OffsetDateTime;
use tracing_subscriber::layer::SubscriberExt as _;
use uuid::Uuid;

const BROWSER: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

const OWNER_ROUTES: [&str; 9] = [
    "/api/v1/platform/me",
    "/api/v1/platform/overview",
    "/api/v1/platform/money",
    "/api/v1/platform/users",
    "/api/v1/platform/traffic",
    "/api/v1/platform/activity",
    "/api/v1/platform/logs",
    "/api/v1/platform/system",
    "/api/v1/platform/money?range=7d",
];

#[track_caller]
fn ok(res: &common::TestResponse) -> Value {
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

async fn redis_query<T: redis::FromRedisValue>(app: &TestApp, cmd: &redis::Cmd) -> T {
    let mut conn = app.state.redis.clone();
    cmd.query_async(&mut conn).await.expect("redis")
}

fn other_ip() -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(Uuid::new_v4().as_u128()))
}

/// An RFC 3339 instant from a JSON string.
fn at(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(
        value.as_str().expect("a time"),
        &time::format_description::well_known::Rfc3339,
    )
    .expect("RFC 3339")
}

async fn audit_actions(app: &TestApp) -> Vec<(String, Option<Uuid>, Value)> {
    sqlx::query_as("SELECT action, actor_id, meta FROM audit_log WHERE action LIKE 'platform.%' ORDER BY created_at, id")
        .fetch_all(&app.db)
        .await
        .expect("audit")
}

// ---------------------------------------------------------------- enabling

#[sqlx::test(migrations = "../../migrations")]
async fn a_console_without_hashes_has_no_routes(db: PgPool) {
    let app = spawn_app(db).await;
    assert!(app.state.config.platform_admin.is_none());
    for uri in OWNER_ROUTES {
        app.get(uri)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    app.owner_signin(OWNER_EMAIL, OWNER_PASSWORD)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.call(ApiRequest::post("/api/v1/platform/signout"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Even with a real-looking cookie.
    app.call(ApiRequest::get("/api/v1/platform/me").owner(&"A".repeat(43)))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

// ---------------------------------------------------------------- sign-in

#[sqlx::test(migrations = "../../migrations")]
async fn the_owner_signs_in_with_a_strict_cookie(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let res = app.owner_signin("  Owner@Demo.PK ", OWNER_PASSWORD).await;
    let body = ok(&res);
    assert_eq!(body["signed_in"], true);
    assert_eq!(body["idle_timeout_secs"], 1800);
    assert_eq!(res.header("cache-control"), Some("no-store"));
    let cookie = res.owner_set_cookie().unwrap();
    assert!(cookie.contains("; HttpOnly"), "{cookie}");
    assert!(cookie.contains("; SameSite=Strict"), "{cookie}");
    assert!(cookie.contains("; Path=/"), "{cookie}");
    assert!(cookie.contains("; Max-Age=43200"), "{cookie}");
    assert!(!cookie.contains("Secure"), "plain http in tests: {cookie}");
    assert!(res.session_set_cookie().is_none(), "no user session");
    let token = res.owner_token().unwrap();
    assert_eq!(token.len(), 43);

    let me = app.owner_get(&token, "/api/v1/platform/me").await;
    let me_body = ok(&me);
    assert_eq!(me_body["signed_in"], true);
    assert_eq!(me_body["expires_at"], body["expires_at"]);
    assert_eq!(me.header("cache-control"), Some("no-store"));
    let expires = OffsetDateTime::parse(
        me_body["expires_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let hours = (expires - OffsetDateTime::now_utc()).whole_minutes();
    assert!((12 * 60 - 2..=12 * 60).contains(&hours), "{hours}");

    // Audited without the email.
    let audit = audit_actions(&app).await;
    assert_eq!(audit.len(), 1);
    assert_eq!(audit[0].0, "platform.signin");
    assert_eq!(audit[0].1, None);
    assert!(!audit[0].2.to_string().contains("owner@"), "{}", audit[0].2);

    // Signing in again rotates the session.
    let again = app
        .call(
            ApiRequest::post("/api/v1/platform/signin")
                .owner(&token)
                .json(&json!({"email": OWNER_EMAIL, "password": OWNER_PASSWORD})),
        )
        .await;
    ok(&again);
    let new_token = again.owner_token().unwrap();
    assert_ne!(new_token, token);
    app.owner_get(&token, "/api/v1/platform/me")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    ok(&app.owner_get(&new_token, "/api/v1/platform/me").await);
}

#[sqlx::test(migrations = "../../migrations")]
async fn wrong_email_and_wrong_password_look_the_same(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let wrong_email = app.owner_signin("someone@demo.pk", OWNER_PASSWORD).await;
    let wrong_password = app.owner_signin(OWNER_EMAIL, "DealPakki-owner-2").await;
    let empty = app.owner_signin("", "").await;
    for res in [&wrong_email, &wrong_password, &empty] {
        res.assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
        assert!(res.owner_set_cookie().is_none());
    }
    assert_eq!(wrong_email.body, wrong_password.body);
    let audit = audit_actions(&app).await;
    assert_eq!(audit.len(), 3);
    assert!(audit.iter().all(|(action, actor, meta)| {
        action == "platform.signin_failed" && actor.is_none() && !meta.to_string().contains('@')
    }));
    // Malformed bodies are the usual problems.
    app.call(ApiRequest::post("/api/v1/platform/signin").raw("application/json", "{"))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "invalid_json");
}

/// Audit M5: the shared budget counts failures only, so junk from one address can't lock
/// the owner out; failures from many addresses still hit the cap.
#[sqlx::test(migrations = "../../migrations")]
async fn sign_in_is_rate_limited_per_ip_and_overall(db: PgPool) {
    let mut app = spawn_owner_app(db).await;
    for _ in 0..5 {
        app.owner_signin(OWNER_EMAIL, "nope-nope-nope")
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    }
    let limited = app.owner_signin(OWNER_EMAIL, OWNER_PASSWORD).await;
    limited.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(limited.header("retry-after").is_some());

    // That address is blocked; the owner, elsewhere, signs in (again and again).
    let failures_key = server::rate_limit::key_for(
        &server::rate_limit::PLATFORM_SIGNIN_FAILURES,
        &app.state.config.console_key_prefix,
    );
    let mut get_failures = redis::cmd("GET");
    get_failures.arg(&failures_key);
    assert_eq!(
        redis_query::<Option<u64>>(&app, &get_failures).await,
        Some(5)
    );
    for _ in 0..3 {
        app.client_ip = other_ip();
        ok(&app.owner_signin(OWNER_EMAIL, OWNER_PASSWORD).await);
    }
    assert_eq!(
        redis_query::<Option<u64>>(&app, &get_failures).await,
        Some(5),
        "successes are free"
    );

    // 50 failures per hour overall, whatever the IP.
    let _: () = redis_query(
        &app,
        redis::cmd("SET")
            .arg(&failures_key)
            .arg(49)
            .arg("EX")
            .arg(3600),
    )
    .await;
    app.client_ip = other_ip();
    app.owner_signin("someone@demo.pk", OWNER_PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    assert_eq!(
        redis_query::<Option<u64>>(&app, &get_failures).await,
        Some(50)
    );
    app.client_ip = other_ip();
    let capped = app.owner_signin(OWNER_EMAIL, OWNER_PASSWORD).await;
    capped.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after: u64 = capped.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=3600).contains(&retry_after), "{retry_after}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn sign_in_fails_closed_without_redis(db: PgPool) {
    let mut config = common::owner_config();
    config.redis_url = secrecy::SecretString::from(common::DEAD_REDIS_URL);
    let redis = server::state::connect_redis(&config.redis_url).unwrap();
    let state = server::state::AppState::new(
        std::sync::Arc::new(config),
        db.clone(),
        redis,
        std::sync::Arc::new(integrations::InMemoryMailer::new()),
    )
    .unwrap();
    let router = server::router(&state).unwrap();
    let app = TestApp {
        router,
        state,
        mailer: integrations::InMemoryMailer::new(),
        db,
        client_ip: other_ip(),
    };
    app.owner_signin(OWNER_EMAIL, OWNER_PASSWORD)
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "service_unavailable");
}

#[sqlx::test(migrations = "../../migrations")]
async fn deployed_consoles_set_secure_cookies(db: PgPool) {
    let hashes =
        server::platform::cli::hash("owner@example.pk", "Chai-Paratha-Owner-2026").unwrap();
    let config = deployed_config(
        "staging",
        &[
            ("ALLOW_MOCK_PROVIDERS", "true"),
            ("APP_BASE_URL", "https://collabseal.example"),
            ("PLATFORM_ADMIN_EMAIL_HASH", &hashes.email_hash),
            ("PLATFORM_ADMIN_PASSWORD_HASH", &hashes.password_hash),
        ],
    );
    let app = spawn_app_with_config(db, config).await;
    let res = app
        .call(
            ApiRequest::post("/api/v1/platform/signin")
                .origin(Some("https://collabseal.example"))
                .json(&json!({"email": "owner@example.pk", "password": "Chai-Paratha-Owner-2026"})),
        )
        .await;
    ok(&res);
    let cookie = res.owner_set_cookie().unwrap();
    assert!(
        cookie.contains("; HttpOnly; Secure; SameSite=Strict"),
        "{cookie}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn console_posts_need_our_origin(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let body = json!({"email": OWNER_EMAIL, "password": OWNER_PASSWORD});
    app.call(
        ApiRequest::post("/api/v1/platform/signin")
            .origin(None)
            .json(&body),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    app.call(
        ApiRequest::post("/api/v1/platform/signin")
            .origin(Some("https://evil.example"))
            .json(&body),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    let token = app.owner().await;
    app.call(
        ApiRequest::post("/api/v1/platform/signout")
            .origin(None)
            .owner(&token),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    ok(&app.owner_get(&token, "/api/v1/platform/me").await);
}

#[sqlx::test(migrations = "../../migrations")]
async fn owner_and_user_sessions_never_mix(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let brand = app.signup("mix").await;
    let admin = app.admin().await;
    let owner = app.owner().await;

    // A user session (even an admin's) is not an owner session.
    for token in [&brand.token, &admin.token] {
        for uri in OWNER_ROUTES {
            app.call(ApiRequest::get(uri).cookie(token))
                .await
                .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
    }
    // An owner session is not a user session.
    app.call(ApiRequest::get("/api/v1/me").owner(&owner))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.call(ApiRequest::get("/api/v1/admin/stats").owner(&owner))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // The owner token in the user cookie slot doesn't work either, and vice versa.
    app.call(ApiRequest::get("/api/v1/me").cookie(&owner))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.call(ApiRequest::get("/api/v1/platform/me").owner(&brand.token))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // No cookie at all.
    for uri in OWNER_ROUTES {
        app.get(uri)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn signing_out_ends_the_owner_session(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let token = app.owner().await;
    let res = app
        .call(ApiRequest::post("/api/v1/platform/signout").owner(&token))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let cookie = res.owner_set_cookie().unwrap();
    assert!(
        cookie.starts_with("dp_owner=;") && cookie.contains("Max-Age=0"),
        "{cookie}"
    );
    app.owner_get(&token, "/api/v1/platform/me")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // Without a session it still just clears the cookie.
    let res = app.call(ApiRequest::post("/api/v1/platform/signout")).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
}

// ---------------------------------------------------------------- beacon

async fn beacon(app: &TestApp, content_type: &str, body: &str, agent: Option<&str>) -> StatusCode {
    let mut request = ApiRequest::post("/api/v1/t").raw(content_type, body);
    if let Some(agent) = agent {
        request = request.header("user-agent", agent);
    }
    app.call(request).await.status
}

async fn page_views(app: &TestApp) -> HashMap<String, i64> {
    let hour = OffsetDateTime::now_utc().unix_timestamp().div_euclid(3600);
    let mut cmd = redis::cmd("HGETALL");
    cmd.arg(app.state.analytics.keys().page_hour(hour));
    redis_query(app, &cmd).await
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_beacon_counts_page_views(db: PgPool) {
    let app = spawn_app(db).await;
    // sendBeacon posts text/plain; JSON works too.
    let body = r#"{"path":"/c/[username]/"}"#;
    assert_eq!(
        beacon(&app, "text/plain;charset=UTF-8", body, Some(BROWSER)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        beacon(&app, "application/json", body, Some(BROWSER)).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        beacon(&app, "application/json", r#"{"path":"/"}"#, Some(BROWSER)).await,
        StatusCode::NO_CONTENT
    );
    let views = page_views(&app).await;
    assert_eq!(views.get("/c/[username]"), Some(&2), "{views:?}");
    assert_eq!(views.get("/"), Some(&1));

    // One visitor (same IP + user agent) today; the HyperLogLog holds no raw IP.
    let today = domain::calendar::karachi_date(OffsetDateTime::now_utc());
    let keys = app.state.analytics.keys();
    let mut cmd = redis::cmd("PFCOUNT");
    cmd.arg(keys.visitors_day(today));
    assert_eq!(redis_query::<i64>(&app, &cmd).await, 1);
    let mut cmd = redis::cmd("GET");
    cmd.arg(keys.visitors_day(today));
    let raw: Vec<u8> = redis_query(&app, &cmd).await;
    let ip = app.client_ip.to_string();
    assert!(!String::from_utf8_lossy(&raw).contains(&ip));
    assert!(views.keys().all(|path| !path.contains(&ip)));
    assert_eq!(
        app.state
            .analytics
            .beacon
            .accepted
            .load(std::sync::atomic::Ordering::Relaxed),
        3
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_beacon_drops_bad_paths_bots_and_prefetches(db: PgPool) {
    let app = spawn_app(db).await;
    for body in [
        r#"{"path":"brand"}"#,
        r#"{"path":"/brand?ref=x"}"#,
        r#"{"path":"/brand#top"}"#,
        r#"{"path":5}"#,
        "not json",
        "",
    ] {
        assert_eq!(
            beacon(&app, "text/plain", body, Some(BROWSER)).await,
            StatusCode::NO_CONTENT,
            "{body}"
        );
    }
    let long = format!(r#"{{"path":"/{}"}}"#, "a".repeat(250));
    assert_eq!(
        beacon(&app, "text/plain", &long, Some(BROWSER)).await,
        StatusCode::NO_CONTENT
    );
    let body = r#"{"path":"/brand"}"#;
    assert_eq!(
        beacon(
            &app,
            "text/plain",
            body,
            Some("Googlebot/2.1 (+http://www.google.com/bot.html)")
        )
        .await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        beacon(&app, "text/plain", body, None).await,
        StatusCode::NO_CONTENT
    );
    let prefetch = app
        .call(
            ApiRequest::post("/api/v1/t")
                .raw("text/plain", body)
                .header("user-agent", BROWSER)
                .header("sec-purpose", "prefetch"),
        )
        .await;
    assert_eq!(prefetch.status, StatusCode::NO_CONTENT);
    assert!(page_views(&app).await.is_empty());
    let stats = &app.state.analytics.beacon;
    let load = |c: &std::sync::atomic::AtomicU64| c.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(load(&stats.invalid), 7);
    assert_eq!(load(&stats.bot), 2);
    assert_eq!(load(&stats.prefetch), 1);
    assert_eq!(load(&stats.accepted), 0);

    // The CSRF origin check applies (same-origin beacons send Origin).
    let res = app
        .call(
            ApiRequest::post("/api/v1/t")
                .origin(None)
                .raw("text/plain", body)
                .header("user-agent", BROWSER),
        )
        .await;
    res.assert_problem(StatusCode::FORBIDDEN, "bad_origin");
}

/// Audit H2: only the website's route patterns are counted, and an hour bucket never
/// grows past 100 distinct paths.
#[sqlx::test(migrations = "../../migrations")]
async fn the_beacon_only_counts_known_pages(db: PgPool) {
    let app = spawn_app(db).await;
    for path in [
        "/brand/deals/0193f1c2",
        "/c/ayesha.eats",
        "/wp-login.php",
        "/owner",
        "/brand/deals/[id]/../../x",
    ] {
        let body = json!({"path": path}).to_string();
        assert_eq!(
            beacon(&app, "text/plain", &body, Some(BROWSER)).await,
            StatusCode::NO_CONTENT,
            "{path}"
        );
    }
    assert!(page_views(&app).await.is_empty());
    let stats = &app.state.analytics.beacon;
    let load = |c: &std::sync::atomic::AtomicU64| c.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(load(&stats.invalid), 5);

    // A full bucket takes no new path, but keeps counting the ones it has.
    let hour = OffsetDateTime::now_utc().unix_timestamp().div_euclid(3600);
    let key = app.state.analytics.keys().page_hour(hour);
    let mut fill = redis::cmd("HSET");
    fill.arg(&key);
    for i in 0..99 {
        fill.arg(format!("/seeded/{i}")).arg(1);
    }
    fill.arg("/brand").arg(1);
    let _: i64 = redis_query(&app, &fill).await;
    for path in ["/brand", "/creator"] {
        let body = json!({"path": path}).to_string();
        beacon(&app, "text/plain", &body, Some(BROWSER)).await;
    }
    let views = page_views(&app).await;
    assert_eq!(views.len(), 100);
    assert_eq!(views.get("/brand"), Some(&2));
    assert_eq!(views.get("/creator"), None);
    assert_eq!(load(&stats.invalid), 6);
    assert_eq!(load(&stats.accepted), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_beacon_drops_views_over_the_rate_limit(db: PgPool) {
    let app = spawn_app(db).await;
    for _ in 0..65 {
        assert_eq!(
            beacon(&app, "text/plain", r#"{"path":"/brand"}"#, Some(BROWSER)).await,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(page_views(&app).await.get("/brand"), Some(&60));
    let limited = app
        .state
        .analytics
        .beacon
        .rate_limited
        .load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(limited, 5);
}

// ---------------------------------------------------------------- flush and rollup

#[sqlx::test(migrations = "../../migrations")]
async fn the_flush_writes_counters_and_active_users_in_one_go(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("flush").await;
    ok(&app.me(&brand.token).await);
    ok(&app.me(&brand.token).await);
    app.get("/api/v1/nope").await;
    app.get("/health/live").await; // not counted
    beacon(&app, "text/plain", r#"{"path":"/"}"#, Some(BROWSER)).await; // not counted

    let report = app.state.analytics.flush(&app.state.redis).await;
    assert!(report.ok);
    assert_eq!(report.users, 1);
    assert!(report.cells >= 3, "{report:?}");

    let keys = app.state.analytics.keys();
    let mut cmd = redis::cmd("SMEMBERS");
    cmd.arg(keys.api_index());
    let labels: Vec<String> = redis_query(&app, &cmd).await;
    assert!(!labels.is_empty());
    let mut cells: HashMap<(String, u8), Cell> = HashMap::new();
    for label in &labels {
        let minute = server::analytics::parse_minute_label(label).unwrap();
        let mut cmd = redis::cmd("HGETALL");
        cmd.arg(keys.api_minute(minute));
        let hash: HashMap<String, i64> = redis_query(&app, &cmd).await;
        for (key, cell) in counters::decode_hash(&hash) {
            cells.entry(key).or_default().add(&cell);
        }
        let mut ttl = redis::cmd("TTL");
        ttl.arg(keys.api_minute(minute));
        let ttl: i64 = redis_query(&app, &ttl).await;
        assert!(ttl > 47 * 3600 && ttl <= 48 * 3600, "{ttl}");
    }
    assert_eq!(cells[&("/api/v1/me".to_owned(), 2)].count, 2);
    assert_eq!(cells[&("/api/v1/auth/brand/signup".to_owned(), 2)].count, 1);
    assert_eq!(cells[&("unmatched".to_owned(), 4)].count, 1);
    assert!(
        cells
            .keys()
            .all(|(route, _)| !route.starts_with("/health") && route != "/api/v1/t")
    );

    let today = domain::calendar::karachi_date(OffsetDateTime::now_utc());
    let mut cmd = redis::cmd("PFCOUNT");
    cmd.arg(keys.dau_day(today));
    assert_eq!(redis_query::<i64>(&app, &cmd).await, 1);

    // Nothing new: an empty flush.
    let again = app.state.analytics.flush(&app.state.redis).await;
    assert!(again.ok);
    assert_eq!(again.cells, 0);
}

/// Writes an API minute hash `minutes_ago` minutes back, as the flusher would.
async fn seed_api_minute(
    app: &TestApp,
    minutes_ago: i64,
    route: &str,
    statuses: &[(u16, u64)],
) -> i64 {
    let minute = OffsetDateTime::now_utc().unix_timestamp().div_euclid(60) - minutes_ago;
    let keys = app.state.analytics.keys();
    let mut pipe = redis::pipe();
    for (status, latency) in statuses {
        let mut cell = Cell::default();
        cell.record(*latency, *status == 429);
        let class = counters::status_class(*status);
        for (field, value) in counters::encode_fields(route, class, &cell) {
            pipe.cmd("HINCRBY")
                .arg(keys.api_minute(minute))
                .arg(field)
                .arg(value)
                .ignore();
        }
    }
    pipe.cmd("SADD")
        .arg(keys.api_index())
        .arg(minute_label(minute))
        .ignore();
    let mut conn = app.state.redis.clone();
    pipe.query_async::<()>(&mut conn).await.expect("redis");
    minute
}

/// Writes page views and visitors for the hour `hours_ago` hours back.
async fn seed_page_hour(
    app: &TestApp,
    hours_ago: i64,
    views: &[(&str, i64)],
    visitors: &[&str],
) -> i64 {
    let hour = OffsetDateTime::now_utc().unix_timestamp().div_euclid(3600) - hours_ago;
    let keys = app.state.analytics.keys();
    let mut pipe = redis::pipe();
    for (path, count) in views {
        pipe.cmd("HINCRBY")
            .arg(keys.page_hour(hour))
            .arg(*path)
            .arg(*count)
            .ignore();
    }
    if !visitors.is_empty() {
        pipe.cmd("PFADD")
            .arg(keys.visitors_hour(hour))
            .arg(visitors)
            .ignore();
    }
    let mut conn = app.state.redis.clone();
    pipe.query_async::<()>(&mut conn).await.expect("redis");
    hour
}

async fn api_rows(app: &TestApp) -> Vec<(String, i16, i64, i64, Vec<i64>)> {
    sqlx::query_as(
        "SELECT key, status_class, count, rate_limited, latency_buckets FROM traffic_hourly WHERE kind = 'api' ORDER BY key, status_class",
    )
    .fetch_all(&app.db)
    .await
    .expect("traffic rows")
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_rollup_moves_finished_buckets_once(db: PgPool) {
    let app = spawn_app(db).await;
    let keys = app.state.analytics.keys();
    let old = seed_api_minute(&app, 10, "/api/v1/me", &[(200, 20), (200, 300), (429, 1)]).await;
    let older = seed_api_minute(&app, 11, "/api/v1/me", &[(500, 3000)]).await;
    // Too fresh: the flusher may still add to it.
    let fresh = seed_api_minute(&app, 1, "/api/v1/me", &[(200, 5)]).await;
    let hour = seed_page_hour(&app, 2, &[("/brand", 3), ("/", 2)], &["v1", "v2"]).await;
    let current = seed_page_hour(&app, 0, &[("/brand", 7)], &["v3"]).await;
    let today = domain::calendar::karachi_date(OffsetDateTime::now_utc());
    let mut pfadd = redis::cmd("PFADD");
    pfadd
        .arg(keys.visitors_day(today))
        .arg(&["v1", "v2", "v3"][..]);
    redis_query::<i64>(&app, &pfadd).await;
    let mut pfadd = redis::cmd("PFADD");
    pfadd.arg(keys.dau_day(today)).arg(&["u1", "u2"][..]);
    redis_query::<i64>(&app, &pfadd).await;

    let report = jobs::run(&app.state, Job::TrafficRollup).await.unwrap();
    assert!(report.ran);
    assert!(
        report.note.as_deref().unwrap().contains("api: 2 minutes"),
        "{report:?}"
    );

    let rows = api_rows(&app).await;
    let same_hour = old.div_euclid(60) == older.div_euclid(60);
    let ok_row = rows
        .iter()
        .find(|r| r.0 == "/api/v1/me" && r.1 == 2)
        .unwrap();
    assert_eq!(ok_row.2, 2, "the fresh minute is not rolled up yet");
    assert_eq!(ok_row.4, vec![1, 0, 0, 1, 0, 0, 0]);
    let limited = rows.iter().find(|r| r.1 == 4).unwrap();
    assert_eq!((limited.2, limited.3), (1, 1));
    assert_eq!(rows.iter().find(|r| r.1 == 5).unwrap().4[6], 1);
    if same_hour {
        assert_eq!(rows.len(), 3);
    }

    let pages: Vec<(String, i64)> = sqlx::query_as(
        "SELECT key, count FROM traffic_hourly WHERE kind = 'page' AND hour = $1 ORDER BY key",
    )
    .bind(server::analytics::hour_start(hour))
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(pages, vec![("/".to_owned(), 2), ("/brand".to_owned(), 3)]);
    let current_rows: i64 =
        sqlx::query_scalar("SELECT count(*) FROM traffic_hourly WHERE kind = 'page' AND hour = $1")
            .bind(server::analytics::hour_start(current))
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(current_rows, 0, "the current hour stays in Redis");
    let visitors: i64 = sqlx::query_scalar(
        "SELECT count FROM traffic_hourly WHERE kind = 'visitors' AND hour = $1",
    )
    .bind(server::analytics::hour_start(hour))
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(visitors, 2);
    let daily: HashMap<String, i64> =
        sqlx::query_as::<_, (String, i64)>("SELECT kind, count FROM traffic_daily WHERE day = $1")
            .bind(today)
            .fetch_all(&app.db)
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(daily["visitors"], 3);
    assert_eq!(daily["dau"], 2);
    assert!(daily.contains_key("page_views"));

    // Markers and index.
    let mut cmd = redis::cmd("EXISTS");
    cmd.arg(keys.api_done(old));
    assert!(redis_query::<bool>(&app, &cmd).await);
    let mut cmd = redis::cmd("SMEMBERS");
    cmd.arg(keys.api_index());
    let left: Vec<String> = redis_query(&app, &cmd).await;
    assert_eq!(left, vec![minute_label(fresh)]);

    // A rerun adds nothing (also via the dev endpoint).
    let res = app
        .call(ApiRequest::post("/api/v1/dev/jobs/traffic_rollup/run"))
        .await;
    assert_eq!(ok(&res)["ran"], true);
    assert_eq!(api_rows(&app).await, rows);
    let pages_again: i64 =
        sqlx::query_scalar("SELECT sum(count)::bigint FROM traffic_hourly WHERE kind = 'page'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(pages_again, 5);
    // Even if the index lists a rolled-up minute again.
    let mut cmd = redis::cmd("SADD");
    cmd.arg(keys.api_index()).arg(minute_label(old));
    redis_query::<i64>(&app, &cmd).await;
    jobs::run(&app.state, Job::TrafficRollup).await.unwrap();
    assert_eq!(api_rows(&app).await, rows);
}

#[sqlx::test(migrations = "../../migrations")]
async fn retention_deletes_old_rows(db: PgPool) {
    let app = spawn_app(db).await;
    for (id, days) in [(Uuid::now_v7(), 8), (Uuid::now_v7(), 1)] {
        sqlx::query("INSERT INTO app_logs (id, at, level, target, message) VALUES ($1, now() - make_interval(days => $2), 'warn', 't', 'm')")
            .bind(id)
            .bind(days)
            .execute(&app.db)
            .await
            .unwrap();
    }
    for days in [31, 2] {
        sqlx::query("INSERT INTO job_runs (id, job, started_at, finished_at, ok) VALUES ($1, 'expire_offers', now() - make_interval(days => $2), now() - make_interval(days => $2), true)")
            .bind(Uuid::now_v7())
            .bind(days)
            .execute(&app.db)
            .await
            .unwrap();
    }
    for months in [14, 1] {
        sqlx::query("INSERT INTO traffic_hourly (hour, kind, key, count) VALUES (date_trunc('hour', now() - make_interval(months => $1)), 'page', '/', 1)")
            .bind(months)
            .execute(&app.db)
            .await
            .unwrap();
    }
    // Unsigned payment posts (metadata only) go after 30 days; signed ones stay.
    for (days, signed) in [(31, false), (2, false), (31, true)] {
        sqlx::query(
            "INSERT INTO payment_events (id, provider, payload, signature_ok, reason, received_at) \
             VALUES ($1, 'jazzcash', CASE WHEN $3 THEN '{}'::jsonb END, $3, \
                     CASE WHEN NOT $3 THEN 'invalid signature' END, now() - make_interval(days => $2))",
        )
        .bind(Uuid::now_v7())
        .bind(days)
        .bind(signed)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let report = jobs::run(&app.state, Job::Retention).await.unwrap();
    assert!(report.ran);
    assert_eq!(report.processed, 4, "{report:?}");
    assert_eq!(app.count("SELECT count(*) FROM app_logs").await, 1);
    assert_eq!(app.count("SELECT count(*) FROM traffic_hourly").await, 1);
    assert_eq!(
        app.count("SELECT count(*) FROM payment_events WHERE NOT signature_ok")
            .await,
        1
    );
    assert_eq!(
        app.count("SELECT count(*) FROM payment_events WHERE signature_ok")
            .await,
        1
    );
    // The retention run itself was recorded.
    assert_eq!(
        app.count("SELECT count(*) FROM job_runs WHERE job = 'expire_offers'")
            .await,
        1
    );
    assert_eq!(
        app.count("SELECT count(*) FROM job_runs WHERE job = 'retention' AND ok")
            .await,
        1
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn job_runs_are_recorded(db: PgPool) {
    let app = spawn_app(db).await;
    let report = jobs::run(&app.state, Job::ExpireOffers).await.unwrap();
    assert!(report.ran);
    let (job, ok, finished, recorded): (String, Option<bool>, bool, Option<Value>) =
        sqlx::query_as("SELECT job, ok, finished_at IS NOT NULL, report FROM job_runs")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(job, "expire_offers");
    assert_eq!(ok, Some(true));
    assert!(finished);
    assert_eq!(recorded.unwrap()["job"], "expire_offers");

    // A skipped run (lock held elsewhere) is not a run.
    let mut other = app.db.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(Job::ExpireOffers.lock_key())
        .execute(&mut *other)
        .await
        .unwrap();
    assert!(!jobs::run(&app.state, Job::ExpireOffers).await.unwrap().ran);
    assert_eq!(app.count("SELECT count(*) FROM job_runs").await, 1);
}

// ---------------------------------------------------------------- logs

fn capture(f: impl FnOnce()) -> (Vec<LogEntry>, tokio::sync::mpsc::Receiver<LogEntry>) {
    let (layer, receiver, _) = CaptureLayer::new(64);
    tracing::subscriber::with_default(tracing_subscriber::registry().with(layer), f);
    (Vec::new(), receiver)
}

#[sqlx::test(migrations = "../../migrations")]
async fn captured_logs_are_stored_and_listed(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let (_, mut receiver) = capture(|| {
        let span = tracing::info_span!("http_request", method = %"GET", route = "/api/v1/deals", request_id = "req-123");
        let _entered = span.enter();
        tracing::warn!(
            deal_id = 9,
            session_token = "secret-value",
            "slow 100% query"
        );
        tracing::error!(error = "boom", "request failed");
    });
    let stats = server::logs::CaptureStats::default();
    let written = server::logs::drain_and_write(&app.db, &mut receiver, &stats).await;
    assert_eq!(written, 2);

    let owner = app.owner().await;
    let all = ok(&app.owner_get(&owner, "/api/v1/platform/logs").await);
    let items = all["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["level"], "error", "newest first");
    let warn = &items[1];
    assert_eq!(warn["message"], "slow 100% query");
    assert_eq!(warn["request_id"], "req-123");
    assert_eq!(warn["fields"]["deal_id"], 9);
    assert_eq!(warn["fields"]["session_token"], "[redacted]");
    assert_eq!(warn["fields"]["route"], "/api/v1/deals");
    assert_eq!(all["next_before"], Value::Null);

    let errors = ok(&app
        .owner_get(&owner, "/api/v1/platform/logs?level=error")
        .await);
    assert_eq!(errors["items"].as_array().unwrap().len(), 1);
    // `%` is matched literally.
    let found = ok(&app
        .owner_get(&owner, "/api/v1/platform/logs?q=100%25")
        .await);
    assert_eq!(found["items"].as_array().unwrap().len(), 1);
    let none = ok(&app
        .owner_get(&owner, "/api/v1/platform/logs?q=10_%25")
        .await);
    assert!(none["items"].as_array().unwrap().is_empty());
    // Cursor.
    let page = ok(&app.owner_get(&owner, "/api/v1/platform/logs?limit=1").await);
    let next = page["next_before"].as_str().unwrap().to_owned();
    let rest = ok(&app
        .owner_get(
            &owner,
            &format!("/api/v1/platform/logs?limit=1&before={next}"),
        )
        .await);
    assert_eq!(rest["items"][0]["level"], "warn");
    for bad in ["level=info", "limit=0", "limit=201", "before=nope"] {
        app.owner_get(&owner, &format!("/api/v1/platform/logs?{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
}

// ---------------------------------------------------------------- dashboard

/// Two brands, two creators, deals, a paid and a failed order, an active pass.
async fn fixture(app: &TestApp) -> (common::SignedIn, common::Creator) {
    let brand = app.campaign_brand("fixture", 5).await;
    let other = app.verified_brand("fixture2").await;
    let creator = app.onboarded_creator(0).await;
    let creator2 = app.onboarded_creator(1).await;
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Accepted,
    )
    .await;
    app.offer(&brand.token, &creator2.username).await;
    let (paid, _) = app.start_checkout(&other.token, "spark_5").await;
    assert_eq!(
        app.mock_complete(paid, "paid", &[]).await.status,
        StatusCode::SEE_OTHER
    );
    let (failed, _) = app.start_checkout(&other.token, "spark_5").await;
    assert_eq!(
        app.mock_complete(failed, "failed", &[]).await.status,
        StatusCode::SEE_OTHER
    );
    (brand, creator)
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_overview_adds_up_and_is_cached(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let (brand, _) = fixture(&app).await;
    ok(&app.me(&brand.token).await);
    app.state.analytics.flush(&app.state.redis).await;
    let owner = app.owner().await;

    let res = app.owner_get(&owner, "/api/v1/platform/overview").await;
    assert_eq!(res.header("x-cache"), Some("miss"));
    assert_eq!(res.header("cache-control"), Some("no-store"));
    let body = ok(&res);
    assert_eq!(body["users"]["total"], 4);
    assert_eq!(body["users"]["brands"], 2);
    assert_eq!(body["users"]["creators"], 2);
    assert_eq!(body["users"]["new_today"], 4);
    assert_eq!(body["users"]["series"].as_array().unwrap().len(), 7);
    assert_eq!(body["users"]["series"][6]["count"], 4);
    let paid: i64 = app
        .count("SELECT COALESCE(sum(amount_paisa), 0)::bigint FROM orders WHERE status = 'paid'")
        .await;
    assert!(paid > 0);
    assert_eq!(body["revenue"]["all_time_paisa"], paid);
    assert_eq!(body["revenue"]["today_paisa"], paid);
    assert_eq!(body["revenue"]["paid_orders"], 1);
    assert_eq!(body["revenue"]["series"][6]["revenue_paisa"], paid);
    assert_eq!(body["revenue"]["series"][0]["revenue_paisa"], 0);
    assert_eq!(body["offers"]["sent_today"], 2);
    assert_eq!(body["offers"]["accepted_30d"], 1);
    assert_eq!(body["offers"]["decided_30d"], 1);
    assert_eq!(body["offers"]["accept_rate_30d"], 1.0);
    assert_eq!(body["deals"]["total"], 2);
    assert_eq!(body["deals"]["by_status"]["offered"], 1);
    assert_eq!(body["deals"]["by_status"]["accepted"], 1);
    // 5 granted + 5 bought; 2 offers held.
    assert_eq!(body["sparks"]["issued_30d"], 10);
    assert_eq!(body["sparks"]["spent_30d"], 2);
    assert!(body["active_users"]["today"].as_i64().unwrap() >= 1);
    assert!(body["api_health"]["requests"].as_i64().unwrap() > 0);
    assert_eq!(body["api_health"]["live"], true);

    // Within 60 s the cached copy is served, even after changes.
    app.signup("later").await;
    let cached = app.owner_get(&owner, "/api/v1/platform/overview").await;
    assert_eq!(cached.header("x-cache"), Some("hit"));
    assert_eq!(ok(&cached)["users"]["total"], 4);
}

#[sqlx::test(migrations = "../../migrations")]
async fn money_users_and_activity_on_a_fixture(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let (brand, creator) = fixture(&app).await;
    let owner = app.owner().await;

    let money = ok(&app
        .owner_get(&owner, "/api/v1/platform/money?range=7d")
        .await);
    assert_eq!(money["range"], "7d");
    let daily = money["daily"].as_array().unwrap();
    assert_eq!(daily.len(), 7);
    let paid: i64 = app
        .count("SELECT amount_paisa FROM orders WHERE status = 'paid'")
        .await;
    assert_eq!(daily[6]["revenue_paisa"], paid);
    assert_eq!(money["revenue_paisa"], paid);
    assert_eq!(money["by_product"][0]["key"], "spark_5");
    assert_eq!(money["by_method"][0]["key"], "jazzcash");
    assert_eq!(money["orders"]["paid"], 1);
    assert_eq!(money["orders"]["failed"], 1);
    assert_eq!(money["orders"]["failed_rate"], 0.5);
    assert_eq!(money["latest_paid"].as_array().unwrap().len(), 1);
    assert_eq!(money["latest_paid"][0]["amount_paisa"], paid);
    assert_eq!(money["active_passes"]["brand_pass"], 1);
    assert_eq!(money["active_passes"]["creator_pass"], 0);
    let default = ok(&app.owner_get(&owner, "/api/v1/platform/money").await);
    assert_eq!(default["daily"].as_array().unwrap().len(), 30);

    let users = ok(&app
        .owner_get(&owner, "/api/v1/platform/users?range=30d")
        .await);
    assert_eq!(users["daily"].as_array().unwrap().len(), 30);
    assert_eq!(users["daily"][29]["brands"], 2);
    assert_eq!(users["daily"][29]["creators"], 2);
    assert_eq!(users["totals"]["total"], 4);
    assert_eq!(users["totals"]["live_accounts"], 4);
    let latest = users["latest"].as_array().unwrap();
    assert_eq!(latest.len(), 4);
    assert!(
        latest
            .iter()
            .any(|u| u["username"] == creator.username.as_str())
    );

    for bad in ["range=1y", "range=24h"] {
        app.owner_get(&owner, &format!("/api/v1/platform/users?{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }

    let activity = ok(&app.owner_get(&owner, "/api/v1/platform/activity").await);
    let items = activity["items"].as_array().unwrap();
    let kinds: Vec<&str> = items.iter().filter_map(|i| i["kind"].as_str()).collect();
    for kind in ["audit", "signup", "offer", "deal", "payment"] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    let times: Vec<OffsetDateTime> = items.iter().map(|i| at(&i["at"])).collect();
    let mut sorted = times.clone();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(times, sorted, "newest first");
    assert!(items.iter().any(|i| {
        i["kind"] == "offer"
            && i["summary"]
                .as_str()
                .unwrap()
                .contains(&format!("@{}", creator.username))
    }));
    assert!(items.iter().any(|i| {
        i["kind"] == "audit"
            && i["summary"]
                .as_str()
                .unwrap()
                .starts_with("platform.signin")
    }));
    let _ = brand;

    let offers = ok(&app
        .owner_get(&owner, "/api/v1/platform/activity?kind=offer")
        .await);
    assert_eq!(offers["items"].as_array().unwrap().len(), 2);
    let page = ok(&app
        .owner_get(&owner, "/api/v1/platform/activity?limit=2")
        .await);
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let next = page["next_before"].as_str().unwrap();
    let cursor = at(&page["next_before"]);
    let older = ok(&app
        .owner_get(
            &owner,
            &format!(
                "/api/v1/platform/activity?limit=100&before={}",
                next.replace('+', "%2B")
            ),
        )
        .await);
    assert!(
        older["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| at(&i["at"]) < cursor)
    );
    for bad in ["kind=nope", "limit=101", "before=yesterday"] {
        app.owner_get(&owner, &format!("/api/v1/platform/activity?{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn traffic_combines_rollups_with_live_counters(db: PgPool) {
    let app = spawn_owner_app(db).await;
    // Rolled up: an old minute and an old page hour.
    seed_api_minute(&app, 10, "/api/v1/deals", &[(200, 40), (500, 900)]).await;
    seed_page_hour(&app, 3, &[("/brand", 4)], &["a", "b"]).await;
    jobs::run(&app.state, Job::TrafficRollup).await.unwrap();
    // Live: a fresh minute, the current hour's page views.
    seed_api_minute(&app, 1, "/api/v1/deals", &[(404, 10), (429, 1)]).await;
    beacon(&app, "text/plain", r#"{"path":"/brand"}"#, Some(BROWSER)).await;
    beacon(&app, "text/plain", r#"{"path":"/"}"#, Some(BROWSER)).await;

    let owner = app.owner().await;
    let res = app
        .owner_get(
            &owner,
            "/api/v1/platform/traffic?range=24h&granularity=hour",
        )
        .await;
    let body = ok(&res);
    assert_eq!(body["granularity"], "hour");
    assert_eq!(body["live"], true);
    assert_eq!(body["page_views"].as_array().unwrap().len(), 24);
    assert_eq!(body["page_views_total"], 6);
    assert_eq!(body["top_pages"][0]["path"], "/brand");
    assert_eq!(body["top_pages"][0]["views"], 5);
    let deals = body["top_endpoints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["route"] == "/api/v1/deals")
        .unwrap()
        .clone();
    assert_eq!(deals["requests"], 4);
    assert_eq!(deals["server_errors"], 1);
    assert_eq!(deals["client_errors"], 2);
    assert_eq!(deals["rate_limited"], 1);
    assert_eq!(deals["error_rate"], 0.75);
    assert_eq!(body["api_totals"]["error_rate_5xx"], 0.25);
    assert_eq!(body["api_totals"]["p95_ms"], 1000);
    let api_requests: i64 = body["api"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["requests"].as_i64().unwrap())
        .sum();
    assert_eq!(api_requests, 4);
    let visitors: i64 = body["visitors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["count"].as_i64().unwrap())
        .sum();
    assert_eq!(visitors, 3, "2 in the rolled-up hour, 1 now");

    let daily = ok(&app
        .owner_get(&owner, "/api/v1/platform/traffic?range=30d")
        .await);
    assert_eq!(daily["granularity"], "day");
    assert_eq!(daily["page_views"].as_array().unwrap().len(), 30);
    assert_eq!(daily["page_views_total"], 6);
    ok(&app
        .owner_get(&owner, "/api/v1/platform/traffic?range=7d&granularity=day")
        .await);
    for bad in ["range=1d", "granularity=minute"] {
        app.owner_get(&owner, &format!("/api/v1/platform/traffic?{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let again = app
        .owner_get(
            &owner,
            "/api/v1/platform/traffic?range=24h&granularity=hour",
        )
        .await;
    assert_eq!(again.header("x-cache"), Some("hit"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_system_page_reports_health_and_jobs(db: PgPool) {
    let app = spawn_owner_app(db).await;
    jobs::run(&app.state, Job::ExpireOffers).await.unwrap();
    let owner = app.owner().await;
    let res = app.owner_get(&owner, "/api/v1/platform/system").await;
    let body = ok(&res);
    assert_eq!(body["app_env"], "test");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(body["database"]["ok"], true);
    assert_eq!(body["redis"]["ok"], true);
    assert_eq!(body["providers"]["instagram"], "mock");
    assert_eq!(body["providers"]["payments"], "mock");
    let jobs = body["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), Job::ALL.len());
    let expire = jobs.iter().find(|j| j["job"] == "expire_offers").unwrap();
    assert_eq!(expire["last_ok"], true);
    assert_eq!(expire["runs_24h"], 1);
    assert_eq!(expire["interval_secs"], 60);
    let rollup = jobs.iter().find(|j| j["job"] == "traffic_rollup").unwrap();
    assert_eq!(rollup["last_started_at"], Value::Null);
    assert!(body["analytics"]["beacons"]["dropped"].is_u64());
    assert!(body["logs"]["warn_24h"].is_i64());
    assert_eq!(
        app.owner_get(&owner, "/api/v1/platform/system")
            .await
            .header("x-cache"),
        Some("hit")
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_broken_cache_still_answers(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    // Something that isn't JSON under the cache key is just served as-is; a missing
    // key is computed. Here: delete-and-compute works twice in a row.
    let keys = app.state.analytics.keys();
    let mut del = redis::cmd("DEL");
    del.arg(keys.cache("users:30d"));
    redis_query::<i64>(&app, &del).await;
    let first = app.owner_get(&owner, "/api/v1/platform/users").await;
    assert_eq!(first.header("x-cache"), Some("miss"));
    assert_eq!(first.header("content-type"), Some("application/json"));
    let second = app.owner_get(&owner, "/api/v1/platform/users").await;
    assert_eq!(second.header("x-cache"), Some("hit"));
    assert_eq!(first.body, second.body);
    assert_ne!(first.header("content-type"), Some(PROBLEM_JSON));
}
