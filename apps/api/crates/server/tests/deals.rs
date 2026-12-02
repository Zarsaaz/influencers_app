//! Offers and deal actions (SPEC §4, §9): sending offers (Sparks, rules, validation,
//! rate limit), reading deals, accept/decline/withdraw/cancel with their refund rules,
//! and authorization (other users 404, wrong side 409).

mod common;

use axum::http::StatusCode;
use common::{ApiRequest, TestApp, offer_body, spawn_app, unique_email};
use serde_json::{Value, json};
use server::rate_limit;
use sqlx::PgPool;
use uuid::Uuid;

/// A brand with 3 Sparks and an onboarded (paid-only) creator.
async fn parties(app: &TestApp) -> (common::SignedIn, common::Creator) {
    let brand = app.brand_with_sparks("brand", 3).await;
    let creator = app.onboarded_creator(0).await;
    (brand, creator)
}

async fn count(app: &TestApp, sql: &'static str) -> i64 {
    app.count(sql).await
}

fn with(mut body: Value, changes: &Value) -> Value {
    for (key, value) in changes.as_object().expect("object") {
        body[key] = value.clone();
    }
    body
}

// ---------------------------------------------------------------- sending offers

#[sqlx::test(migrations = "../../migrations")]
async fn sending_an_offer_takes_a_spark_and_tells_the_creator(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;

    let res = app
        .send_offer(
            &brand.token,
            &offer_body(&format!("@{}", creator.username.to_uppercase())),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    let id: Uuid = deal["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(deal["status"], "offered");
    assert_eq!(deal["viewer_role"], "brand");
    assert_eq!(deal["title"], "Winter lawn launch");
    assert_eq!(deal["brief"], "Show the new prints.\nTag us in every post.");
    assert_eq!(deal["compensation"], "paid");
    assert_eq!(deal["amount_paisa"], 2_500_000);
    assert_eq!(deal["product_details"], Value::Null);
    assert_eq!(
        deal["deliverables"],
        json!([
            {"kind": "reel", "count": 1, "notes": "30-60 seconds"},
            {"kind": "story", "count": 2, "notes": null}
        ])
    );
    assert_eq!(deal["allowed_actions"], json!(["withdraw"]));
    assert_eq!(deal["chat"], json!({"open": false, "read_only": false}));
    assert_eq!(deal["timeline"].as_array().unwrap().len(), 1);
    assert_eq!(deal["timeline"][0]["status"], "offered");
    assert_eq!(deal["creator"]["username"], creator.username);
    assert_eq!(deal["creator"]["id"], creator.user_id.to_string());
    assert_eq!(deal["brand"]["id"], brand.user_id.to_string());
    assert_eq!(deal["brand"]["brand_name"], "Chai Co.");
    assert_eq!(deal["brand"]["verified"], false);
    assert_eq!(
        deal["brand"]["pays_on_time"],
        json!({"score": null, "paid_count": 0, "label": "new"})
    );
    // Expires 72h after it was sent.
    let created = time::OffsetDateTime::parse(
        deal["created_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let expires = time::OffsetDateTime::parse(
        deal["expires_at"].as_str().unwrap(),
        &time::format_description::well_known::Rfc3339,
    )
    .unwrap();
    let lifetime = expires - created;
    assert!(
        (lifetime - time::Duration::hours(72)).abs() < time::Duration::seconds(5),
        "{lifetime}"
    );

    // 1 Spark held, through the ledger.
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(id, "offer_hold").await, 1);

    // The creator is notified, in-app and by email (their email is verified).
    assert_eq!(
        app.notification_kinds(creator.user_id).await,
        [("offer_received".to_owned(), false)]
    );
    let emails = app.emails_to(&creator_email).await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].subject.contains("New offer from Chai Co."));
    assert!(
        emails[0]
            .text_body
            .contains(&format!("/creator/deals/{id}"))
    );
    assert!(emails[0].text_body.contains("Rs 25,000"));
    assert!(!emails[0].text_body.contains("Rs 25,000.00"));

    // The creator sees it too, with their own actions.
    let seen = app.get_deal(&creator.token, id).await;
    assert_eq!(seen.status, StatusCode::OK);
    let seen = seen.json();
    assert_eq!(seen["viewer_role"], "creator");
    assert_eq!(seen["allowed_actions"], json!(["accept", "decline"]));
}

#[sqlx::test(migrations = "../../migrations")]
async fn creators_without_a_verified_email_get_no_offer_email(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let address = unique_email("unverified");
    sqlx::query("UPDATE users SET email = $2::text::citext WHERE id = $1")
        .bind(creator.user_id)
        .bind(&address)
        .execute(&app.db)
        .await
        .unwrap();
    app.offer(&brand.token, &creator.username).await;
    assert!(app.emails_to(&address).await.is_empty());
    assert_eq!(app.notification_kinds(creator.user_id).await.len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_verified_brands_send_offers(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.onboarded_creator(0).await;
    let body = offer_body(&creator.username);

    let unverified = app.signup("unverified").await;
    app.grant_sparks(unverified.user_id, 5).await;
    app.send_offer(&unverified.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "email_unverified");

    app.send_offer(&creator.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    let admin = app.admin().await;
    app.send_offer(&admin.token, &body)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(ApiRequest::post("/api/v1/deals").json(&body))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // CSRF: a write without our Origin.
    app.call(
        ApiRequest::post("/api/v1/deals")
            .cookie(&unverified.token)
            .origin(None)
            .json(&body),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn no_spark_no_offer(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("broke", 0).await;
    let creator = app.onboarded_creator(0).await;
    app.send_offer(&brand.token, &offer_body(&creator.username))
        .await
        .assert_problem(StatusCode::PAYMENT_REQUIRED, "insufficient_sparks");
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 0);
    assert_eq!(count(&app, "SELECT count(*) FROM spark_ledger").await, 0);
    assert_eq!(count(&app, "SELECT count(*) FROM notifications").await, 0);
    assert_eq!(app.sparks(brand.user_id).await, 0);

    // With exactly one Spark the first offer goes out, the second (to someone else)
    // is refused.
    app.grant_sparks(brand.user_id, 1).await;
    app.offer(&brand.token, &creator.username).await;
    let other = app.onboarded_creator(1).await;
    app.send_offer(&brand.token, &offer_body(&other.username))
        .await
        .assert_problem(StatusCode::PAYMENT_REQUIRED, "insufficient_sparks");
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 1);
    assert_eq!(app.sparks(brand.user_id).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn paid_only_creators_refuse_barter(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let barter = with(
        offer_body(&creator.username),
        &json!({"compensation": "barter", "amount_paisa": null, "product_details": "Two lawn suits"}),
    );
    app.send_offer(&brand.token, &barter)
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "creator_paid_only");
    assert_eq!(app.sparks(brand.user_id).await, 3);
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 0);

    // Paid + product is fine.
    let both = with(
        offer_body(&creator.username),
        &json!({"compensation": "paid_plus_product", "product_details": "One lawn suit"}),
    );
    let res = app.send_offer(&brand.token, &both).await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.json()["product_details"], "One lawn suit");

    // A creator open to barter takes it.
    let open = app.creator(1).await;
    let res = app
        .call(
            ApiRequest::new(axum::http::Method::PATCH, "/api/v1/me/creator-profile")
                .cookie(&open.token)
                .json(&json!({"niche": "food", "city": "karachi", "paid_only": false})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let barter = with(barter, &json!({"creator_username": open.username}));
    let res = app.send_offer(&brand.token, &barter).await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    assert_eq!(res.json()["amount_paisa"], Value::Null);
}

#[sqlx::test(migrations = "../../migrations")]
async fn one_open_offer_per_creator(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let first = app.offer(&brand.token, &creator.username).await;
    app.send_offer(&brand.token, &offer_body(&creator.username))
        .await
        .assert_problem(StatusCode::CONFLICT, "duplicate_open_offer");
    // Nothing charged for the refused one.
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 1);

    // Another brand may still make an offer.
    let other = app.brand_with_sparks("other", 1).await;
    app.offer(&other.token, &creator.username).await;

    // Once declined, a new offer is allowed.
    let res = app
        .deal_action(&creator.token, first, "decline", Some(&json!({})))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    app.offer(&brand.token, &creator.username).await;
    assert_eq!(app.sparks(brand.user_id).await, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn offers_need_an_active_onboarded_creator(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 3).await;

    app.send_offer(&brand.token, &offer_body("nobody.here"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    let fresh = app.creator(1).await; // signed in, never onboarded
    app.send_offer(&brand.token, &offer_body(&fresh.username))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    let suspended = app.onboarded_creator(2).await;
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(suspended.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    app.send_offer(&brand.token, &offer_body(&suspended.username))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    assert_eq!(app.sparks(brand.user_id).await, 3);
    assert_eq!(count(&app, "SELECT count(*) FROM deals").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn offers_are_validated(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let base = offer_body(&creator.username);
    let today = domain::calendar::karachi_date(time::OffsetDateTime::now_utc());
    let day = |n: i64| (today + time::Duration::days(n)).to_string();

    // Everything missing: every required field is reported at once.
    let res = app.send_offer(&brand.token, &json!({})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let fields: Vec<String> = res.json()["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap().to_owned())
        .collect();
    for field in [
        "creator_username",
        "title",
        "brief",
        "compensation",
        "deadline",
        "payment_due",
        "deliverables",
    ] {
        assert!(fields.iter().any(|f| f == field), "{field} in {fields:?}");
    }

    for (change, field) in [
        (
            json!({"creator_username": "not a handle"}),
            "creator_username",
        ),
        (json!({"title": "ab"}), "title"),
        (json!({"title": "t".repeat(121)}), "title"),
        (json!({"brief": "b".repeat(4001)}), "brief"),
        (json!({"brief": "bad\u{0}brief"}), "brief"),
        (json!({"deliverables": []}), "deliverables"),
        (
            json!({"deliverables": vec![json!({"kind": "reel", "count": 1}); 11]}),
            "deliverables",
        ),
        (
            json!({"deliverables": [{"kind": "tiktok", "count": 1}]}),
            "deliverables[0].kind",
        ),
        (
            json!({"deliverables": [{"kind": "reel", "count": 11}]}),
            "deliverables[0].count",
        ),
        (
            json!({"deliverables": [{"kind": "reel", "count": 0}]}),
            "deliverables[0].count",
        ),
        (
            json!({"deliverables": [{"kind": "post", "count": 1, "notes": "n".repeat(201)}]}),
            "deliverables[0].notes",
        ),
        (json!({"compensation": "cash"}), "compensation"),
        (json!({"amount_paisa": null}), "amount_paisa"),
        (json!({"amount_paisa": 0}), "amount_paisa"),
        (json!({"amount_paisa": 10_000_001}), "amount_paisa"),
        (json!({"product_details": "A suit"}), "product_details"),
        (json!({"compensation": "barter"}), "amount_paisa"),
        (
            json!({"compensation": "barter", "amount_paisa": null}),
            "product_details",
        ),
        (
            json!({"compensation": "paid_plus_product", "product_details": "p".repeat(501)}),
            "product_details",
        ),
        (
            json!({"deadline": day(0), "payment_due": day(5)}),
            "deadline",
        ),
        (
            json!({"deadline": day(181), "payment_due": day(181)}),
            "deadline",
        ),
        (json!({"deadline": "31-12-2026"}), "deadline"),
        (
            json!({"deadline": day(10), "payment_due": day(9)}),
            "payment_due",
        ),
        (
            json!({"deadline": day(10), "payment_due": day(101)}),
            "payment_due",
        ),
    ] {
        let res = app
            .send_offer(&brand.token, &with(base.clone(), &change))
            .await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        let body = res.json();
        assert!(
            body["errors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["field"] == field),
            "{change} should fail on {field}: {body}"
        );
    }
    // Wrong JSON types are 422 `invalid_body`.
    app.send_offer(
        &brand.token,
        &with(base.clone(), &json!({"amount_paisa": "lots"})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");

    // The edges are accepted.
    let res = app
        .send_offer(
            &brand.token,
            &with(
                base,
                &json!({"deadline": day(1), "payment_due": day(91), "amount_paisa": 10_000_000}),
            ),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    // Nothing was charged for the invalid attempts.
    assert_eq!(app.sparks(brand.user_id).await, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn offers_are_rate_limited_per_brand(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let subject = brand.user_id.to_string();
    for _ in 0..rate_limit::OFFER_BRAND.max_requests {
        app.state
            .rate_limiter
            .check(&rate_limit::OFFER_BRAND, &subject)
            .await
            .unwrap();
    }
    let res = app
        .send_offer(&brand.token, &offer_body(&creator.username))
        .await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    assert_eq!(app.sparks(brand.user_id).await, 3);
    assert_eq!(rate_limit::OFFER_BRAND.max_requests, 20);
    assert_eq!(
        rate_limit::OFFER_BRAND.on_backend_error,
        rate_limit::FailureMode::Closed
    );
}

// ---------------------------------------------------------------- reading deals

#[sqlx::test(migrations = "../../migrations")]
async fn deal_lists_are_scoped_filtered_and_sorted(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, first_creator) = parties(&app).await;
    let second_creator = app.onboarded_creator(1).await;
    let older = app.offer(&brand.token, &first_creator.username).await;
    let newer = app.offer(&brand.token, &second_creator.username).await;
    let stranger = app.brand_with_sparks("stranger", 1).await;

    let list = |token: String, query: &'static str| {
        let app = &app;
        async move {
            let res = app
                .call(ApiRequest::get(&format!("/api/v1/deals{query}")).cookie(&token))
                .await;
            assert_eq!(
                res.status,
                StatusCode::OK,
                "{}",
                String::from_utf8_lossy(&res.body)
            );
            res.json()
        }
    };
    let ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| d["id"].as_str().unwrap().to_owned())
            .collect()
    };

    let page = list(brand.token.clone(), "").await;
    assert_eq!(page["total"], 2);
    assert_eq!(ids(&page), [newer.to_string(), older.to_string()]);
    let item = &page["items"][0];
    assert_eq!(item["viewer_role"], "brand");
    assert_eq!(item["status"], "offered");
    assert_eq!(item["allowed_actions"], json!(["withdraw"]));
    assert_eq!(item["creator"]["username"], second_creator.username);
    assert_eq!(item["brand"]["brand_name"], "Chai Co.");
    assert!(item["last_activity_at"].is_string());

    // Each creator sees only their own deal.
    let page = list(first_creator.token.clone(), "").await;
    assert_eq!(ids(&page), [older.to_string()]);
    assert_eq!(
        page["items"][0]["allowed_actions"],
        json!(["accept", "decline"])
    );
    // Another brand sees nothing.
    assert_eq!(list(stranger.token.clone(), "").await["total"], 0);

    // Activity sorts: accepting and chatting moves the older deal up.
    let res = app
        .deal_action(&first_creator.token, older, "accept", None)
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let page = list(brand.token.clone(), "").await;
    assert_eq!(ids(&page), [older.to_string(), newer.to_string()]);

    // Status filters (comma-separated).
    let page = list(brand.token.clone(), "?status=accepted").await;
    assert_eq!(ids(&page), [older.to_string()]);
    let page = list(
        brand.token.clone(),
        "?status=offered,accepted&per_page=1&page=2",
    )
    .await;
    assert_eq!(page["total"], 2);
    assert_eq!(page["per_page"], 1);
    assert_eq!(ids(&page).len(), 1);
    assert_eq!(
        list(brand.token.clone(), "?status=declined").await["total"],
        0
    );

    app.call(ApiRequest::get("/api/v1/deals?status=nope").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.call(ApiRequest::get("/api/v1/deals?per_page=51").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let admin = app.admin().await;
    app.call(ApiRequest::get("/api/v1/deals").cookie(&admin.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.get("/api/v1/deals")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_participants_see_a_deal(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    let other_brand = app.brand_with_sparks("other", 1).await;
    let other_creator = app.onboarded_creator(1).await;

    for token in [&other_brand.token, &other_creator.token] {
        app.get_deal(token, id)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
        for action in ["accept", "decline", "withdraw", "cancel"] {
            app.deal_action(token, id, action, Some(&json!({"reason": "x"})))
                .await
                .assert_problem(StatusCode::NOT_FOUND, "not_found");
        }
        app.call(ApiRequest::get(&format!("/api/v1/deals/{id}/messages")).cookie(token))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
        app.post_message(token, id, "hello")
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    // Unknown and malformed ids look the same.
    app.get_deal(&brand.token, Uuid::now_v7())
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.call(ApiRequest::get("/api/v1/deals/not-a-uuid").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Admins use the admin endpoints.
    let admin = app.admin().await;
    app.get_deal(&admin.token, id)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    // Nothing changed.
    assert_eq!(app.deal_status(id).await, "offered");
    assert_eq!(app.sparks(brand.user_id).await, 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn pays_on_time_is_new_until_two_paid_deals(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    let pays = |deal: Value| deal["brand"]["pays_on_time"].clone();
    assert_eq!(
        pays(app.get_deal(&creator.token, id).await.json()),
        json!({"score": null, "paid_count": 0, "label": "new"})
    );

    // Two paid deals (one on time, one late) give a score.
    for (title, paid_offset_days) in [("Paid on time", 0), ("Paid late", 3)] {
        sqlx::query(
            r#"
            INSERT INTO deals (id, brand_id, creator_id, title, brief, deliverables, compensation,
                               amount_paisa, deadline, payment_due, status, expires_at,
                               accepted_at, paid_marked_at)
            VALUES ($1, $2, $3, $4, 'Brief', '[{"kind":"reel","count":1}]', 'paid', 100,
                    current_date - 10, current_date - 5, 'paid', now(), now(),
                    (current_date - 5 + $5::int)::timestamp AT TIME ZONE 'Asia/Karachi' + interval '12 hours')
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(brand.user_id)
        .bind(creator.user_id)
        .bind(title)
        .bind(paid_offset_days)
        .execute(&app.db)
        .await
        .unwrap();
    }
    assert_eq!(
        pays(app.get_deal(&creator.token, id).await.json()),
        json!({"score": 50, "paid_count": 2, "label": "score"})
    );
}

// ---------------------------------------------------------------- actions

#[sqlx::test(migrations = "../../migrations")]
async fn accepting_keeps_the_spark_and_opens_the_chat(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    let res = app.deal_action(&creator.token, id, "accept", None).await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    assert_eq!(deal["status"], "accepted");
    assert!(deal["accepted_at"].is_string());
    assert_eq!(deal["closed_at"], Value::Null);
    assert_eq!(deal["chat"], json!({"open": true, "read_only": false}));
    assert_eq!(deal["allowed_actions"], json!(["submit", "dispute"]));
    let timeline: Vec<&str> = deal["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["status"].as_str().unwrap())
        .collect();
    assert_eq!(timeline, ["offered", "accepted"]);
    let brand_view = app.get_deal(&brand.token, id).await.json();
    assert_eq!(brand_view["allowed_actions"], json!(["cancel", "dispute"]));

    // The Spark stays spent.
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 0);
    // The brand hears about it (in-app and by email).
    assert_eq!(
        app.notification_kinds(brand.user_id).await,
        [("offer_accepted".to_owned(), false)]
    );
    let emails = app.emails_to(&brand.email).await;
    let accepted: Vec<_> = emails
        .iter()
        .filter(|e| e.subject.contains("accepted your offer"))
        .collect();
    assert_eq!(accepted.len(), 1);
    assert!(
        accepted[0]
            .text_body
            .contains(&format!("/brand/deals/{id}"))
    );

    // Accepting again is a state error.
    app.deal_action(&creator.token, id, "accept", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
}

#[sqlx::test(migrations = "../../migrations")]
async fn declining_refunds_the_spark(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    assert_eq!(app.sparks(brand.user_id).await, 2);

    // The reason is validated.
    app.deal_action(
        &creator.token,
        id,
        "decline",
        Some(&json!({"reason": "r".repeat(501)})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let res = app
        .deal_action(
            &creator.token,
            id,
            "decline",
            Some(&json!({"reason": "  Fully   booked this month "})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    assert_eq!(deal["status"], "declined");
    assert_eq!(deal["decline_reason"], "Fully booked this month");
    assert!(deal["closed_at"].is_string());
    assert_eq!(deal["allowed_actions"], json!([]));
    assert_eq!(deal["timeline"][1]["status"], "declined");

    assert_eq!(app.sparks(brand.user_id).await, 3);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 1);
    assert_eq!(
        app.notification_kinds(brand.user_id).await,
        [("offer_declined".to_owned(), false)]
    );
    let emails = app.emails_to(&brand.email).await;
    let declined: Vec<_> = emails
        .iter()
        .filter(|e| e.subject.contains("declined your offer"))
        .collect();
    assert_eq!(declined.len(), 1);
    assert!(declined[0].text_body.contains("Fully booked this month"));

    // Closed: nothing else applies, and no second refund.
    for action in ["accept", "decline", "withdraw", "cancel"] {
        let actor = if action == "withdraw" || action == "cancel" {
            &brand.token
        } else {
            &creator.token
        };
        app.deal_action(actor, id, action, Some(&json!({"reason": "again"})))
            .await
            .assert_problem(StatusCode::CONFLICT, "invalid_state");
    }
    assert_eq!(app.sparks(brand.user_id).await, 3);
    // A decline without a body works too.
    let second = app.offer(&brand.token, &creator.username).await;
    let res = app
        .deal_action(&creator.token, second, "decline", Some(&json!({})))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json()["decline_reason"], Value::Null);
}

#[sqlx::test(migrations = "../../migrations")]
async fn withdrawing_refunds_the_spark(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    let res = app.deal_action(&brand.token, id, "withdraw", None).await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    assert_eq!(deal["status"], "withdrawn");
    assert!(deal["closed_at"].is_string());
    assert_eq!(app.sparks(brand.user_id).await, 3);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 1);
    assert_eq!(
        app.notification_kinds(creator.user_id).await,
        [
            ("offer_withdrawn".to_owned(), false),
            ("offer_received".to_owned(), false)
        ]
    );
    app.deal_action(&brand.token, id, "withdraw", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(app.sparks(brand.user_id).await, 3);
}

#[sqlx::test(migrations = "../../migrations")]
async fn cancelling_an_accepted_deal_does_not_refund(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    // Only accepted deals can be cancelled.
    app.deal_action(
        &brand.token,
        id,
        "cancel",
        Some(&json!({"reason": "Changed plans"})),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(
        app.deal_action(&creator.token, id, "accept", None)
            .await
            .status,
        StatusCode::OK
    );
    // An accepted deal can't be withdrawn.
    app.deal_action(&brand.token, id, "withdraw", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // A reason is required.
    app.deal_action(&brand.token, id, "cancel", Some(&json!({})))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.deal_action(&brand.token, id, "cancel", Some(&json!({"reason": "   "})))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let res = app
        .deal_action(
            &brand.token,
            id,
            "cancel",
            Some(&json!({"reason": "The campaign was postponed."})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    assert_eq!(deal["status"], "cancelled");
    assert_eq!(deal["cancel_reason"], "The campaign was postponed.");
    assert!(deal["closed_at"].is_string());
    assert_eq!(deal["chat"], json!({"open": true, "read_only": true}));
    let timeline: Vec<&str> = deal["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["status"].as_str().unwrap())
        .collect();
    assert_eq!(timeline, ["offered", "accepted", "cancelled"]);

    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 0);
    let kinds = app.notification_kinds(creator.user_id).await;
    assert_eq!(kinds[0], ("deal_cancelled".to_owned(), false));
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_wrong_side_gets_invalid_state(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    // The brand can't accept or decline its own offer; the creator can't withdraw it.
    app.deal_action(&brand.token, id, "accept", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&brand.token, id, "decline", Some(&json!({})))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&creator.token, id, "withdraw", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(
        app.deal_action(&creator.token, id, "accept", None)
            .await
            .status,
        StatusCode::OK
    );
    // The creator can't cancel.
    app.deal_action(&creator.token, id, "cancel", Some(&json!({"reason": "No"})))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(app.deal_status(id).await, "accepted");
    assert_eq!(app.sparks(brand.user_id).await, 2);
}
