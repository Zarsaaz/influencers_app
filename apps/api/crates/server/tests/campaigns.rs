//! Campaigns and applications (SPEC §6, §9): posting (email + Brand Pass), editing,
//! closing and reopening, the creator and brand lists, who may see a campaign,
//! applying (once, while open, the monthly quota in Asia/Karachi), shortlist / reject,
//! turning an application into an offer through the offer path, and
//! `GET /me/applications`.

mod common;

use axum::http::{Method, StatusCode};
use common::{ApiRequest, Creator, SignedIn, TestApp, campaign_body, offer_body, spawn_app};
use domain::calendar::{karachi_date, karachi_midnight};
use domain::campaign::{month_start, next_month_start};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

fn today() -> time::Date {
    karachi_date(OffsetDateTime::now_utc())
}

fn with(mut body: Value, changes: &Value) -> Value {
    for (key, value) in changes.as_object().expect("object") {
        body[key] = value.clone();
    }
    body
}

fn id_of(value: &Value) -> Uuid {
    value["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("id")
}

async fn get_campaign(app: &TestApp, token: &str, id: Uuid) -> common::TestResponse {
    app.call(ApiRequest::get(&format!("/api/v1/campaigns/{id}")).cookie(token))
        .await
}

async fn patch_campaign(
    app: &TestApp,
    token: &str,
    id: Uuid,
    body: &Value,
) -> common::TestResponse {
    app.call(
        ApiRequest::new(Method::PATCH, &format!("/api/v1/campaigns/{id}"))
            .cookie(token)
            .json(body),
    )
    .await
}

async fn list(app: &TestApp, token: &str, query: &str) -> common::TestResponse {
    app.call(ApiRequest::get(&format!("/api/v1/campaigns{query}")).cookie(token))
        .await
}

async fn decide(app: &TestApp, token: &str, id: Uuid, action: &str) -> common::TestResponse {
    app.call(ApiRequest::post(&format!("/api/v1/applications/{id}/{action}")).cookie(token))
        .await
}

async fn offer_from(app: &TestApp, token: &str, id: Uuid, body: &Value) -> common::TestResponse {
    app.call(
        ApiRequest::post(&format!("/api/v1/applications/{id}/offer"))
            .cookie(token)
            .json(body),
    )
    .await
}

async fn my_applications(app: &TestApp, token: &str) -> Value {
    let res = app
        .call(ApiRequest::get("/api/v1/me/applications").cookie(token))
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

/// `(status, deal_id)` of an application.
async fn application_row(app: &TestApp, id: Uuid) -> (String, Option<Uuid>) {
    sqlx::query_as("SELECT status, deal_id FROM applications WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .expect("application")
}

/// Moves a campaign's deadline to `days` from today (negative: in the past).
async fn set_deadline(app: &TestApp, id: Uuid, days: i64) {
    sqlx::query("UPDATE campaigns SET deadline = $2 WHERE id = $1")
        .bind(id)
        .bind(today() + Duration::days(days))
        .execute(&app.db)
        .await
        .expect("set deadline");
}

/// A campaign row written directly (skips the per-brand rate limit).
async fn insert_campaign(app: &TestApp, brand_id: Uuid, title: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO campaigns (id, brand_id, title, description, niche, compensation, budget_per_creator_paisa, deliverables, deadline) \
         VALUES ($1, $2, $3, 'Make a reel.', 'fashion', 'paid', 1000000, '[{\"kind\":\"reel\",\"count\":1}]', $4)",
    )
    .bind(id)
    .bind(brand_id)
    .bind(title)
    .bind(today() + Duration::days(10))
    .execute(&app.db)
    .await
    .expect("insert campaign");
    id
}

/// An application row written directly, sent at `at`.
async fn insert_application(
    app: &TestApp,
    campaign_id: Uuid,
    creator_id: Uuid,
    at: OffsetDateTime,
) {
    sqlx::query(
        "INSERT INTO applications (id, campaign_id, creator_id, pitch, created_at, updated_at) VALUES ($1, $2, $3, 'Old pitch', $4, $4)",
    )
    .bind(Uuid::now_v7())
    .bind(campaign_id)
    .bind(creator_id)
    .bind(at)
    .execute(&app.db)
    .await
    .expect("insert application");
}

/// A Brand Pass brand with 3 Sparks, its campaign, and an onboarded (paid-only)
/// creator who applied to it.
async fn applied(app: &TestApp) -> (SignedIn, Uuid, Creator, Uuid) {
    let brand = app.campaign_brand("brand", 3).await;
    let campaign = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let application = app.application(&creator.token, campaign).await;
    (brand, campaign, creator, application)
}

// ---------------------------------------------------------------- POST /campaigns

#[sqlx::test(migrations = "../../migrations")]
async fn posting_needs_a_verified_brand_with_a_brand_pass(db: PgPool) {
    let app = spawn_app(db).await;
    let body = campaign_body();
    app.call(ApiRequest::post("/api/v1/campaigns").json(&body))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");

    let unverified = app.signup("unverified").await;
    app.grant_pass(unverified.user_id, "brand_pass").await;
    app.post_campaign(&unverified.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "email_unverified");

    let no_pass = app.verified_brand("nopass").await;
    app.post_campaign(&no_pass.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "pass_required");
    // A Creator Pass is not a Brand Pass.
    app.grant_pass(no_pass.user_id, "creator_pass").await;
    app.post_campaign(&no_pass.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "pass_required");

    let creator = app.onboarded_creator(0).await;
    app.post_campaign(&creator.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    let admin = app.admin().await;
    app.post_campaign(&admin.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");

    let brand = app.campaign_brand("pass", 0).await;
    app.call(
        ApiRequest::post("/api/v1/campaigns")
            .cookie(&brand.token)
            .origin(None)
            .json(&body),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    let res = app.post_campaign(&brand.token, &body).await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let campaign = res.json();
    assert_eq!(campaign["title"], "Winter shawl styling");
    assert_eq!(
        campaign["description"],
        "Three looks with our shawls.\nTag us in every post."
    );
    assert_eq!(campaign["niche"], "fashion");
    assert_eq!(campaign["city"], "lahore");
    assert_eq!(campaign["compensation"], "paid");
    assert_eq!(campaign["budget_per_creator_paisa"], 2_000_000);
    assert_eq!(
        campaign["deliverables"],
        json!([{"kind": "reel", "count": 1, "notes": "30 seconds"}])
    );
    assert_eq!(
        campaign["deadline"],
        (today() + Duration::days(14)).to_string()
    );
    assert_eq!(campaign["status"], "open");
    assert_eq!(campaign["is_open"], true);
    assert_eq!(campaign["brand"]["id"], brand.user_id.to_string());
    assert_eq!(campaign["brand"]["brand_name"], "Chai Co.");
    assert_eq!(campaign["brand"]["verified"], false);
    assert_eq!(campaign["brand"]["pays_on_time"]["label"], "new");
    assert_eq!(
        campaign["brand"]["rating"],
        json!({"average": null, "count": 0})
    );
    assert_eq!(
        campaign["applicant_counts"],
        json!({"pending": 0, "shortlisted": 0, "rejected": 0, "converted": 0})
    );
    assert_eq!(campaign["has_applied"], false);
    assert_eq!(campaign["my_application_status"], Value::Null);
    assert_eq!(campaign["my_application"], Value::Null);
    assert!(campaign["created_at"].is_string());
    assert_eq!(app.count("SELECT count(*) FROM campaigns").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn campaign_bodies_are_validated(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;

    let res = app.post_campaign(&brand.token, &json!({})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let fields: Vec<_> = res.json()["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        fields,
        [
            "title",
            "description",
            "niche",
            "compensation",
            "deadline",
            "deliverables"
        ]
    );

    for (changes, field) in [
        (json!({"title": "ab"}), "title"),
        (json!({"niche": "crypto"}), "niche"),
        (json!({"city": "london"}), "city"),
        (
            json!({"compensation": "barter"}),
            "budget_per_creator_paisa",
        ),
        (
            json!({"budget_per_creator_paisa": null}),
            "budget_per_creator_paisa",
        ),
        (
            json!({"budget_per_creator_paisa": 10_000_001}),
            "budget_per_creator_paisa",
        ),
        (json!({"deliverables": []}), "deliverables"),
        (
            json!({"deliverables": [{"kind": "tweet", "count": 1}]}),
            "deliverables[0].kind",
        ),
        (json!({"deadline": today().to_string()}), "deadline"),
        (
            json!({"deadline": (today() + Duration::days(181)).to_string()}),
            "deadline",
        ),
    ] {
        let res = app
            .post_campaign(&brand.token, &with(campaign_body(), &changes))
            .await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], field, "{changes}");
    }
    app.post_campaign(&brand.token, &json!({"title": 5}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");

    // Barter without a budget, for any city.
    let res = app
        .post_campaign(
            &brand.token,
            &with(
                campaign_body(),
                &json!({"compensation": "barter", "budget_per_creator_paisa": null, "city": null, "product_details": " Two shawls\r\nworth Rs 9,000 "}),
            ),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.json()["city"], Value::Null);
    assert_eq!(res.json()["budget_per_creator_paisa"], Value::Null);
    assert_eq!(res.json()["product_details"], "Two shawls\nworth Rs 9,000");
    assert_eq!(app.count("SELECT count(*) FROM campaigns").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn posting_is_limited_to_ten_a_day(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("busy", 0).await;
    for _ in 0..10 {
        app.campaign(&brand.token).await;
    }
    let res = app.post_campaign(&brand.token, &campaign_body()).await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    assert_eq!(app.count("SELECT count(*) FROM campaigns").await, 10);
}

// ---------------------------------------------------------------- PATCH /campaigns/{id}

#[sqlx::test(migrations = "../../migrations")]
async fn only_the_owner_edits_a_campaign(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("owner", 0).await;
    let id = app.campaign(&brand.token).await;
    let other = app.campaign_brand("other", 0).await;
    let creator = app.onboarded_creator(0).await;
    let change = json!({"title": "Taken over"});

    patch_campaign(&app, &other.token, id, &change)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    patch_campaign(&app, &creator.token, id, &change)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/campaigns/not-a-uuid")
            .cookie(&brand.token)
            .json(&change),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let title: String = sqlx::query_scalar("SELECT title FROM campaigns WHERE id = $1")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(title, "Winter shawl styling");
}

#[sqlx::test(migrations = "../../migrations")]
async fn editing_closing_and_reopening(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let id = app.campaign(&brand.token).await;

    let res = patch_campaign(
        &app,
        &brand.token,
        id,
        &json!({"title": "  Shawls,   again ", "city": null, "compensation": "barter", "product_details": "One shawl"}),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let campaign = res.json();
    assert_eq!(campaign["title"], "Shawls, again");
    assert_eq!(campaign["city"], Value::Null);
    assert_eq!(campaign["compensation"], "barter");
    assert_eq!(campaign["product_details"], "One shawl");
    // Switching to barter drops the budget.
    assert_eq!(campaign["budget_per_creator_paisa"], Value::Null);
    patch_campaign(&app, &brand.token, id, &json!({"compensation": "paid"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    patch_campaign(&app, &brand.token, id, &json!({"title": null}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    patch_campaign(&app, &brand.token, id, &json!({"status": "archived"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Close: no more edits, but the same values are fine.
    let closed = patch_campaign(&app, &brand.token, id, &json!({"status": "closed"}))
        .await
        .json();
    assert_eq!(closed["status"], "closed");
    assert_eq!(closed["is_open"], false);
    patch_campaign(
        &app,
        &brand.token,
        id,
        &json!({"title": "Edited while closed"}),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");
    let res = patch_campaign(
        &app,
        &brand.token,
        id,
        &json!({"title": "Shawls, again", "status": "closed"}),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);

    // Reopening needs a deadline that has not passed...
    set_deadline(&app, id, -1).await;
    let res = patch_campaign(&app, &brand.token, id, &json!({"status": "open"})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "deadline");
    // ...and an active Brand Pass.
    sqlx::query("UPDATE passes SET ends_at = now() - interval '1 minute' WHERE user_id = $1")
        .bind(brand.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    let new_deadline = (today() + Duration::days(7)).to_string();
    patch_campaign(
        &app,
        &brand.token,
        id,
        &json!({"status": "open", "deadline": new_deadline}),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "pass_required");
    // Closing again needs no pass.
    let res = patch_campaign(&app, &brand.token, id, &json!({"status": "closed"})).await;
    assert_eq!(res.status, StatusCode::OK);
    app.grant_pass(brand.user_id, "brand_pass").await;
    let reopened = patch_campaign(
        &app,
        &brand.token,
        id,
        &json!({"status": "open", "deadline": new_deadline, "title": "Shawls, round two"}),
    )
    .await;
    assert_eq!(
        reopened.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&reopened.body)
    );
    let reopened = reopened.json();
    assert_eq!(reopened["status"], "open");
    assert_eq!(reopened["is_open"], true);
    assert_eq!(reopened["deadline"], new_deadline);
    assert_eq!(reopened["title"], "Shawls, round two");
}

// ---------------------------------------------------------------- GET /campaigns

#[sqlx::test(migrations = "../../migrations")]
async fn creators_see_campaigns_they_can_apply_to(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let shawls = app.campaign(&brand.token).await;
    let res = app
        .post_campaign(
            &brand.token,
            &with(
                campaign_body(),
                &json!({
                    "title": "Karachi food walk",
                    "niche": "food",
                    "city": "karachi",
                    "compensation": "barter",
                    "budget_per_creator_paisa": null,
                    "product_details": "A food tour voucher",
                    "deadline": (today() + Duration::days(3)).to_string(),
                }),
            ),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    let anywhere = app
        .post_campaign(
            &brand.token,
            &with(
                campaign_body(),
                &json!({"title": "Skincare anywhere", "niche": "skincare", "city": null}),
            ),
        )
        .await;
    let anywhere = id_of(&anywhere.json());
    // Not listed: closed, past the deadline, or from a suspended brand.
    let closed = app.campaign(&brand.token).await;
    patch_campaign(&app, &brand.token, closed, &json!({"status": "closed"})).await;
    let expired = app.campaign(&brand.token).await;
    set_deadline(&app, expired, -1).await;
    let suspended = app.campaign_brand("suspended", 0).await;
    app.campaign(&suspended.token).await;
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(suspended.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    // A campaign due today is still open.
    set_deadline(&app, anywhere, 0).await;

    let creator = app.onboarded_creator(0).await;
    let page = list(&app, &creator.token, "").await.json();
    assert_eq!(page["total"], 3);
    let titles = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["title"].as_str().unwrap().to_owned())
            .collect()
    };
    // Newest first.
    assert_eq!(
        titles(&page),
        [
            "Skincare anywhere",
            "Karachi food walk",
            "Winter shawl styling"
        ]
    );
    for item in page["items"].as_array().unwrap() {
        assert_eq!(item["is_open"], true);
        assert_eq!(item["applicant_counts"], Value::Null);
        assert_eq!(item["has_applied"], false);
    }
    let by_deadline = list(&app, &creator.token, "?sort=deadline").await.json();
    assert_eq!(
        titles(&by_deadline),
        [
            "Skincare anywhere",
            "Karachi food walk",
            "Winter shawl styling"
        ]
    );
    set_deadline(&app, anywhere, 30).await;
    let by_deadline = list(&app, &creator.token, "?sort=deadline").await.json();
    assert_eq!(
        titles(&by_deadline),
        [
            "Karachi food walk",
            "Winter shawl styling",
            "Skincare anywhere"
        ]
    );
    // Filters: a city also matches "any city".
    let food_only = list(&app, &creator.token, "?niche=food").await.json();
    assert_eq!(titles(&food_only), ["Karachi food walk"]);
    let lahore = list(&app, &creator.token, "?city=lahore").await.json();
    assert_eq!(
        titles(&lahore),
        ["Skincare anywhere", "Winter shawl styling"]
    );
    // The search covers title and description (every body mentions shawls).
    let search = list(&app, &creator.token, "?q=FOOD%20walk").await.json();
    assert_eq!(titles(&search), ["Karachi food walk"]);
    let search = list(&app, &creator.token, "?q=shawls").await.json();
    assert_eq!(search["total"], 3);
    let paged = list(&app, &creator.token, "?per_page=1&page=2")
        .await
        .json();
    assert_eq!(
        (paged["total"].as_i64(), paged["page"].as_i64()),
        (Some(3), Some(2))
    );
    assert_eq!(titles(&paged), ["Karachi food walk"]);
    list(&app, &creator.token, "?niche=crypto&sort=popular")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // After applying: has_applied and the status.
    app.application(&creator.token, shawls).await;
    let page = list(&app, &creator.token, "?niche=fashion").await.json();
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["id"], shawls.to_string());
    assert_eq!(page["items"][0]["has_applied"], true);
    assert_eq!(page["items"][0]["my_application_status"], "pending");
    assert_eq!(
        page["items"][0]["my_application"]["pitch"],
        "I make shawl reels in Lahore."
    );

    let admin = app.admin().await;
    list(&app, &admin.token, "")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.get("/api/v1/campaigns")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn brands_see_their_own_campaigns_with_counts(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let first = app.campaign(&brand.token).await;
    let second = app.campaign(&brand.token).await;
    patch_campaign(&app, &brand.token, second, &json!({"status": "closed"})).await;
    let other = app.campaign_brand("other", 0).await;
    app.campaign(&other.token).await;

    let a = app.onboarded_creator(0).await;
    let b = app.onboarded_creator(1).await;
    let c = app.onboarded_creator(2).await;
    let a_app = app.application(&a.token, first).await;
    let b_app = app.application(&b.token, first).await;
    app.application(&c.token, first).await;
    decide(&app, &brand.token, a_app, "shortlist").await;
    decide(&app, &brand.token, b_app, "reject").await;

    let page = list(&app, &brand.token, "").await.json();
    assert_eq!(page["total"], 2);
    let items = page["items"].as_array().unwrap();
    assert_eq!(items[0]["id"], second.to_string());
    assert_eq!(items[0]["status"], "closed");
    assert_eq!(items[0]["has_applied"], false);
    assert_eq!(items[1]["id"], first.to_string());
    assert_eq!(
        items[1]["applicant_counts"],
        json!({"pending": 1, "shortlisted": 1, "rejected": 1, "converted": 0})
    );
    let open = list(&app, &brand.token, "?status=open").await.json();
    assert_eq!(open["total"], 1);
    assert_eq!(open["items"][0]["id"], first.to_string());
    list(&app, &brand.token, "?status=archived")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

// ---------------------------------------------------------------- GET /campaigns/{id}

#[sqlx::test(migrations = "../../migrations")]
async fn who_can_see_a_campaign(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let id = app.campaign(&brand.token).await;
    let other = app.campaign_brand("other", 0).await;
    let applicant = app.onboarded_creator(0).await;
    let stranger = app.onboarded_creator(1).await;

    // Open: its brand and any creator.
    let owner_view = get_campaign(&app, &brand.token, id).await.json();
    assert!(owner_view["applicant_counts"].is_object());
    let creator_view = get_campaign(&app, &stranger.token, id).await.json();
    assert_eq!(creator_view["applicant_counts"], Value::Null);
    assert_eq!(creator_view["my_application"], Value::Null);
    get_campaign(&app, &other.token, id)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let application = app.application(&applicant.token, id).await;

    // Closed: its brand and the creators who applied.
    patch_campaign(&app, &brand.token, id, &json!({"status": "closed"})).await;
    let closed = get_campaign(&app, &applicant.token, id).await.json();
    assert_eq!(closed["status"], "closed");
    assert_eq!(closed["is_open"], false);
    assert_eq!(closed["has_applied"], true);
    assert_eq!(closed["my_application"]["id"], application.to_string());
    assert_eq!(closed["my_application"]["status"], "pending");
    assert_eq!(closed["my_application"]["deal_id"], Value::Null);
    get_campaign(&app, &stranger.token, id)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        get_campaign(&app, &brand.token, id).await.json()["applicant_counts"]["pending"],
        1
    );

    // Open again but past the deadline: still hidden from strangers.
    sqlx::query("UPDATE campaigns SET status = 'open' WHERE id = $1")
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();
    set_deadline(&app, id, -1).await;
    get_campaign(&app, &stranger.token, id)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        get_campaign(&app, &applicant.token, id).await.status,
        StatusCode::OK
    );

    get_campaign(&app, &brand.token, Uuid::now_v7())
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.call(ApiRequest::get("/api/v1/campaigns/nope").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let admin = app.admin().await;
    get_campaign(&app, &admin.token, id)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}

// ---------------------------------------------------------------- applying

#[sqlx::test(migrations = "../../migrations")]
async fn applying_tells_the_brand(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let id = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;

    let res = app
        .apply(
            &creator.token,
            id,
            "  I style shawls.\r\n\r\n\r\nLahore based. ",
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let application = res.json();
    assert_eq!(application["campaign_id"], id.to_string());
    assert_eq!(application["status"], "pending");
    assert_eq!(application["pitch"], "I style shawls.\n\nLahore based.");
    assert_eq!(application["deal_id"], Value::Null);
    // The applicant sees no brand actions.
    assert_eq!(application["allowed_actions"], json!([]));
    assert_eq!(application["creator"]["id"], creator.user_id.to_string());
    assert_eq!(application["creator"]["username"], creator.username);
    assert_eq!(application["creator"]["niche"], "fashion");
    assert_eq!(application["creator"]["paid_only"], true);
    assert_eq!(application["creator"]["rates"]["reel_paisa"], 1_500_000);

    let (kind, title, link, params): (String, String, Option<String>, Option<Value>) =
        sqlx::query_as(
            "SELECT kind, title, link, params FROM notifications WHERE user_id = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(brand.user_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(kind, "application_received");
    assert!(title.starts_with("New application from "), "{title}");
    assert_eq!(
        link.as_deref(),
        Some(format!("/brand/campaigns/{id}").as_str())
    );
    let params = params.unwrap();
    assert_eq!(params["campaign_title"], "Winter shawl styling");
    assert_eq!(params["text"], "I style shawls.\n\nLahore based.");
    assert!(params["other_party"].is_string());

    // Once per campaign.
    app.apply(&creator.token, id, "Again!")
        .await
        .assert_problem(StatusCode::CONFLICT, "already_applied");
    assert_eq!(app.count("SELECT count(*) FROM applications").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn applying_needs_an_open_campaign_and_an_onboarded_creator(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let closed = app.campaign(&brand.token).await;
    patch_campaign(&app, &brand.token, closed, &json!({"status": "closed"})).await;
    let expired = app.campaign(&brand.token).await;
    set_deadline(&app, expired, -1).await;
    let due_today = app.campaign(&brand.token).await;
    set_deadline(&app, due_today, 0).await;
    let creator = app.onboarded_creator(0).await;

    app.apply(&creator.token, closed, "Hi")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.apply(&creator.token, expired, "Hi")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.apply(&creator.token, Uuid::now_v7(), "Hi")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let res = app.apply(&creator.token, due_today, "Hi").await;
    assert_eq!(res.status, StatusCode::CREATED);

    for pitch in ["   ", &"x".repeat(501)] {
        let res = app.apply(&creator.token, closed, pitch).await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], "pitch");
    }
    let newcomer = app.creator(1).await;
    app.apply(&newcomer.token, due_today, "Hi")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "onboarding_required");
    app.apply(&brand.token, due_today, "Hi")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(app.count("SELECT count(*) FROM applications").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn five_applications_a_month_or_thirty_with_a_creator_pass(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let mut campaigns = Vec::new();
    for n in 0..7 {
        campaigns.push(insert_campaign(&app, brand.user_id, &format!("Campaign {n}")).await);
    }
    let creator = app.onboarded_creator(0).await;
    for campaign in &campaigns[..5] {
        app.application(&creator.token, *campaign).await;
    }
    let res = app.apply(&creator.token, campaigns[5], "One more?").await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "quota_exceeded");
    let detail = res.json()["detail"].as_str().unwrap().to_owned();
    let resets = domain::calendar::display_date(next_month_start(today()));
    assert!(detail.contains("all 5 campaign applications"), "{detail}");
    assert!(detail.contains(&resets), "{detail}");
    assert!(detail.contains("Creator Pass"), "{detail}");
    // Already applied wins over the quota.
    app.apply(&creator.token, campaigns[0], "Again")
        .await
        .assert_problem(StatusCode::CONFLICT, "already_applied");
    let mine = my_applications(&app, &creator.token).await;
    assert_eq!(
        mine["quota"],
        json!({"used": 5, "limit": 5, "resets_on": next_month_start(today()).to_string()})
    );

    // A Creator Pass raises the limit to 30.
    app.grant_pass(creator.user_id, "creator_pass").await;
    app.application(&creator.token, campaigns[5]).await;
    let mine = my_applications(&app, &creator.token).await;
    assert_eq!(mine["quota"]["used"], 6);
    assert_eq!(mine["quota"]["limit"], 30);
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_quota_follows_the_karachi_calendar_month(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let creator = app.onboarded_creator(0).await;
    let month_began = karachi_midnight(month_start(today()));
    // Five applications a minute before this month began (Asia/Karachi) don't count...
    for n in 0..5 {
        let campaign = insert_campaign(&app, brand.user_id, &format!("Last month {n}")).await;
        insert_application(
            &app,
            campaign,
            creator.user_id,
            month_began - Duration::minutes(1),
        )
        .await;
    }
    assert_eq!(
        my_applications(&app, &creator.token).await["quota"]["used"],
        0
    );
    // ...three a minute after it began do.
    for n in 0..3 {
        let campaign = insert_campaign(&app, brand.user_id, &format!("This month {n}")).await;
        insert_application(
            &app,
            campaign,
            creator.user_id,
            month_began + Duration::minutes(1),
        )
        .await;
    }
    assert_eq!(
        my_applications(&app, &creator.token).await["quota"]["used"],
        3
    );
    let a = insert_campaign(&app, brand.user_id, "Fourth").await;
    let b = insert_campaign(&app, brand.user_id, "Fifth").await;
    let c = insert_campaign(&app, brand.user_id, "Sixth").await;
    app.application(&creator.token, a).await;
    app.application(&creator.token, b).await;
    app.apply(&creator.token, c, "Too many")
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "quota_exceeded");
    let mine = my_applications(&app, &creator.token).await;
    assert_eq!(mine["quota"]["used"], 5);
    assert_eq!(mine["total"], 10);
}

#[sqlx::test(migrations = "../../migrations")]
async fn applications_are_limited_to_thirty_an_hour(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.onboarded_creator(0).await;
    // Unknown campaigns still count towards the burst limit.
    for _ in 0..30 {
        app.apply(&creator.token, Uuid::now_v7(), "Hi")
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    let res = app.apply(&creator.token, Uuid::now_v7(), "Hi").await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
}

// ---------------------------------------------------------------- shortlist / reject

#[sqlx::test(migrations = "../../migrations")]
async fn shortlisting_and_rejecting_follow_the_rules(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, campaign, creator, application) = applied(&app).await;
    let other = app.campaign_brand("other", 0).await;

    decide(&app, &other.token, application, "shortlist")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    decide(&app, &creator.token, application, "shortlist")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    decide(&app, &brand.token, Uuid::now_v7(), "shortlist")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    let res = decide(&app, &brand.token, application, "shortlist").await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let shortlisted = res.json();
    assert_eq!(shortlisted["status"], "shortlisted");
    assert_eq!(shortlisted["allowed_actions"], json!(["reject", "offer"]));
    assert_eq!(shortlisted["creator"]["username"], creator.username);
    decide(&app, &brand.token, application, "shortlist")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    let (kind, link, params): (String, Option<String>, Option<Value>) = sqlx::query_as(
        "SELECT kind, link, params FROM notifications WHERE user_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(kind, "application_shortlisted");
    assert_eq!(
        link.as_deref(),
        Some(format!("/creator/campaigns/{campaign}").as_str())
    );
    let params = params.unwrap();
    assert_eq!(params["campaign_title"], "Winter shawl styling");
    assert_eq!(params["other_party"], "Chai Co.");

    let rejected = decide(&app, &brand.token, application, "reject")
        .await
        .json();
    assert_eq!(rejected["status"], "rejected");
    assert_eq!(rejected["allowed_actions"], json!([]));
    assert_eq!(
        app.notification_kinds(creator.user_id).await[0].0,
        "application_rejected"
    );
    for action in ["reject", "shortlist"] {
        decide(&app, &brand.token, application, action)
            .await
            .assert_problem(StatusCode::CONFLICT, "invalid_state");
    }
    offer_from(&app, &brand.token, application, &offer_body("ignored"))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    // The brand's list with a status filter.
    let page = app
        .call(
            ApiRequest::get(&format!(
                "/api/v1/campaigns/{campaign}/applications?status=rejected,pending"
            ))
            .cookie(&brand.token),
        )
        .await
        .json();
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["status"], "rejected");
    assert_eq!(page["items"][0]["pitch"], "I make shawl reels in Lahore.");
    assert!(page["items"][0]["creator"]["followers_count"].is_number());
    let pending = app
        .call(
            ApiRequest::get(&format!(
                "/api/v1/campaigns/{campaign}/applications?status=pending"
            ))
            .cookie(&brand.token),
        )
        .await
        .json();
    assert_eq!(pending["total"], 0);
    app.call(
        ApiRequest::get(&format!(
            "/api/v1/campaigns/{campaign}/applications?status=won"
        ))
        .cookie(&brand.token),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.call(
        ApiRequest::get(&format!("/api/v1/campaigns/{campaign}/applications")).cookie(&other.token),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.call(
        ApiRequest::get(&format!("/api/v1/campaigns/{campaign}/applications"))
            .cookie(&creator.token),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}

// ---------------------------------------------------------------- offers from applications

#[sqlx::test(migrations = "../../migrations")]
async fn an_application_becomes_an_offer(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, campaign, creator, application) = applied(&app).await;
    decide(&app, &brand.token, application, "shortlist").await;
    let someone_else = app.onboarded_creator(1).await;
    let creator_email = common::unique_email("applicant");
    app.verify_email_as(creator.user_id, &creator_email).await;

    // `creator_username` is ignored: the applicant gets the offer.
    let res = offer_from(
        &app,
        &brand.token,
        application,
        &offer_body(&someone_else.username),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    let deal_id = id_of(&deal);
    assert_eq!(deal["status"], "offered");
    assert_eq!(deal["campaign_id"], campaign.to_string());
    assert_eq!(deal["creator"]["id"], creator.user_id.to_string());
    assert_eq!(deal["viewer_role"], "brand");
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(deal_id, "offer_hold").await, 1);
    assert_eq!(
        application_row(&app, application).await,
        ("converted".to_owned(), Some(deal_id))
    );
    let params: Option<Value> = sqlx::query_scalar(
        "SELECT params FROM notifications WHERE user_id = $1 AND kind = 'offer_received'",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(params.unwrap()["campaign_title"], "Winter shawl styling");
    // Same email as any offer.
    let emails = app.emails_to(&creator_email).await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].text_body.contains("Winter lawn launch"));
    assert_eq!(
        app.count("SELECT count(*) FROM deals WHERE creator_id IS NOT NULL")
            .await,
        1
    );

    // The creator sees the offer and the converted application.
    let offers = app
        .call(ApiRequest::get("/api/v1/deals?status=offered").cookie(&creator.token))
        .await
        .json();
    assert_eq!(offers["total"], 1);
    assert_eq!(offers["items"][0]["id"], deal_id.to_string());
    let mine = my_applications(&app, &creator.token).await;
    assert_eq!(mine["items"][0]["status"], "converted");
    assert_eq!(mine["items"][0]["deal_id"], deal_id.to_string());
    let view = get_campaign(&app, &brand.token, campaign).await.json();
    assert_eq!(view["applicant_counts"]["converted"], 1);
    let creator_view = get_campaign(&app, &creator.token, campaign).await.json();
    assert_eq!(creator_view["my_application_status"], "converted");
    assert_eq!(
        creator_view["my_application"]["deal_id"],
        deal_id.to_string()
    );

    // Final: no second offer, no rejection.
    offer_from(&app, &brand.token, application, &offer_body("x"))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    decide(&app, &brand.token, application, "reject")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(app.sparks(brand.user_id).await, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn offers_from_applications_keep_the_offer_rules(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let campaign = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let application = app.application(&creator.token, campaign).await;
    let unchanged = || async { application_row(&app, application).await };

    // No Sparks: 402, nothing changes.
    offer_from(&app, &brand.token, application, &offer_body("x"))
        .await
        .assert_problem(StatusCode::PAYMENT_REQUIRED, "insufficient_sparks");
    assert_eq!(unchanged().await, ("pending".to_owned(), None));
    assert_eq!(app.count("SELECT count(*) FROM deals").await, 0);
    assert_eq!(app.sparks(brand.user_id).await, 0);

    app.grant_sparks(brand.user_id, 2).await;
    // Paid-only creators get no barter offers.
    let barter = with(
        offer_body("x"),
        &json!({"compensation": "barter", "amount_paisa": null, "product_details": "Two shawls"}),
    );
    offer_from(&app, &brand.token, application, &barter)
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "creator_paid_only");
    // Validation: 422 with field errors.
    let res = offer_from(&app, &brand.token, application, &json!({"title": "x"})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert!(
        res.json()["errors"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["field"] != "creator_username")
    );
    // One open offer per creator.
    app.offer(&brand.token, &creator.username).await;
    offer_from(&app, &brand.token, application, &offer_body("x"))
        .await
        .assert_problem(StatusCode::CONFLICT, "duplicate_open_offer");
    assert_eq!(unchanged().await, ("pending".to_owned(), None));
    assert_eq!(app.sparks(brand.user_id).await, 1);

    // Someone else's application: 404; a creator: 403.
    let other = app.campaign_brand("other", 5).await;
    offer_from(&app, &other.token, application, &offer_body("x"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    offer_from(&app, &creator.token, application, &offer_body("x"))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(unchanged().await, ("pending".to_owned(), None));
}

// ---------------------------------------------------------------- GET /me/applications

#[sqlx::test(migrations = "../../migrations")]
async fn creators_list_their_applications_with_the_quota(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let first = app.campaign(&brand.token).await;
    let second = app
        .post_campaign(
            &brand.token,
            &with(
                campaign_body(),
                &json!({"title": "Barter in Karachi", "city": "karachi", "compensation": "barter", "budget_per_creator_paisa": null, "product_details": "Two shawls"}),
            ),
        )
        .await;
    let second = id_of(&second.json());
    let creator = app.onboarded_creator(0).await;
    let empty = my_applications(&app, &creator.token).await;
    assert_eq!(empty["total"], 0);
    assert_eq!(
        empty["quota"],
        json!({"used": 0, "limit": 5, "resets_on": next_month_start(today()).to_string()})
    );

    app.application(&creator.token, first).await;
    let newest = app.application(&creator.token, second).await;
    patch_campaign(&app, &brand.token, second, &json!({"status": "closed"})).await;
    let mine = my_applications(&app, &creator.token).await;
    assert_eq!(mine["total"], 2);
    assert_eq!(
        (mine["page"].as_i64(), mine["per_page"].as_i64()),
        (Some(1), Some(20))
    );
    assert_eq!(mine["quota"]["used"], 2);
    let item = &mine["items"][0];
    assert_eq!(item["id"], newest.to_string());
    assert_eq!(item["status"], "pending");
    assert_eq!(item["pitch"], "I make shawl reels in Lahore.");
    assert_eq!(item["deal_id"], Value::Null);
    assert_eq!(item["campaign"]["id"], second.to_string());
    assert_eq!(item["campaign"]["title"], "Barter in Karachi");
    assert_eq!(item["campaign"]["status"], "closed");
    assert_eq!(item["campaign"]["is_open"], false);
    assert_eq!(item["campaign"]["compensation"], "barter");
    assert_eq!(item["campaign"]["brand"]["brand_name"], "Chai Co.");
    assert_eq!(mine["items"][1]["campaign"]["is_open"], true);

    let paged = app
        .call(ApiRequest::get("/api/v1/me/applications?per_page=1&page=2").cookie(&creator.token))
        .await
        .json();
    assert_eq!(paged["items"].as_array().unwrap().len(), 1);
    assert_eq!(paged["items"][0]["campaign"]["id"], first.to_string());
    app.call(ApiRequest::get("/api/v1/me/applications?page=0").cookie(&creator.token))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.call(ApiRequest::get("/api/v1/me/applications").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}
