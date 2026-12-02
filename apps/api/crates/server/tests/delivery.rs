//! Delivery and payment (SPEC §4, §8, §11): submit with post verification, revision
//! requests, approve, mark paid (barter: product delivered), confirm, disputes, the
//! deal list counts and creator earnings, with their notifications and emails.

mod common;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use common::{
    ApiRequest, POST_PERMALINK, POST_URL, PostLookup, ScriptedInstagram, Stage, TestApp,
    offer_body, spawn_app, spawn_app_with_instagram, test_config, unique_email,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// A verified brand with 5 Sparks and an onboarded (paid-only) creator.
async fn parties(app: &TestApp) -> (common::SignedIn, common::Creator) {
    let brand = app.brand_with_sparks("brand", 5).await;
    let creator = app.onboarded_creator(0).await;
    (brand, creator)
}

fn statuses(deal: &Value) -> Vec<String> {
    deal["timeline"]
        .as_array()
        .expect("timeline")
        .iter()
        .map(|e| e["status"].as_str().expect("status").to_owned())
        .collect()
}

fn barter_body(username: &str) -> Value {
    let mut body = offer_body(username);
    body["compensation"] = json!("barter");
    body["amount_paisa"] = Value::Null;
    body["product_details"] = json!("Two lawn suits from the new collection.");
    body
}

async fn accept_barter(app: &TestApp, user_id: Uuid) {
    sqlx::query("UPDATE creator_profiles SET paid_only = false WHERE user_id = $1")
        .bind(user_id)
        .execute(&app.db)
        .await
        .expect("accept barter");
}

async fn stranger(app: &TestApp) -> common::SignedIn {
    app.verified_brand("stranger").await
}

/// Emails to `address` whose subject contains `needle`.
async fn emails_about(
    app: &TestApp,
    address: &str,
    needle: &str,
) -> Vec<integrations::OutgoingEmail> {
    app.emails_to(address)
        .await
        .into_iter()
        .filter(|e| e.subject.contains(needle))
        .collect()
}

// ---------------------------------------------------------------- submit

#[sqlx::test(migrations = "../../migrations")]
async fn submitting_verifies_the_post_and_tells_the_brand(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let other = stranger(&app).await;
    let id = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Accepted,
        )
        .await;

    // Not an Instagram post or reel link.
    for bad in [
        json!({}),
        json!({"post_url": ""}),
        json!({"post_url": "https://www.youtube.com/watch?v=abc"}),
        json!({"post_url": "https://www.instagram.com/sana.styles/"}),
    ] {
        let res = app
            .deal_action(&creator.token, id, "submit", Some(&bad))
            .await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], "post_url");
    }
    // The brand can't submit; strangers don't see the deal.
    app.submit_post(&brand.token, id, POST_URL)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.submit_post(&other.token, id, POST_URL)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(app.deal_status(id).await, "accepted");

    let res = app.submit_post(&creator.token, id, POST_URL).await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let deal = res.json();
    assert_eq!(deal["status"], "submitted");
    assert_eq!(deal["post_url"], POST_PERMALINK);
    assert_eq!(deal["post_verified"], true);
    let metrics = &deal["post_metrics"];
    assert_eq!(metrics["media_type"], "VIDEO");
    assert!(metrics["likes"].as_i64().unwrap() > 0);
    assert!(metrics["comments"].as_i64().is_some());
    assert!(metrics["posted_at"].as_str().unwrap().ends_with('Z'));
    assert!(metrics["fetched_at"].is_string());
    assert!(deal["submitted_at"].is_string());
    assert_eq!(statuses(&deal), ["offered", "accepted", "submitted"]);
    assert_eq!(deal["allowed_actions"], json!(["dispute"]));
    let brand_view = app.get_deal(&brand.token, id).await.json();
    assert_eq!(
        brand_view["allowed_actions"],
        json!(["request-revision", "approve", "dispute"])
    );

    // The brand hears about it in-app and by email (with the post link).
    let kinds = app.notification_kinds(brand.user_id).await;
    assert_eq!(kinds[0], ("deliverable_submitted".to_owned(), false));
    let emails = emails_about(&app, &brand.email, "submitted their post").await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].text_body.contains(POST_PERMALINK));
    assert!(emails[0].text_body.contains(&format!("/brand/deals/{id}")));

    // Submitted already.
    app.submit_post(&creator.token, id, POST_URL)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
}

#[sqlx::test(migrations = "../../migrations")]
async fn posts_instagram_cannot_confirm_are_refused(db: PgPool) {
    let instagram = ScriptedInstagram::new();
    let app = spawn_app_with_instagram(
        db,
        test_config(&common::redis_url()),
        Arc::clone(&instagram) as Arc<dyn integrations::InstagramProvider>,
    )
    .await;
    let (brand, creator) = parties(&app).await;
    let offered = app.offer(&brand.token, &creator.username).await;
    // A deal that can't be submitted never reaches Instagram.
    app.submit_post(&creator.token, offered, POST_URL)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert_eq!(instagram.lookup_count(), 0);
    app.expect_action(&creator.token, offered, "accept", None)
        .await;

    // Not among the creator's recent posts: 422, nothing changes.
    instagram.set(PostLookup::NotFound);
    let res = app.submit_post(&creator.token, offered, POST_URL).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "post_not_verified");
    assert!(res.json()["detail"].as_str().unwrap().contains("public"));
    assert_eq!(app.deal_status(offered).await, "accepted");
    assert_eq!(instagram.lookup_count(), 1);

    // Instagram is down: 503, nothing changes.
    instagram.set(PostLookup::Fail);
    app.submit_post(&creator.token, offered, POST_URL)
        .await
        .assert_problem(StatusCode::SERVICE_UNAVAILABLE, "provider_unavailable");
    let deal = app.get_deal(&creator.token, offered).await.json();
    assert_eq!(deal["status"], "accepted");
    assert_eq!(deal["post_url"], Value::Null);
    assert_eq!(deal["post_verified"], false);
    assert!(
        !app.notification_kinds(brand.user_id)
            .await
            .iter()
            .any(|(kind, _)| kind == "deliverable_submitted")
    );

    // Found: submitted.
    instagram.set(PostLookup::Found);
    let deal = app
        .expect_action(
            &creator.token,
            offered,
            "submit",
            Some(&json!({"post_url": POST_URL})),
        )
        .await;
    assert_eq!(deal["status"], "submitted");
    assert_eq!(deal["post_verified"], true);
}

// ---------------------------------------------------------------- revisions

#[sqlx::test(migrations = "../../migrations")]
async fn revision_requests_send_the_deal_back_until_resubmitted(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;
    let id = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Submitted,
        )
        .await;

    // A note is required (1-1000 characters); only the brand asks.
    for bad in [
        json!({}),
        json!({"note": "  "}),
        json!({"note": "n".repeat(1001)}),
    ] {
        app.deal_action(&brand.token, id, "request-revision", Some(&bad))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    app.deal_action(
        &creator.token,
        id,
        "request-revision",
        Some(&json!({"note": "x"})),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");

    let deal = app
        .expect_action(
            &brand.token,
            id,
            "request-revision",
            Some(&json!({"note": "Please show the  fabric label\nin the first 3 seconds."})),
        )
        .await;
    assert_eq!(deal["status"], "accepted");
    assert_eq!(
        deal["revision_note"],
        "Please show the fabric label\nin the first 3 seconds."
    );
    assert_eq!(deal["allowed_actions"], json!(["cancel", "dispute"]));
    let list = app
        .call(ApiRequest::get("/api/v1/deals").cookie(&creator.token))
        .await
        .json();
    assert_eq!(list["items"][0]["revision_requested"], true);
    assert_eq!(
        app.notification_kinds(creator.user_id).await[0],
        ("revision_requested".to_owned(), false)
    );
    let emails = emails_about(&app, &creator_email, "asked for changes").await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].text_body.contains("fabric label"));
    // Not approvable until resubmitted.
    app.deal_action(&brand.token, id, "approve", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    // The next submission clears the note.
    let deal = app
        .expect_action(
            &creator.token,
            id,
            "submit",
            Some(&json!({"post_url": "https://www.instagram.com/p/NewTake12345/"})),
        )
        .await;
    assert_eq!(deal["status"], "submitted");
    assert_eq!(deal["revision_note"], Value::Null);
    assert_eq!(
        deal["post_url"],
        "https://www.instagram.com/p/NewTake12345/"
    );
    assert_eq!(deal["post_metrics"]["media_type"], "IMAGE");
    let list = app
        .call(ApiRequest::get("/api/v1/deals").cookie(&creator.token))
        .await
        .json();
    assert_eq!(list["items"][0]["revision_requested"], false);
}

// ---------------------------------------------------------------- approve, pay, confirm

#[sqlx::test(migrations = "../../migrations")]
async fn approve_mark_paid_and_confirm_complete_the_deal(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let other = stranger(&app).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;
    let id = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Submitted,
        )
        .await;

    // Approve: the brand only.
    app.deal_action(&creator.token, id, "approve", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&other.token, id, "approve", None)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let deal = app.expect_action(&brand.token, id, "approve", None).await;
    assert_eq!(deal["status"], "approved");
    assert!(deal["approved_at"].is_string());
    assert_eq!(deal["allowed_actions"], json!(["mark-paid", "dispute"]));
    assert_eq!(
        app.notification_kinds(creator.user_id).await[0],
        ("deliverable_approved".to_owned(), false)
    );
    let approved = emails_about(&app, &creator_email, "approved your post").await;
    assert_eq!(approved.len(), 1);
    assert!(approved[0].text_body.contains("your payment is due by"));
    app.deal_action(&brand.token, id, "approve", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    // Mark paid: the brand only, an optional one-line reference up to 200 characters.
    for bad in [
        json!({"reference": "r".repeat(201)}),
        json!({"reference": "two\nlines"}),
    ] {
        app.deal_action(&brand.token, id, "mark-paid", Some(&bad))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    app.deal_action(&creator.token, id, "mark-paid", Some(&json!({})))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&other.token, id, "mark-paid", Some(&json!({})))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let deal = app
        .expect_action(
            &brand.token,
            id,
            "mark-paid",
            Some(&json!({"reference": "  JazzCash  TXN 0123 "})),
        )
        .await;
    assert_eq!(deal["status"], "paid");
    assert_eq!(deal["payment_reference"], "JazzCash TXN 0123");
    assert!(deal["paid_marked_at"].is_string());
    assert_eq!(deal["allowed_actions"], json!(["dispute"]));
    let marked = emails_about(&app, &creator_email, "marked your payment as sent").await;
    assert_eq!(marked.len(), 1);
    // Whole rupees, no decimals.
    assert!(marked[0].text_body.contains("(Rs 25,000)"));
    assert!(marked[0].text_body.contains("Reference: JazzCash TXN 0123"));
    let notes = app
        .call(ApiRequest::get("/api/v1/notifications").cookie(&creator.token))
        .await
        .json();
    let note = &notes["items"][0];
    assert_eq!(note["kind"], "payment_marked");
    assert_eq!(note["params"]["deal_title"], "Winter lawn launch");
    assert_eq!(note["params"]["amount_paisa"], 2_500_000);
    assert_eq!(note["params"]["reference"], "JazzCash TXN 0123");
    assert_eq!(note["params"]["compensation"], "paid");

    // Confirm: the creator only.
    app.deal_action(&brand.token, id, "confirm-payment", None)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.deal_action(&other.token, id, "confirm-payment", None)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let deal = app
        .expect_action(&creator.token, id, "confirm-payment", None)
        .await;
    assert_eq!(deal["status"], "completed");
    assert!(deal["completed_at"].is_string());
    assert!(deal["closed_at"].is_string());
    assert_eq!(deal["chat"], json!({"open": true, "read_only": true}));
    assert_eq!(deal["allowed_actions"], json!([]));
    assert_eq!(deal["can_review"], true);
    assert_eq!(
        statuses(&deal),
        [
            "offered",
            "accepted",
            "submitted",
            "approved",
            "paid",
            "completed"
        ]
    );
    // The chat is read-only now.
    app.post_message(&brand.token, id, "Thanks!")
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // Both sides hear about it; both get an email.
    assert_eq!(
        app.notification_kinds(brand.user_id).await[0],
        ("deal_completed".to_owned(), false)
    );
    assert_eq!(
        app.notification_kinds(creator.user_id).await[0],
        ("deal_completed".to_owned(), false)
    );
    assert_eq!(
        emails_about(&app, &brand.email, "Deal completed")
            .await
            .len(),
        1
    );
    assert_eq!(
        emails_about(&app, &creator_email, "Deal completed")
            .await
            .len(),
        1
    );
    // Nothing more applies.
    for (token, action) in [
        (&creator.token, "confirm-payment"),
        (&brand.token, "mark-paid"),
        (&brand.token, "approve"),
    ] {
        app.deal_action(token, id, action, Some(&json!({})))
            .await
            .assert_problem(StatusCode::CONFLICT, "invalid_state");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn barter_mark_paid_means_the_product_was_delivered(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    accept_barter(&app, creator.user_id).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;
    let id = app
        .deal_at(
            &brand,
            &creator,
            &barter_body(&creator.username),
            Stage::Approved,
        )
        .await;
    let approved = emails_about(&app, &creator_email, "approved your post").await;
    assert!(approved[0].text_body.contains("the product is due by"));

    // No reference needed.
    let deal = app
        .expect_action(&brand.token, id, "mark-paid", Some(&json!({})))
        .await;
    assert_eq!(deal["status"], "paid");
    assert_eq!(deal["compensation"], "barter");
    assert_eq!(deal["payment_reference"], Value::Null);
    let title: String = sqlx::query_scalar(
        "SELECT title FROM notifications WHERE user_id = $1 AND kind = 'payment_marked'",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(title.contains("marked the product as delivered"), "{title}");
    assert_eq!(
        emails_about(&app, &creator_email, "sent your product")
            .await
            .len(),
        1
    );
    let deal = app
        .expect_action(&creator.token, id, "confirm-payment", None)
        .await;
    assert_eq!(deal["status"], "completed");
}

// ---------------------------------------------------------------- disputes

#[sqlx::test(migrations = "../../migrations")]
async fn either_side_disputes_a_deal_in_progress(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    app.grant_sparks(brand.user_id, 5).await;
    let other = stranger(&app).await;

    for (stage, by_brand) in [
        (Stage::Accepted, false),
        (Stage::Submitted, true),
        (Stage::Approved, false),
        (Stage::Paid, true),
    ] {
        let id = app
            .deal_at(&brand, &creator, &offer_body(&creator.username), stage)
            .await;
        let (actor, other_side) = if by_brand {
            (&brand.token, creator.user_id)
        } else {
            (&creator.token, brand.user_id)
        };
        for bad in [
            json!({}),
            json!({"reason": " "}),
            json!({"reason": "r".repeat(1001)}),
        ] {
            app.deal_action(actor, id, "dispute", Some(&bad))
                .await
                .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        }
        app.deal_action(&other.token, id, "dispute", Some(&json!({"reason": "x"})))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
        let deal = app
            .expect_action(
                actor,
                id,
                "dispute",
                Some(&json!({"reason": "The post was deleted after two days."})),
            )
            .await;
        assert_eq!(deal["status"], "disputed", "{stage:?}");
        assert_eq!(
            deal["dispute_reason"],
            "The post was deleted after two days."
        );
        assert!(deal["disputed_at"].is_string());
        assert_eq!(statuses(&deal).last().unwrap(), "disputed");
        assert_eq!(deal["chat"], json!({"open": true, "read_only": true}));
        assert_eq!(deal["allowed_actions"], json!([]));
        assert_eq!(
            app.get_deal(&brand.token, id).await.json()["allowed_actions"],
            json!([])
        );
        // The other side is told; the deal can't be disputed twice.
        assert_eq!(
            app.notification_kinds(other_side).await[0],
            ("deal_disputed".to_owned(), false),
            "{stage:?}"
        );
        app.deal_action(actor, id, "dispute", Some(&json!({"reason": "again"})))
            .await
            .assert_problem(StatusCode::CONFLICT, "invalid_state");
    }

    // Not before acceptance, not after completion.
    let offered = app.offer(&brand.token, &creator.username).await;
    app.deal_action(
        &creator.token,
        offered,
        "dispute",
        Some(&json!({"reason": "x"})),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.expect_action(&brand.token, offered, "withdraw", None)
        .await;
    let completed = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Completed,
        )
        .await;
    app.deal_action(
        &brand.token,
        completed,
        "dispute",
        Some(&json!({"reason": "x"})),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");
}

// ---------------------------------------------------------------- the whole deal

#[sqlx::test(migrations = "../../migrations")]
async fn a_deal_from_offer_to_reviews_keeps_the_ledger_in_balance(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 3).await;
    let creator = app.onboarded_creator(0).await;
    let id = app.offer(&brand.token, &creator.username).await;
    assert_eq!(app.sparks(brand.user_id).await, 2);

    let steps: Vec<(&str, bool, Option<Value>, &str)> = vec![
        ("accept", false, None, "accepted"),
        (
            "submit",
            false,
            Some(json!({"post_url": POST_URL})),
            "submitted",
        ),
        (
            "request-revision",
            true,
            Some(json!({"note": "Tag us in the caption, please."})),
            "accepted",
        ),
        (
            "submit",
            false,
            Some(json!({"post_url": "https://instagram.com/reel/SecondTake99"})),
            "submitted",
        ),
        ("approve", true, None, "approved"),
        (
            "mark-paid",
            true,
            Some(json!({"reference": "IBFT 4411"})),
            "paid",
        ),
        ("confirm-payment", false, None, "completed"),
    ];
    for (action, by_brand, body, status) in steps {
        let token = if by_brand {
            &brand.token
        } else {
            &creator.token
        };
        let deal = app.expect_action(token, id, action, body.as_ref()).await;
        assert_eq!(deal["status"], status, "{action}");
        // The Spark stays spent the whole way; wallets match their ledgers.
        assert_eq!(app.sparks(brand.user_id).await, 2, "{action}");
        assert_eq!(app.sparks(creator.user_id).await, 0, "{action}");
    }

    for (token, rating) in [(&brand.token, 5), (&creator.token, 4)] {
        let res = app
            .review(
                token,
                id,
                &json!({"rating": rating, "comment": "Smooth deal."}),
            )
            .await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        assert_eq!(app.sparks(brand.user_id).await, 2);
    }
    let deal = app.get_deal(&creator.token, id).await.json();
    assert_eq!(
        deal["post_url"],
        "https://www.instagram.com/reel/SecondTake99/"
    );
    assert_eq!(deal["revision_note"], Value::Null);
    assert_eq!(deal["payment_reference"], "IBFT 4411");
    assert_eq!(deal["reviews"].as_array().unwrap().len(), 2);
    assert_eq!(deal["can_review"], false);
    assert_eq!(
        deal["creator"]["rating"],
        json!({"average": 5.0, "count": 1})
    );
    assert_eq!(deal["brand"]["rating"], json!({"average": 4.0, "count": 1}));
    assert_eq!(app.deal_ledger_rows(id, "offer_hold").await, 1);
    assert_eq!(app.deal_ledger_rows(id, "offer_refund").await, 0);
}

// ---------------------------------------------------------------- lists and earnings

#[sqlx::test(migrations = "../../migrations")]
async fn deal_counts_follow_the_list_tabs(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let other = stranger(&app).await;
    let get_counts = |token: String| {
        let app = &app;
        async move {
            let res = app
                .call(ApiRequest::get("/api/v1/deals/counts").cookie(&token))
                .await;
            assert_eq!(res.status, StatusCode::OK);
            res.json()
        }
    };
    assert_eq!(
        get_counts(brand.token.clone()).await,
        json!({"offers": 0, "active": 0, "closed": 0})
    );

    let declined = app.offer(&brand.token, &creator.username).await;
    app.expect_action(&creator.token, declined, "decline", Some(&json!({})))
        .await;
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Approved,
    )
    .await;
    let disputed = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Accepted,
        )
        .await;
    app.expect_action(
        &creator.token,
        disputed,
        "dispute",
        Some(&json!({"reason": "No show"})),
    )
    .await;
    app.offer(&brand.token, &creator.username).await;

    let expected = json!({"offers": 1, "active": 2, "closed": 1});
    assert_eq!(get_counts(brand.token.clone()).await, expected);
    assert_eq!(get_counts(creator.token.clone()).await, expected);
    assert_eq!(
        get_counts(other.token.clone()).await,
        json!({"offers": 0, "active": 0, "closed": 0})
    );
    let admin = app.admin().await;
    app.call(ApiRequest::get("/api/v1/deals/counts").cookie(&admin.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(ApiRequest::get("/api/v1/deals/counts"))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn creators_see_their_earnings(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let earnings = |token: String| {
        let app = &app;
        async move {
            app.call(ApiRequest::get("/api/v1/me/earnings").cookie(&token))
                .await
        }
    };
    let empty = earnings(creator.token.clone()).await.json();
    assert_eq!(empty["completed_deals"], 0);
    assert_eq!(empty["earned_paisa"], 0);
    let months = empty["by_month"].as_array().unwrap();
    assert_eq!(months.len(), 6);
    assert!(months.iter().all(|m| m["earned_paisa"] == 0));
    let this_month = domain::calendar::month_key(common_today());
    assert_eq!(months[5]["month"], this_month.as_str());

    // One completed paid deal, one approved and one paid (pending), one completed barter.
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Completed,
    )
    .await;
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Approved,
    )
    .await;
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Paid,
    )
    .await;
    accept_barter(&app, creator.user_id).await;
    app.deal_at(
        &brand,
        &creator,
        &barter_body(&creator.username),
        Stage::Completed,
    )
    .await;
    // Not counted: still offered.
    app.offer(&brand.token, &creator.username).await;

    let body = earnings(creator.token.clone()).await.json();
    assert_eq!(body["completed_deals"], 2);
    assert_eq!(body["earned_paisa"], 2_500_000);
    assert_eq!(body["pending_paisa"], 5_000_000);
    assert_eq!(body["barter_completed"], 1);
    let months = body["by_month"].as_array().unwrap();
    assert_eq!(
        months[5],
        json!({"month": this_month, "earned_paisa": 2_500_000})
    );
    assert!(months[..5].iter().all(|m| m["earned_paisa"] == 0));

    // Creators only.
    earnings(brand.token.clone())
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(ApiRequest::new(Method::GET, "/api/v1/me/earnings"))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

fn common_today() -> time::Date {
    domain::calendar::karachi_date(time::OffsetDateTime::now_utc())
}
