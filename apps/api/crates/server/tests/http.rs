//! End-to-end tests of the HTTP API against the real router.

mod common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::{APP_ORIGIN, DEAD_REDIS_URL, spawn_app, spawn_app_with};
use integrations::{InMemoryMailer, OutgoingEmail};
use serde_json::json;
use sqlx::PgPool;

const PROBLEM_JSON: &str = "application/problem+json";

// ---------------------------------------------------------------- health / meta

#[sqlx::test(migrations = "../../migrations")]
async fn health_live_is_ok(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/health/live").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json(), json!({"status": "ok"}));
}

#[sqlx::test(migrations = "../../migrations")]
async fn health_ready_checks_dependencies(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/health/ready").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        res.json(),
        json!({"status": "ok", "checks": {"postgres": "ok", "redis": "ok"}})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn health_ready_reports_failing_dependency(db: PgPool) {
    let app = spawn_app_with(db, DEAD_REDIS_URL, InMemoryMailer::new()).await;
    let res = app.get("/health/ready").await;
    assert_eq!(res.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        res.json(),
        json!({"status": "error", "checks": {"postgres": "ok", "redis": "error"}})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn meta_reports_service_info(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/v1/meta").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        res.json(),
        json!({"name": "dealpakki-api", "version": env!("CARGO_PKG_VERSION"), "env": "test"})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn openapi_document_is_served(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/docs/openapi.json").await;
    assert_eq!(res.status, StatusCode::OK);
    let doc = res.json();
    assert!(doc["openapi"].as_str().unwrap().starts_with("3."));
    for path in [
        "/health/live",
        "/health/ready",
        "/api/v1/meta",
        "/api/v1/waitlist",
    ] {
        assert!(doc["paths"].get(path).is_some(), "missing {path}");
    }
    // The interactive UI is development-only.
    assert_eq!(app.get("/api/docs").await.status, StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------- waitlist

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_creator_signup_is_stored_and_confirmed(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .join_waitlist(json!({
            "email": "  Sana.Khan@Example.com ",
            "role": "creator",
            "instagram_handle": "@Sana.Styles",
            "city": " Lahore "
        }))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(res.json(), json!({"ok": true}));

    let row: (
        uuid::Uuid,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    ) = sqlx::query_as(
        "SELECT id, email::text, role, instagram_handle, brand_name, city FROM waitlist_entries",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(row.0.get_version_num(), 7, "ids are UUIDv7");
    assert_eq!(row.1, "sana.khan@example.com");
    assert_eq!(row.2, "creator");
    assert_eq!(row.3.as_deref(), Some("sana.styles"));
    assert_eq!(row.4, None);
    assert_eq!(row.5.as_deref(), Some("Lahore"));

    app.settle().await;
    let sent = app.mailer.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to.as_str(), "sana.khan@example.com");
    assert!(sent[0].subject.contains("waitlist"));
    assert!(sent[0].text_body.contains("@sana.styles"));
    assert!(sent[0].text_body.contains("Assalam-o-Alaikum"));
    assert!(sent[0].html_body.is_some());
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_brand_signup_is_stored(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .join_waitlist(json!({"email": "team@chai.pk", "role": "brand", "brand_name": "Chai Co."}))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    let brand: Option<String> = sqlx::query_scalar("SELECT brand_name FROM waitlist_entries")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(brand.as_deref(), Some("Chai Co."));
    app.settle().await;
    assert_eq!(app.mailer.sent().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_duplicate_email_is_accepted_silently(db: PgPool) {
    let app = spawn_app(db).await;
    let first = app
        .join_waitlist(
            json!({"email": "ali@example.com", "role": "creator", "instagram_handle": "ali"}),
        )
        .await;
    assert_eq!(first.status, StatusCode::ACCEPTED);

    // Same address, different case and role: same response, nothing changes.
    let second = app
        .join_waitlist(
            json!({"email": "ALI@Example.com", "role": "brand", "brand_name": "Ali Brand"}),
        )
        .await;
    assert_eq!(second.status, StatusCode::ACCEPTED);
    assert_eq!(second.body, first.body);

    assert_eq!(app.waitlist_count().await, 1);
    let role: String = sqlx::query_scalar("SELECT role FROM waitlist_entries")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(role, "creator");

    app.settle().await;
    assert_eq!(app.mailer.sent().len(), 1, "no second confirmation email");
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_validation_errors_are_problem_json(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .join_waitlist(json!({"email": "not-an-email", "role": "creator", "city": "x".repeat(61)}))
        .await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));

    let body = res.json();
    assert_eq!(body["type"], "about:blank");
    assert_eq!(body["status"], 422);
    assert_eq!(body["code"], "validation_failed");
    assert!(body["title"].is_string());
    assert!(body["detail"].is_string());
    let mut fields: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            assert!(e["message"].is_string());
            e["field"].as_str().unwrap()
        })
        .collect();
    fields.sort_unstable();
    assert_eq!(fields, ["city", "email", "instagram_handle"]);

    assert_eq!(app.waitlist_count().await, 0);
    app.settle().await;
    assert_eq!(app.mailer.sent(), Vec::<OutgoingEmail>::new());
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_rejects_unknown_roles_and_missing_fields(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.join_waitlist(json!({"role": "admin"})).await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    let body = res.json();
    let errors = body["errors"].as_array().unwrap();
    assert!(errors.iter().any(|e| e["field"] == "email"));
    assert!(errors.iter().any(|e| e["field"] == "role"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_malformed_json_is_problem_json(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.post_json("/api/v1/waitlist", "{\"email\": ").await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "invalid_json");

    let res = app.post_json("/api/v1/waitlist", "[1, 2, 3]").await;
    assert_eq!(res.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "invalid_body");
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_requires_json_content_type(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .send(
            Request::post("/api/v1/waitlist")
                .header(header::CONTENT_TYPE, "text/plain")
                .body(Body::from(
                    r#"{"email":"a@b.co","role":"brand","brand_name":"AB"}"#,
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(res.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "unsupported_media_type");
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_rejects_oversized_bodies(db: PgPool) {
    let app = spawn_app(db).await;
    let huge = json!({"email": "a@b.co", "role": "brand", "brand_name": "x".repeat(70 * 1024)});
    let body = huge.to_string();

    // Streaming body: rejected while the JSON extractor buffers it.
    let res = app.post_json("/api/v1/waitlist", body.clone()).await;
    assert_eq!(res.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "payload_too_large");

    // Declared Content-Length: rejected up front by the body-limit layer.
    let res = app
        .send(
            Request::post("/api/v1/waitlist")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::CONTENT_LENGTH, body.len())
                .body(Body::from(body))
                .unwrap(),
        )
        .await;
    assert_eq!(res.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "payload_too_large");
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_is_rate_limited_per_client_ip(db: PgPool) {
    let app = spawn_app(db).await;
    for i in 0..5 {
        let res = app
            .join_waitlist(json!({"email": format!("user{i}@example.com"), "role": "creator", "instagram_handle": format!("user{i}")}))
            .await;
        assert_eq!(res.status, StatusCode::ACCEPTED, "request {i}");
    }

    let res = app
        .join_waitlist(
            json!({"email": "user5@example.com", "role": "creator", "instagram_handle": "user5"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "rate_limited");
    let retry_after: u64 = res.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=60).contains(&retry_after), "retry-after {retry_after}");

    // Malformed requests count too, and are limited before the body is parsed.
    assert_eq!(
        app.post_json("/api/v1/waitlist", "garbage").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(app.waitlist_count().await, 5);

    // Another client is unaffected.
    let other = spawn_app(app.db.clone()).await;
    let res = other
        .join_waitlist(
            json!({"email": "other@example.com", "role": "brand", "brand_name": "Other"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_fails_open_when_redis_is_down(db: PgPool) {
    let app = spawn_app_with(db, DEAD_REDIS_URL, InMemoryMailer::new()).await;
    let res = app
        .join_waitlist(json!({"email": "open@example.com", "role": "brand", "brand_name": "Open"}))
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(app.waitlist_count().await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn waitlist_mail_failure_does_not_fail_the_request(db: PgPool) {
    let app = spawn_app_with(db, &common::redis_url(), InMemoryMailer::failing()).await;
    let res = app
        .join_waitlist(
            json!({"email": "nomail@example.com", "role": "brand", "brand_name": "No Mail"}),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    app.settle().await;
    assert_eq!(app.waitlist_count().await, 1);
}

// ---------------------------------------------------------------- cross-cutting

#[sqlx::test(migrations = "../../migrations")]
async fn unknown_routes_and_methods_are_problem_json(db: PgPool) {
    let app = spawn_app(db).await;

    let res = app.get("/api/v1/nope").await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "not_found");

    let res = app.get("/api/v1/waitlist").await;
    assert_eq!(res.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
    assert_eq!(res.json()["code"], "method_not_allowed");
    assert!(res.header("allow").unwrap().contains("POST"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn responses_carry_request_id_and_security_headers(db: PgPool) {
    let app = spawn_app(db).await;

    let res = app.get("/api/v1/meta").await;
    let request_id = res.header("x-request-id").expect("generated request id");
    assert_eq!(
        uuid::Uuid::parse_str(request_id).unwrap().get_version_num(),
        7
    );
    assert_eq!(res.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(res.header("x-frame-options"), Some("DENY"));
    assert_eq!(res.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(res.header("cache-control"), Some("no-store"));

    // A well-formed upstream id is propagated…
    let res = app
        .send(
            Request::get("/health/live")
                .header("x-request-id", "lb-1234.abcd")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(res.header("x-request-id"), Some("lb-1234.abcd"));

    // …but a suspicious one is replaced.
    let res = app
        .send(
            Request::get("/health/live")
                .header("x-request-id", "x".repeat(200))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_ne!(res.header("x-request-id"), Some("x".repeat(200).as_str()));
}

#[sqlx::test(migrations = "../../migrations")]
async fn cors_allows_only_the_app_origin(db: PgPool) {
    let app = spawn_app(db).await;
    let preflight = |origin: &str| {
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/api/v1/waitlist")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
            .body(Body::empty())
            .unwrap()
    };

    let res = app.send(preflight(APP_ORIGIN)).await;
    assert!(res.status.is_success());
    assert_eq!(res.header("access-control-allow-origin"), Some(APP_ORIGIN));
    assert_eq!(res.header("access-control-allow-credentials"), Some("true"));

    let res = app.send(preflight("https://evil.example")).await;
    assert_eq!(res.header("access-control-allow-origin"), None);
}
