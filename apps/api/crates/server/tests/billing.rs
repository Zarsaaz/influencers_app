//! Billing (SPEC §6, §7, §9): checkout rules, the mock checkout, crediting Sparks and
//! passes exactly once, and the caller's own orders and ledger.

mod common;

use axum::http::StatusCode;
use common::{
    APP_ORIGIN, ApiRequest, TestApp, deployed_config, live_payments_config, spawn_app,
    spawn_app_with_config,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

async fn summary(app: &TestApp, token: &str) -> Value {
    let res = app
        .call(ApiRequest::get("/api/v1/billing/summary").cookie(token))
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

async fn get_json(app: &TestApp, token: &str, uri: &str) -> Value {
    let res = app.call(ApiRequest::get(uri).cookie(token)).await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

fn timestamp(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(value.as_str().expect("timestamp"), &Rfc3339).expect("RFC 3339")
}

fn billing_location(role: &str, order_id: Uuid) -> String {
    format!("{APP_ORIGIN}/{role}/billing?order={order_id}")
}

#[track_caller]
fn assert_see_other(res: &common::TestResponse, location: &str) {
    assert_eq!(
        res.status,
        StatusCode::SEE_OTHER,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    assert_eq!(res.header("location"), Some(location));
}

async fn count_for(app: &TestApp, sql: &'static str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(&app.db)
        .await
        .expect("count")
}

// ---------------------------------------------------------------- checkout rules

#[sqlx::test(migrations = "../../migrations")]
async fn brands_check_out_at_catalog_prices(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("buyer").await;
    for product in ["spark_5", "spark_15", "brand_pass"] {
        let res = app.checkout(&brand.token, product, "jazzcash").await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let body = res.json();
        let order_id = body["order_id"].as_str().unwrap();
        assert_eq!(
            body["action"],
            json!({
                "method": "GET",
                "url": format!("{APP_ORIGIN}/api/v1/dev/payments/{order_id}"),
                "fields": null
            })
        );
    }
    // The client can't set the price: unknown fields are ignored, the catalog decides.
    let res = app
        .call(
            ApiRequest::post("/api/v1/billing/checkout")
                .cookie(&brand.token)
                .json(&json!({"product": "spark_5", "method": "card", "amount_paisa": 1})),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);

    let rows: Vec<(String, i64, String, String, String)> = sqlx::query_as(
        "SELECT product, amount_paisa, method, provider, status FROM orders WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(brand.user_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    let pending = |p: &str, a: i64, m: &str| {
        (
            p.to_owned(),
            a,
            m.to_owned(),
            "mock".to_owned(),
            "pending".to_owned(),
        )
    };
    assert_eq!(
        rows,
        [
            pending("spark_5", 49_900, "jazzcash"),
            pending("spark_15", 119_900, "jazzcash"),
            pending("brand_pass", 129_900, "jazzcash"),
            pending("spark_5", 49_900, "card"),
        ]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn who_may_buy_what(db: PgPool) {
    let app = spawn_app(db).await;

    // Brands: no Creator Pass; a verified email first.
    let verified = app.verified_brand("verified").await;
    app.checkout(&verified.token, "creator_pass", "jazzcash")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    let unverified = app.signup("unverified").await;
    app.checkout(&unverified.token, "spark_5", "jazzcash")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "email_unverified");
    app.checkout(&unverified.token, "creator_pass", "jazzcash")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");

    // Creators: only the Creator Pass (no email needed).
    let creator = app.creator(0).await;
    for product in ["spark_5", "spark_15", "brand_pass"] {
        app.checkout(&creator.token, product, "jazzcash")
            .await
            .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    }
    let res = app
        .checkout(&creator.token, "creator_pass", "easypaisa")
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );

    // Admins buy nothing.
    let admin = app.admin().await;
    for product in ["spark_5", "creator_pass"] {
        app.checkout(&admin.token, product, "jazzcash")
            .await
            .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    }

    // Validation, authentication and CSRF.
    let res = app.checkout(&verified.token, "gold", "bitcoin").await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let fields: Vec<_> = res.json()["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(fields, ["product", "method"]);
    app.call(
        ApiRequest::post("/api/v1/billing/checkout")
            .cookie(&verified.token)
            .json(&json!({})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.call(
        ApiRequest::post("/api/v1/billing/checkout")
            .json(&json!({"product": "spark_5", "method": "jazzcash"})),
    )
    .await
    .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.call(
        ApiRequest::post("/api/v1/billing/checkout")
            .cookie(&verified.token)
            .origin(Some("https://evil.example"))
            .json(&json!({"product": "spark_5", "method": "jazzcash"})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");

    // Only the creator's checkout created an order.
    assert_eq!(app.count("SELECT count(*) FROM orders").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn checkouts_are_rate_limited(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("eager").await;
    for _ in 0..20 {
        let res = app.checkout(&brand.token, "spark_5", "jazzcash").await;
        assert_eq!(res.status, StatusCode::CREATED);
    }
    let res = app.checkout(&brand.token, "spark_5", "jazzcash").await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    assert_eq!(app.count("SELECT count(*) FROM orders").await, 20);
}

#[sqlx::test(migrations = "../../migrations")]
async fn summary_lists_what_the_caller_can_buy(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("browser").await;
    let body = summary(&app, &brand.token).await;
    assert_eq!(body["sparks"], 0);
    assert_eq!(body["passes"], json!([]));
    let products = body["products"].as_array().unwrap();
    let ids: Vec<_> = products.iter().map(|p| p["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["spark_5", "spark_15", "brand_pass"]);
    assert_eq!(products[0]["price_paisa"], 49_900);
    assert_eq!(products[0]["label_en"], "5 Sparks");
    assert_eq!(products[2]["sparks"], 10);
    assert_eq!(products[2]["days"], 30);

    let creator = app.creator(1).await;
    let body = summary(&app, &creator.token).await;
    let ids: Vec<_> = body["products"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["creator_pass"]);

    assert_eq!(body["purchases_enabled"], true, "mock mode sells");

    let admin = app.admin().await;
    assert_eq!(summary(&app, &admin.token).await["products"], json!([]));
    app.get("/api/v1/billing/summary")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

// ---------------------------------------------------------------- mock checkout

#[sqlx::test(migrations = "../../migrations")]
async fn mock_page_shows_the_order(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("page").await;
    let (order_id, action) = app.start_checkout(&brand.token, "spark_5").await;
    let path = action["url"]
        .as_str()
        .unwrap()
        .strip_prefix(APP_ORIGIN)
        .unwrap()
        .to_owned();
    let res = app.get(&path).await;
    assert_eq!(res.status, StatusCode::OK);
    assert!(res.header("content-type").unwrap().starts_with("text/html"));
    let csp = res.header("content-security-policy").unwrap();
    assert!(
        csp.contains("form-action 'self' http://localhost:3000"),
        "{csp}"
    );
    let html = String::from_utf8_lossy(&res.body);
    assert!(html.contains("5 Sparks"));
    assert!(html.contains("Rs 499"));
    assert!(!html.contains("Rs 499.00"));
    assert!(html.contains("JazzCash"));
    let signature = app.state.payments.mock_checkout().unwrap().sign(order_id);
    assert!(html.contains(&format!(r#"name="signature" value="{signature}""#)));
    assert!(html.contains(&format!(
        r#"action="/api/v1/dev/payments/{order_id}/complete""#
    )));

    for missing in [
        format!("/api/v1/dev/payments/{}", Uuid::now_v7()),
        "/api/v1/dev/payments/not-an-id".to_owned(),
    ] {
        app.get(&missing)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn mock_checkout_follows_the_mock_provider(db: PgPool) {
    // A demo deployment (ALLOW_MOCK_PROVIDERS=true) runs the mock provider, and its
    // checkout works there as in development. (Without the flag, startup refuses
    // PAYMENT_PROVIDER=mock in production, so there is no page to hide.)
    let config = deployed_config("production", &[("ALLOW_MOCK_PROVIDERS", "true")]);
    let app = spawn_app_with_config(db.clone(), config).await;
    let brand = app.verified_brand("deployed").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_5").await;
    let page = app.get(&format!("/api/v1/dev/payments/{order_id}")).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_see_other(
        &app.mock_complete(order_id, "paid", &[]).await,
        &billing_location("brand", order_id),
    );
    assert_eq!(app.order_status(order_id).await, "paid");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);

    // Live payments: no mock pages at all.
    let app = spawn_app_with_config(db, live_payments_config()).await;
    let brand = app.verified_brand("live").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_5").await;
    app.get(&format!("/api/v1/dev/payments/{order_id}"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.post_form(
        &format!("/api/v1/dev/payments/{order_id}/complete"),
        &[("order_id".into(), order_id.to_string())],
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = "../../migrations")]
async fn paying_credits_sparks_exactly_once(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("payer").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_5").await;

    let res = app.mock_complete(order_id, "paid", &[]).await;
    assert_see_other(&res, &billing_location("brand", order_id));
    assert_eq!(summary(&app, &brand.token).await["sparks"], 5);
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);

    let order = get_json(
        &app,
        &brand.token,
        &format!("/api/v1/billing/orders/{order_id}"),
    )
    .await;
    assert_eq!(order["status"], "paid");
    assert_eq!(order["amount_paisa"], 49_900);
    assert_eq!(order["provider"], "mock");
    assert_eq!(order["failure_reason"], json!(null));
    assert!(OffsetDateTime::now_utc() - timestamp(&order["paid_at"]) < time::Duration::minutes(1));

    let ledger = get_json(&app, &brand.token, "/api/v1/billing/ledger").await;
    assert_eq!(ledger["total"], 1);
    let entry = &ledger["items"][0];
    assert_eq!(entry["delta"], 5);
    assert_eq!(entry["reason"], "purchase");
    assert_eq!(entry["ref_type"], "order");
    assert_eq!(entry["ref_id"], order_id.to_string());
    assert_eq!(entry["note"], "5 Sparks");

    // The buyer is notified; the raw payload is kept.
    let (kind, title, link): (String, String, Option<String>) =
        sqlx::query_as("SELECT kind, title, link FROM notifications WHERE user_id = $1")
            .bind(brand.user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(kind, "order_paid");
    assert_eq!(title, "Sparks added");
    assert_eq!(link.unwrap(), format!("/brand/billing?order={order_id}"));
    let (signature_ok, payload): (bool, Value) =
        sqlx::query_as("SELECT signature_ok, payload FROM payment_events WHERE order_id = $1")
            .bind(order_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(signature_ok);
    assert_eq!(payload["result"], "paid");

    // Replays and a late "Fail" change nothing.
    assert_see_other(
        &app.mock_complete(order_id, "paid", &[]).await,
        &billing_location("brand", order_id),
    );
    assert_see_other(
        &app.mock_complete(order_id, "failed", &[]).await,
        &billing_location("brand", order_id),
    );
    assert_eq!(app.order_status(order_id).await, "paid");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM spark_ledger WHERE user_id = $1",
            brand.user_id
        )
        .await,
        1
    );
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM notifications WHERE user_id = $1",
            brand.user_id
        )
        .await,
        1
    );
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM payment_events WHERE order_id = $1",
            order_id
        )
        .await,
        3
    );
    let html = String::from_utf8_lossy(
        &app.get(&format!("/api/v1/dev/payments/{order_id}"))
            .await
            .body,
    )
    .into_owned();
    assert!(html.contains("already paid"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn failing_marks_the_order_failed_without_credit(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("decliner").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_15").await;

    let res = app.mock_complete(order_id, "failed", &[]).await;
    assert_see_other(&res, &billing_location("brand", order_id));
    let order = get_json(
        &app,
        &brand.token,
        &format!("/api/v1/billing/orders/{order_id}"),
    )
    .await;
    assert_eq!(order["status"], "failed");
    assert_eq!(order["paid_at"], json!(null));
    assert!(
        order["failure_reason"]
            .as_str()
            .unwrap()
            .contains("declined")
    );
    assert_eq!(summary(&app, &brand.token).await["sparks"], 0);
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM notifications WHERE user_id = $1",
            brand.user_id
        )
        .await,
        0
    );

    // Trying again after a failure and paying works.
    assert_see_other(
        &app.mock_complete(order_id, "paid", &[]).await,
        &billing_location("brand", order_id),
    );
    let order = get_json(
        &app,
        &brand.token,
        &format!("/api/v1/billing/orders/{order_id}"),
    )
    .await;
    assert_eq!(order["status"], "paid");
    assert_eq!(order["failure_reason"], json!(null));
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 15);
}

#[sqlx::test(migrations = "../../migrations")]
async fn bad_signatures_change_nothing(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("forger").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_5").await;
    let other = app
        .state
        .payments
        .mock_checkout()
        .unwrap()
        .sign(Uuid::now_v7());

    for signature in ["0".repeat(64), "nonsense".to_owned(), other, String::new()] {
        app.mock_complete(order_id, "paid", &[("signature", &signature)])
            .await
            .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    }
    app.post_form(
        &format!("/api/v1/dev/payments/{order_id}/complete"),
        &[
            ("order_id".into(), order_id.to_string()),
            ("amount_paisa".into(), "49900".into()),
            ("result".into(), "paid".into()),
        ],
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    // A valid form for another order, posted to this one.
    let (second, _) = app.start_checkout(&brand.token, "spark_5").await;
    app.mock_complete(second, "paid", &[("order_id", &order_id.to_string())])
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    // Not a form.
    app.call(
        ApiRequest::post(&format!("/api/v1/dev/payments/{order_id}/complete"))
            .origin(None)
            .json(&json!({"order_id": order_id, "result": "paid"})),
    )
    .await
    .assert_problem(StatusCode::BAD_REQUEST, "bad_request");

    assert_eq!(app.order_status(order_id).await, "pending");
    assert_eq!(app.order_status(second).await, "pending");
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
    // Rejected payloads are kept for the audit, linked to no order.
    assert_eq!(
        app.count(
            "SELECT count(*) FROM payment_events WHERE signature_ok = false AND order_id IS NULL"
        )
        .await,
        5
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_wrong_amount_is_never_credited(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("haggler").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_15").await;
    let res = app
        .mock_complete(order_id, "paid", &[("amount_paisa", "100")])
        .await;
    assert_see_other(&res, &billing_location("brand", order_id));
    let order = get_json(
        &app,
        &brand.token,
        &format!("/api/v1/billing/orders/{order_id}"),
    )
    .await;
    assert_eq!(order["status"], "failed");
    assert!(order["failure_reason"].as_str().unwrap().contains("amount"));
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn concurrent_completions_credit_once(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("racer").await;
    let (order_id, _) = app.start_checkout(&brand.token, "spark_5").await;
    let (a, b, c, d) = tokio::join!(
        app.mock_complete(order_id, "paid", &[]),
        app.mock_complete(order_id, "paid", &[]),
        app.mock_complete(order_id, "paid", &[]),
        app.mock_complete(order_id, "paid", &[]),
    );
    for res in [a, b, c, d] {
        assert_see_other(&res, &billing_location("brand", order_id));
    }
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 5);
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM spark_ledger WHERE user_id = $1",
            brand.user_id
        )
        .await,
        1
    );
}

// ---------------------------------------------------------------- passes

#[sqlx::test(migrations = "../../migrations")]
async fn brand_pass_grants_sparks_and_extends(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.verified_brand("passholder").await;

    let (first, _) = app.start_checkout(&brand.token, "brand_pass").await;
    assert_see_other(
        &app.mock_complete(first, "paid", &[]).await,
        &billing_location("brand", first),
    );
    let body = summary(&app, &brand.token).await;
    assert_eq!(body["sparks"], 10);
    let passes = body["passes"].as_array().unwrap();
    assert_eq!(passes.len(), 1);
    assert_eq!(passes[0]["kind"], "brand_pass");
    let ends = timestamp(&passes[0]["ends_at"]);
    let expected = OffsetDateTime::now_utc() + time::Duration::days(30);
    assert!(
        (ends - expected).abs() < time::Duration::minutes(1),
        "{ends}"
    );
    let ledger = get_json(&app, &brand.token, "/api/v1/billing/ledger").await;
    assert_eq!(ledger["items"][0]["reason"], "pass_grant");
    assert_eq!(ledger["items"][0]["delta"], 10);
    assert_eq!(ledger["items"][0]["ref_id"], first.to_string());
    let body_text: String = sqlx::query_scalar("SELECT body FROM notifications WHERE user_id = $1")
        .bind(brand.user_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(
        body_text.contains("Brand Pass is active until"),
        "{body_text}"
    );
    assert!(body_text.contains("10 Sparks"), "{body_text}");

    // A reminder went out for the first end date; buying again extends the same pass
    // by 30 days from its current end and re-arms the reminder.
    sqlx::query("UPDATE passes SET reminded_at = now() WHERE user_id = $1")
        .bind(brand.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    let (second, _) = app.start_checkout(&brand.token, "brand_pass").await;
    assert_see_other(
        &app.mock_complete(second, "paid", &[]).await,
        &billing_location("brand", second),
    );
    let body = summary(&app, &brand.token).await;
    assert_eq!(body["sparks"], 20);
    let passes = body["passes"].as_array().unwrap();
    assert_eq!(passes.len(), 1);
    assert_eq!(
        timestamp(&passes[0]["ends_at"]),
        ends + time::Duration::days(30)
    );
    let (rows, reminded): (i64, Option<OffsetDateTime>) =
        sqlx::query_as("SELECT count(*) OVER (), reminded_at FROM passes WHERE user_id = $1")
            .bind(brand.user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(rows, 1);
    assert_eq!(reminded, None);
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 20);

    // An expired pass is not extended: a new one starts now.
    sqlx::query(
        "UPDATE passes SET starts_at = now() - interval '90 days', ends_at = now() - interval '1 day' WHERE user_id = $1",
    )
    .bind(brand.user_id)
    .execute(&app.db)
    .await
    .unwrap();
    let (third, _) = app.start_checkout(&brand.token, "brand_pass").await;
    app.mock_complete(third, "paid", &[]).await;
    let passes = summary(&app, &brand.token).await["passes"].clone();
    assert_eq!(passes.as_array().unwrap().len(), 1);
    let ends = timestamp(&passes[0]["ends_at"]);
    assert!(
        (ends - (OffsetDateTime::now_utc() + time::Duration::days(30))).abs()
            < time::Duration::minutes(1)
    );
    assert_eq!(
        count_for(
            &app,
            "SELECT count(*) FROM passes WHERE user_id = $1",
            brand.user_id
        )
        .await,
        2
    );
    assert_eq!(app.assert_ledger_invariant(brand.user_id).await, 30);
}

#[sqlx::test(migrations = "../../migrations")]
async fn creator_pass_grants_no_sparks(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(2).await;
    let (order_id, _) = app.start_checkout(&creator.token, "creator_pass").await;
    assert_see_other(
        &app.mock_complete(order_id, "paid", &[]).await,
        &billing_location("creator", order_id),
    );
    let body = summary(&app, &creator.token).await;
    assert_eq!(body["sparks"], 0);
    assert_eq!(body["passes"][0]["kind"], "creator_pass");
    assert_eq!(
        get_json(&app, &creator.token, "/api/v1/billing/ledger").await["total"],
        0
    );
    assert_eq!(app.assert_ledger_invariant(creator.user_id).await, 0);
    // `GET /me` shows the pass too.
    assert_eq!(
        app.me(&creator.token).await.json()["passes"][0]["kind"],
        "creator_pass"
    );
}

// ---------------------------------------------------------------- orders & ledger

#[sqlx::test(migrations = "../../migrations")]
async fn orders_and_ledger_are_scoped_and_paginated(db: PgPool) {
    let app = spawn_app(db).await;
    let owner = app.verified_brand("owner").await;
    let other = app.verified_brand("other").await;
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(app.start_checkout(&owner.token, "spark_5").await.0);
    }
    for id in &ids[..2] {
        app.mock_complete(*id, "paid", &[]).await;
    }

    // Another user sees none of it.
    app.call(ApiRequest::get(&format!("/api/v1/billing/orders/{}", ids[0])).cookie(&other.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        get_json(&app, &other.token, "/api/v1/billing/orders").await["total"],
        0
    );
    assert_eq!(
        get_json(&app, &other.token, "/api/v1/billing/ledger").await["total"],
        0
    );

    // Newest first, paginated.
    let page = get_json(&app, &owner.token, "/api/v1/billing/orders?per_page=2").await;
    assert_eq!(
        (
            page["total"].clone(),
            page["page"].clone(),
            page["per_page"].clone()
        ),
        (json!(3), json!(1), json!(2))
    );
    let listed: Vec<_> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(listed, [ids[2].to_string(), ids[1].to_string()]);
    assert_eq!(page["items"][0]["status"], "pending");
    let page = get_json(
        &app,
        &owner.token,
        "/api/v1/billing/orders?per_page=2&page=2",
    )
    .await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["id"], ids[0].to_string());
    let page = get_json(
        &app,
        &owner.token,
        "/api/v1/billing/orders?per_page=2&page=3",
    )
    .await;
    assert_eq!(page["items"], json!([]));
    assert_eq!(page["total"], 3);

    let ledger = get_json(&app, &owner.token, "/api/v1/billing/ledger?per_page=1").await;
    assert_eq!(ledger["total"], 2);
    assert_eq!(ledger["items"].as_array().unwrap().len(), 1);
    assert_eq!(ledger["items"][0]["ref_id"], ids[1].to_string());

    // Bad paging and ids.
    for uri in [
        "/api/v1/billing/orders?page=0",
        "/api/v1/billing/ledger?per_page=51",
    ] {
        app.call(ApiRequest::get(uri).cookie(&owner.token))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    app.call(ApiRequest::get("/api/v1/billing/orders?page=1&page=2").cookie(&owner.token))
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
    app.call(ApiRequest::get("/api/v1/billing/orders/not-a-uuid").cookie(&owner.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.get("/api/v1/billing/orders")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

// ---------------------------------------------------------------- live mode

#[sqlx::test(migrations = "../../migrations")]
async fn live_mode_routes_methods_to_providers(db: PgPool) {
    let app = spawn_app_with_config(db, live_payments_config()).await;
    let brand = app.verified_brand("live").await;
    for method in ["easypaisa", "card"] {
        app.checkout(&brand.token, "spark_5", method)
            .await
            .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "provider_unavailable");
    }
    assert_eq!(
        app.count("SELECT count(*) FROM orders").await,
        0,
        "no order left behind"
    );

    let (order_id, action) = app.start_checkout(&brand.token, "spark_15").await;
    assert_eq!(action["method"], "POST");
    assert_eq!(
        action["url"],
        integrations::payments::jazzcash::SANDBOX_ENDPOINT
    );
    let fields: std::collections::HashMap<String, String> = action["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_owned(),
                f["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(fields["pp_Amount"], "119900");
    assert_eq!(fields["pp_MerchantID"], common::JAZZCASH_MERCHANT_ID);
    assert_eq!(fields["ppmpf_1"], order_id.to_string());
    assert_eq!(
        fields["pp_TxnRefNo"],
        integrations::payments::jazzcash::txn_ref(order_id)
    );
    assert_eq!(
        fields["pp_ReturnURL"],
        format!("{APP_ORIGIN}/api/v1/payments/jazzcash/return")
    );
    assert_eq!(fields["pp_SecureHash"].len(), 64);
    let provider: String = sqlx::query_scalar("SELECT provider FROM orders WHERE id = $1")
        .bind(order_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(provider, "jazzcash");
}

// ---------------------------------------------------------------- PAYMENT_PROVIDER=off

#[sqlx::test(migrations = "../../migrations")]
async fn payments_off_closes_every_checkout(db: PgPool) {
    // Allowed when deployed, without any JazzCash settings (the mock Instagram used by
    // the test helpers is what needs ALLOW_MOCK_PROVIDERS here).
    let config = deployed_config(
        "production",
        &[
            ("PAYMENT_PROVIDER", "off"),
            ("INSTAGRAM_PROVIDER", "mock"),
            ("ALLOW_MOCK_PROVIDERS", "true"),
        ],
    );
    let app = spawn_app_with_config(db.clone(), config).await;
    assert!(!app.state.payments.purchases_enabled());
    let brand = app.verified_brand("off").await;

    // The summary still lists balance, passes and products, with purchases closed.
    let body = summary(&app, &brand.token).await;
    assert_eq!(body["purchases_enabled"], false);
    assert_eq!(body["products"].as_array().unwrap().len(), 3);

    for method in ["jazzcash", "easypaisa", "card"] {
        let res = app.checkout(&brand.token, "spark_5", method).await;
        res.assert_problem(StatusCode::SERVICE_UNAVAILABLE, "provider_unavailable");
        assert!(
            res.json()["detail"]
                .as_str()
                .is_some_and(|d| d.contains("coming soon")),
            "{method}"
        );
    }
    // Input rules still come first.
    app.checkout(&brand.token, "spark_99", "jazzcash")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(app.count("SELECT count(*) FROM orders").await, 0);

    // No payment pages or returns either.
    let order = Uuid::now_v7();
    app.get(&format!("/api/v1/dev/payments/{order}"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.post_form(
        "/api/v1/payments/jazzcash/return",
        &[("ppmpf_1".into(), order.to_string())],
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = "../../migrations")]
async fn payments_off_keeps_history_admin_grants_and_old_orders(db: PgPool) {
    let config = common::test_config_with(&common::redis_url(), &[("PAYMENT_PROVIDER", "off")]);
    let app = spawn_app_with_config(db, config).await;
    let brand = app.verified_brand("off-history").await;
    // An order left pending from before payments were switched off.
    let old_order = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO orders (id, user_id, product, amount_paisa, method, provider, status, created_at)
         VALUES ($1, $2, 'spark_5', 49900, 'jazzcash', 'jazzcash', 'pending', now() - interval '2 days')",
    )
    .bind(old_order)
    .bind(brand.user_id)
    .execute(&app.db)
    .await
    .unwrap();

    // The reconcile job leaves it alone (it may have been paid).
    let report = server::jobs::run(&app.state, server::jobs::Job::PaymentReconcile)
        .await
        .unwrap();
    assert_eq!(report.processed, 0);
    assert_eq!(app.order_status(old_order).await, "pending");

    // Admins can still grant Sparks, and the history stays readable.
    let admin = app.admin().await;
    let res = app
        .call(
            ApiRequest::post(&format!("/api/v1/admin/users/{}/sparks", brand.user_id))
                .cookie(&admin.token)
                .json(&json!({"delta": 5, "note": "Launch gift while payments are off"})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let body = summary(&app, &brand.token).await;
    assert_eq!(body["sparks"], 5);
    assert_eq!(body["purchases_enabled"], false);
    let ledger = get_json(&app, &brand.token, "/api/v1/billing/ledger").await;
    assert_eq!(ledger["total"], 1);
    let orders = get_json(&app, &brand.token, "/api/v1/billing/orders").await;
    assert_eq!(orders["total"], 1);
    assert_eq!(app.sparks(brand.user_id).await, 5);
}
