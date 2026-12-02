//! `POST /reports` (SPEC §9 Reports): who may report whom, the duplicate guard, the
//! rate limit and the audit entry.

mod common;

use axum::http::StatusCode;
use common::{ApiRequest, Stage, TestApp, offer_body, spawn_app};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn report(app: &TestApp, token: &str, body: &Value) -> common::TestResponse {
    app.call(ApiRequest::post("/api/v1/reports").cookie(token).json(body))
        .await
}

fn body(target: Uuid, deal: Option<Uuid>) -> Value {
    json!({
        "target_user_id": target,
        "deal_id": deal,
        "reason": "non_payment",
        "details": "  The brand approved my reel.\r\n\r\n\r\nIt has not paid for three weeks. "
    })
}

#[sqlx::test(migrations = "../../migrations")]
async fn reports_are_filed_with_an_audit_entry(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 1).await;
    let creator = app.onboarded_creator(0).await;
    let deal = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Approved,
        )
        .await;

    let res = report(&app, &creator.token, &body(brand.user_id, Some(deal))).await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let filed = res.json();
    assert_eq!(filed["status"], "open");
    assert_eq!(filed["reason"], "non_payment");
    assert_eq!(filed["target_user_id"], brand.user_id.to_string());
    assert_eq!(filed["deal_id"], deal.to_string());
    assert_eq!(
        filed["details"],
        "The brand approved my reel.\n\nIt has not paid for three weeks."
    );
    assert!(filed["created_at"].as_str().is_some());

    let (actor, action, target_type, target_id): (Uuid, String, String, Uuid) = sqlx::query_as(
        "SELECT actor_id, action, target_type, target_id FROM audit_log WHERE action LIKE 'report.%'",
    )
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(actor, creator.user_id);
    assert_eq!(action, "report.create");
    assert_eq!(target_type, "report");
    assert_eq!(target_id.to_string(), filed["id"]);

    // Brands report creators too, and a report without a deal is fine.
    let res = report(
        &app,
        &brand.token,
        &json!({"target_user_id": creator.user_id, "reason": "fake_followers", "details": "Followers jumped overnight."}),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.json()["deal_id"], Value::Null);
}

#[sqlx::test(migrations = "../../migrations")]
async fn report_bodies_and_targets_are_checked(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 1).await;
    let creator = app.onboarded_creator(0).await;
    let other = app.onboarded_creator(1).await;
    let deal = app.offer(&brand.token, &creator.username).await;

    // Every field problem at once.
    let res = report(&app, &creator.token, &json!({})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let fields: Vec<String> = res.json()["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(fields, ["target_user_id", "reason", "details"]);
    let res = report(
        &app,
        &creator.token,
        &json!({"target_user_id": "nope", "deal_id": "x", "reason": "rude", "details": "short"}),
    )
    .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"].as_array().unwrap().len(), 4);

    let field_of = |res: &common::TestResponse| res.json()["errors"][0]["field"].clone();
    // Yourself, an unknown id, an admin: 422 on the target.
    let res = report(&app, &creator.token, &body(creator.user_id, None)).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(field_of(&res), "target_user_id");
    let res = report(&app, &creator.token, &body(Uuid::now_v7(), None)).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(field_of(&res), "target_user_id");
    let admin = app.admin().await;
    let res = report(&app, &creator.token, &body(admin.user_id, None)).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(field_of(&res), "target_user_id");

    // A deal the reporter is not part of is 404; one the target is not part of, 422.
    report(&app, &other.token, &body(brand.user_id, Some(deal)))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    report(
        &app,
        &creator.token,
        &body(brand.user_id, Some(Uuid::now_v7())),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let res = report(&app, &creator.token, &body(other.user_id, Some(deal))).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(field_of(&res), "deal_id");

    assert_eq!(app.count("SELECT count(*) FROM reports").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn one_open_report_per_target_and_deal(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 1).await;
    let creator = app.onboarded_creator(0).await;
    let deal = app.offer(&brand.token, &creator.username).await;

    let first = report(&app, &creator.token, &body(brand.user_id, Some(deal))).await;
    assert_eq!(first.status, StatusCode::CREATED);
    report(&app, &creator.token, &body(brand.user_id, Some(deal)))
        .await
        .assert_problem(StatusCode::CONFLICT, "duplicate_report");
    // Without the deal it is another report (once).
    let general = report(&app, &creator.token, &body(brand.user_id, None)).await;
    assert_eq!(general.status, StatusCode::CREATED);
    report(&app, &creator.token, &body(brand.user_id, None))
        .await
        .assert_problem(StatusCode::CONFLICT, "duplicate_report");

    // Once an admin closed it, the same report can be filed again.
    let admin = app.admin().await;
    let id = first.json()["id"].as_str().unwrap().to_owned();
    let res = app
        .call(
            ApiRequest::post(&format!("/api/v1/admin/reports/{id}/resolve"))
                .cookie(&admin.token)
                .json(&json!({"status": "dismissed", "note": "Paid in the end."})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let again = report(&app, &creator.token, &body(brand.user_id, Some(deal))).await;
    assert_eq!(again.status, StatusCode::CREATED);
    assert_eq!(app.count("SELECT count(*) FROM reports").await, 3);
}

#[sqlx::test(migrations = "../../migrations")]
async fn reports_are_limited_to_ten_a_day(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let creator = app.onboarded_creator(0).await;
    for i in 0..10 {
        let res = report(&app, &creator.token, &body(brand.user_id, None)).await;
        let expected = if i == 0 {
            StatusCode::CREATED
        } else {
            StatusCode::CONFLICT
        };
        assert_eq!(res.status, expected, "{i}");
    }
    let res = report(&app, &creator.token, &body(brand.user_id, None)).await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    // Per user: the brand still can.
    let res = report(&app, &brand.token, &body(creator.user_id, None)).await;
    assert_eq!(res.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_brands_and_creators_report(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let admin = app.admin().await;
    report(&app, &admin.token, &body(brand.user_id, None))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.post_json("/api/v1/reports", &body(brand.user_id, None))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let creator = app.onboarded_creator(0).await;
    app.call(
        ApiRequest::post("/api/v1/reports")
            .cookie(&creator.token)
            .origin(None)
            .json(&body(brand.user_id, None)),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    assert_eq!(app.count("SELECT count(*) FROM reports").await, 0);
}
