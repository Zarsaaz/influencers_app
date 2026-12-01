//! The deal room around an offer (SPEC §4, §9, §10): the 72h expiry job and its dev
//! trigger, the chat, and the notifications API.

mod common;

use axum::http::StatusCode;
use common::{ApiRequest, TestApp, deployed_config, spawn_app, spawn_app_with_config};
use serde_json::{Value, json};
use server::jobs::{self, Job};
use server::rate_limit;
use sqlx::PgPool;
use uuid::Uuid;

async fn parties(app: &TestApp) -> (common::SignedIn, common::Creator) {
    let brand = app.brand_with_sparks("brand", 3).await;
    let creator = app.onboarded_creator(0).await;
    (brand, creator)
}

/// An accepted deal between a fresh brand and creator.
async fn accepted_deal(app: &TestApp) -> (common::SignedIn, common::Creator, Uuid) {
    let (brand, creator) = parties(app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    let res = app.deal_action(&creator.token, id, "accept", None).await;
    assert_eq!(res.status, StatusCode::OK);
    (brand, creator, id)
}

async fn force_expire(app: &TestApp, token: &str, id: Uuid) -> common::TestResponse {
    app.call(ApiRequest::post(&format!("/api/v1/dev/deals/{id}/force-expire")).cookie(token))
        .await
}

async fn run_expiry(app: &TestApp) -> Value {
    let res = app
        .call(ApiRequest::post("/api/v1/dev/jobs/expire_offers/run"))
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

// ---------------------------------------------------------------- expiry

#[sqlx::test(migrations = "../../migrations")]
async fn expired_offers_are_refunded_once(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    let fresh = app
        .offer(&brand.token, &app.onboarded_creator(1).await.username)
        .await;
    assert_eq!(app.sparks(brand.user_id).await, 1);

    // Nothing is due yet.
    let report = run_expiry(&app).await;
    assert_eq!(report["ran"], true);
    assert_eq!(report["processed"], 0);

    assert_eq!(
        force_expire(&app, &brand.token, id).await.status,
        StatusCode::NO_CONTENT
    );
    // Past its expiry, the offer can't be acted on any more (the job closes it).
    app.deal_action(&creator.token, id, "accept", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&brand.token, id, "withdraw", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(
        app.get_deal(&creator.token, id).await.json()["allowed_actions"],
        json!([])
    );

    let report = run_expiry(&app).await;
    assert_eq!(report["job"], "expire_offers");
    assert_eq!(report["processed"], 1);
    assert_eq!(report["succeeded"], 1);
    assert_eq!(report["failed"], 0);
    let deal = app.get_deal(&brand.token, id).await.json();
    assert_eq!(deal["status"], "expired");
    assert!(deal["closed_at"].is_string());
    assert_eq!(deal["timeline"][1]["status"], "expired");
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 1);
    // The other offer is untouched.
    assert_eq!(app.deal_status(fresh).await, "offered");

    // Both sides are told; the brand also by email.
    assert_eq!(
        app.notification_kinds(brand.user_id).await,
        [("offer_expired".to_owned(), false)]
    );
    assert_eq!(
        app.notification_kinds(creator.user_id).await[0],
        ("offer_expired".to_owned(), false)
    );
    let emails = app.emails_to(&brand.email).await;
    assert_eq!(
        emails
            .iter()
            .filter(|e| e.subject.contains("expired"))
            .count(),
        1
    );

    // Running again changes nothing.
    let report = run_expiry(&app).await;
    assert_eq!(report["processed"], 0);
    assert_eq!(app.sparks(brand.user_id).await, 2);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 1);
    // A new offer to the same creator is possible again.
    app.offer(&brand.token, &creator.username).await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn expiry_skips_offers_an_action_is_holding(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;
    assert_eq!(
        force_expire(&app, &creator.token, id).await.status,
        StatusCode::NO_CONTENT
    );

    // An API action holds the row lock: the job skips the offer instead of waiting.
    let mut action = app.db.begin().await.unwrap();
    sqlx::query("SELECT id FROM deals WHERE id = $1 FOR UPDATE")
        .bind(id)
        .execute(&mut *action)
        .await
        .unwrap();
    let report = jobs::run(&app.state, Job::ExpireOffers).await.unwrap();
    assert_eq!(report.processed, 1);
    assert_eq!(report.succeeded, 0);
    assert_eq!(report.failed, 0);
    action.rollback().await.unwrap();
    assert_eq!(app.deal_status(id).await, "offered");

    let report = jobs::run(&app.state, Job::ExpireOffers).await.unwrap();
    assert_eq!(report.succeeded, 1);
    assert_eq!(app.deal_status(id).await, "expired");
    assert_eq!(app.sparks(brand.user_id).await, 3);
}

#[sqlx::test(migrations = "../../migrations")]
async fn accept_racing_expiry_has_one_outcome(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("racer", 5).await;
    for index in 0_u64..4 {
        let creator = app.onboarded_creator(usize::try_from(index).unwrap()).await;
        let id = app.offer(&brand.token, &creator.username).await;
        // Expire right around now, so the job and the accept race for it.
        sqlx::query(
            "UPDATE deals SET expires_at = now() + interval '30 milliseconds' WHERE id = $1",
        )
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(index * 10)).await;
        let (accept, _job) =
            tokio::join!(app.deal_action(&creator.token, id, "accept", None), async {
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                jobs::run(&app.state, Job::ExpireOffers).await.unwrap()
            });
        // Settle any expiry the racing run skipped.
        jobs::run(&app.state, Job::ExpireOffers).await.unwrap();
        let status = app.deal_status(id).await;
        let refunds = app.deal_ledger_rows(id, "offer_refund").await;
        match status.as_str() {
            "accepted" => {
                assert_eq!(accept.status, StatusCode::OK);
                assert_eq!(refunds, 0);
            }
            "expired" => {
                accept.assert_problem(StatusCode::CONFLICT, "invalid_state");
                assert_eq!(refunds, 1);
            }
            other => panic!("unexpected status {other}"),
        }
    }
    app.sparks(brand.user_id).await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn force_expire_is_a_dev_tool_for_participants(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    // Strangers get 404; admins may use it.
    let stranger = app.brand_with_sparks("stranger", 0).await;
    force_expire(&app, &stranger.token, id)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    force_expire(&app, &brand.token, Uuid::now_v7())
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let admin = app.admin().await;
    assert_eq!(
        force_expire(&app, &admin.token, id).await.status,
        StatusCode::NO_CONTENT
    );
    app.call(ApiRequest::post(&format!(
        "/api/v1/dev/deals/{id}/force-expire"
    )))
    .await
    .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");

    // Only open offers.
    let other = app.onboarded_creator(1).await;
    let accepted = app.offer(&brand.token, &other.username).await;
    app.deal_action(&other.token, accepted, "accept", None)
        .await;
    force_expire(&app, &brand.token, accepted)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    // Deployed environments don't have it (nor the job trigger).
    for env in ["staging", "production"] {
        let deployed = spawn_app_with_config(
            app.db.clone(),
            deployed_config(env, &[("ALLOW_MOCK_PROVIDERS", "true")]),
        )
        .await;
        let token = deployed
            .signin(&brand.email, &brand.password)
            .await
            .session_token()
            .unwrap();
        deployed
            .call(ApiRequest::post(&format!("/api/v1/dev/deals/{id}/force-expire")).cookie(&token))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
        deployed
            .call(ApiRequest::post("/api/v1/dev/jobs/expire_offers/run"))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
}

// ---------------------------------------------------------------- chat

#[sqlx::test(migrations = "../../migrations")]
async fn chat_opens_on_accept_and_closes_on_cancel(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let id = app.offer(&brand.token, &creator.username).await;

    // Not open while it is only an offer.
    app.post_message(&brand.token, id, "Hello?")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.post_message(&creator.token, id, "Hi")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    app.deal_action(&creator.token, id, "accept", None).await;
    let res = app
        .post_message(&brand.token, id, "  Salam!\nWelcome aboard.  ")
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let message = res.json();
    assert_eq!(message["body"], "Salam!\nWelcome aboard.");
    assert_eq!(message["sender_role"], "brand");
    assert_eq!(message["sender_id"], brand.user_id.to_string());
    assert!(message["created_at"].is_string());
    let res = app
        .post_message(&creator.token, id, "Walaikum salam!")
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.json()["sender_role"], "creator");

    for token in [&brand.token, &creator.token] {
        let page = app
            .call(ApiRequest::get(&format!("/api/v1/deals/{id}/messages")).cookie(token))
            .await;
        assert_eq!(page.status, StatusCode::OK);
        let page = page.json();
        let bodies: Vec<&str> = page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["body"].as_str().unwrap())
            .collect();
        assert_eq!(bodies, ["Salam!\nWelcome aboard.", "Walaikum salam!"]);
        assert_eq!(page["has_more"], false);
    }

    // Read-only once cancelled; the history stays readable.
    app.deal_action(
        &brand.token,
        id,
        "cancel",
        Some(&json!({"reason": "Postponed"})),
    )
    .await;
    app.post_message(&creator.token, id, "But why?")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    let page = app
        .call(ApiRequest::get(&format!("/api/v1/deals/{id}/messages")).cookie(&creator.token))
        .await
        .json();
    assert_eq!(page["items"].as_array().unwrap().len(), 2);
    let deal = app.get_deal(&creator.token, id).await.json();
    assert_eq!(deal["chat"], json!({"open": true, "read_only": true}));
}

#[sqlx::test(migrations = "../../migrations")]
async fn chat_messages_are_validated(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, _creator, id) = accepted_deal(&app).await;
    for body in [
        "",
        "   \n  ",
        &"x".repeat(2001),
        "bad\u{0}char",
        "bell\u{7}",
    ] {
        let res = app.post_message(&brand.token, id, body).await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], "body");
    }
    app.call(
        ApiRequest::post(&format!("/api/v1/deals/{id}/messages"))
            .cookie(&brand.token)
            .json(&json!({})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let res = app.post_message(&brand.token, id, &"x".repeat(2000)).await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(app.count("SELECT count(*) FROM messages").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn chat_pages_with_a_cursor(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator, id) = accepted_deal(&app).await;
    let mut ids = Vec::new();
    for n in 0..5 {
        let token = if n % 2 == 0 {
            &brand.token
        } else {
            &creator.token
        };
        let res = app.post_message(token, id, &format!("message {n}")).await;
        assert_eq!(res.status, StatusCode::CREATED);
        ids.push(res.json()["id"].as_str().unwrap().to_owned());
    }
    let get = |query: String| {
        let app = &app;
        let token = creator.token.clone();
        async move {
            let res = app
                .call(
                    ApiRequest::get(&format!("/api/v1/deals/{id}/messages{query}")).cookie(&token),
                )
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
    let bodies = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["body"].as_str().unwrap().to_owned())
            .collect()
    };

    let first = get("?limit=2".to_owned()).await;
    assert_eq!(bodies(&first), ["message 0", "message 1"]);
    assert_eq!(first["has_more"], true);
    let next = get(format!("?limit=2&after={}", ids[1])).await;
    assert_eq!(bodies(&next), ["message 2", "message 3"]);
    assert_eq!(next["has_more"], true);
    let last = get(format!("?limit=2&after={}", ids[3])).await;
    assert_eq!(bodies(&last), ["message 4"]);
    assert_eq!(last["has_more"], false);
    // Polling after the newest message returns nothing new.
    let none = get(format!("?after={}", ids[4])).await;
    assert_eq!(bodies(&none), Vec::<String>::new());

    // An RFC 3339 cursor works too.
    let created: Vec<String> = sqlx::query_scalar(
        "SELECT to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') FROM messages ORDER BY id",
    )
    .fetch_all(&app.db)
    .await
    .unwrap();
    let since = get(format!("?after={}", created[2])).await;
    assert_eq!(bodies(&since), ["message 3", "message 4"]);

    for bad in ["?after=yesterday", "?limit=0", "?limit=101"] {
        app.call(
            ApiRequest::get(&format!("/api/v1/deals/{id}/messages{bad}")).cookie(&brand.token),
        )
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn new_message_notifications_are_coalesced(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator, id) = accepted_deal(&app).await;
    let unread_messages = |user_id: Uuid| {
        let app = &app;
        async move {
            app.notification_kinds(user_id)
                .await
                .into_iter()
                .filter(|(kind, read)| kind == "new_message" && !read)
                .count()
        }
    };
    for n in 0..3 {
        app.post_message(&brand.token, id, &format!("update {n}"))
            .await;
    }
    assert_eq!(unread_messages(creator.user_id).await, 1);
    let (title, body, link): (String, String, String) = sqlx::query_as(
        "SELECT title, body, link FROM notifications WHERE user_id = $1 AND kind = 'new_message'",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(title, "New message from Chai Co.");
    assert!(body.ends_with("update 2"), "{body}");
    assert_eq!(link, format!("/creator/deals/{id}"));
    // The sender gets nothing for their own messages.
    assert_eq!(unread_messages(brand.user_id).await, 0);

    // Once read, the next message starts a new notification.
    let res = app
        .call(
            ApiRequest::post("/api/v1/notifications/read")
                .cookie(&creator.token)
                .json(&json!({"all": true})),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    app.post_message(&brand.token, id, "one more").await;
    assert_eq!(unread_messages(creator.user_id).await, 1);
    assert_eq!(
        app.count("SELECT count(*) FROM notifications WHERE kind = 'new_message'")
            .await,
        2
    );
    // Replies notify the brand.
    app.post_message(&creator.token, id, "Got it").await;
    assert_eq!(unread_messages(brand.user_id).await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn chat_is_rate_limited_per_user(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator, id) = accepted_deal(&app).await;
    let subject = brand.user_id.to_string();
    for _ in 0..rate_limit::CHAT_USER.max_requests {
        app.state
            .rate_limiter
            .check(&rate_limit::CHAT_USER, &subject)
            .await
            .unwrap();
    }
    let res = app.post_message(&brand.token, id, "spam").await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    // Per user: the creator can still talk.
    assert_eq!(
        app.post_message(&creator.token, id, "Still here")
            .await
            .status,
        StatusCode::CREATED
    );
    assert_eq!(rate_limit::CHAT_USER.max_requests, 30);
}

// ---------------------------------------------------------------- notifications

#[sqlx::test(migrations = "../../migrations")]
async fn notifications_are_private_and_can_be_marked_read(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let first = app.offer(&brand.token, &creator.username).await;
    app.deal_action(&creator.token, first, "decline", Some(&json!({})))
        .await;
    app.offer(&brand.token, &creator.username).await;

    let list = |token: String, query: &'static str| {
        let app = &app;
        async move {
            let res = app
                .call(ApiRequest::get(&format!("/api/v1/notifications{query}")).cookie(&token))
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
    let unread = |token: String| {
        let app = &app;
        async move {
            let res = app
                .call(ApiRequest::get("/api/v1/notifications/unread-count").cookie(&token))
                .await;
            assert_eq!(res.status, StatusCode::OK);
            res.json()["count"].as_i64().unwrap()
        }
    };

    let page = list(creator.token.clone(), "").await;
    assert_eq!(page["total"], 2);
    let newest = &page["items"][0];
    assert_eq!(newest["kind"], "offer_received");
    assert_eq!(newest["title"], "New offer from Chai Co.");
    assert!(
        newest["body"]
            .as_str()
            .unwrap()
            .contains("Winter lawn launch")
    );
    assert!(
        newest["link"]
            .as_str()
            .unwrap()
            .starts_with("/creator/deals/")
    );
    assert_eq!(newest["read_at"], Value::Null);
    assert!(newest["created_at"].is_string());
    assert_eq!(unread(creator.token.clone()).await, 2);
    assert_eq!(unread(brand.token.clone()).await, 1);
    let brand_page = list(brand.token.clone(), "").await;
    assert_eq!(brand_page["items"][0]["kind"], "offer_declined");
    assert_eq!(
        brand_page["items"][0]["link"],
        format!("/brand/deals/{first}")
    );

    // Marking someone else's notification does nothing.
    let creator_ids: Vec<String> = page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .collect();
    let res = app
        .call(
            ApiRequest::post("/api/v1/notifications/read")
                .cookie(&brand.token)
                .json(&json!({"ids": creator_ids})),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(unread(creator.token.clone()).await, 2);
    assert_eq!(unread(brand.token.clone()).await, 1);

    // Marking one of my own.
    let res = app
        .call(
            ApiRequest::post("/api/v1/notifications/read")
                .cookie(&creator.token)
                .json(&json!({"ids": [creator_ids[0]]})),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(unread(creator.token.clone()).await, 1);
    let page = list(creator.token.clone(), "?unread_only=true").await;
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["id"], creator_ids[1].as_str());
    let all = list(creator.token.clone(), "?per_page=1&page=2").await;
    assert_eq!(all["total"], 2);
    assert_eq!(all["items"].as_array().unwrap().len(), 1);

    // All at once.
    let res = app
        .call(
            ApiRequest::post("/api/v1/notifications/read")
                .cookie(&creator.token)
                .json(&json!({"all": true})),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(unread(creator.token.clone()).await, 0);
    assert!(list(creator.token.clone(), "").await["items"][0]["read_at"].is_string());
    assert_eq!(unread(brand.token.clone()).await, 1);

    // Bad requests.
    for body in [json!({}), json!({"ids": []}), json!({"all": false})] {
        app.call(
            ApiRequest::post("/api/v1/notifications/read")
                .cookie(&creator.token)
                .json(&body),
        )
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    app.call(
        ApiRequest::post("/api/v1/notifications/read")
            .cookie(&creator.token)
            .json(&json!({"ids": ["nope"]})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
    let many: Vec<String> = (0..201).map(|_| Uuid::now_v7().to_string()).collect();
    app.call(
        ApiRequest::post("/api/v1/notifications/read")
            .cookie(&creator.token)
            .json(&json!({"ids": many})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.call(ApiRequest::get("/api/v1/notifications?unread_only=maybe").cookie(&creator.token))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    app.get("/api/v1/notifications/unread-count")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.call(
        ApiRequest::post("/api/v1/notifications/read")
            .cookie(&creator.token)
            .origin(None)
            .json(&json!({"all": true})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");

    // Admins have notifications too (e.g. none yet).
    let admin = app.admin().await;
    assert_eq!(unread(admin.token.clone()).await, 0);
}
