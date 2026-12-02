//! Trust (SPEC §4): reviews once a deal is completed, ratings on profiles, cards and
//! deals, the brand profile creators judge offers by, and the pays-on-time score.

mod common;

use axum::http::StatusCode;
use common::{ApiRequest, Stage, TestApp, offer_body, spawn_app, unique_email};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn parties(app: &TestApp) -> (common::SignedIn, common::Creator) {
    let brand = app.brand_with_sparks("brand", 5).await;
    let creator = app.onboarded_creator(0).await;
    (brand, creator)
}

async fn get(app: &TestApp, token: &str, uri: &str) -> Value {
    let res = app.call(ApiRequest::get(uri).cookie(token)).await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{uri}: {}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

// ---------------------------------------------------------------- reviews

#[sqlx::test(migrations = "../../migrations")]
async fn each_side_reviews_a_completed_deal_once(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;
    let stranger = app.verified_brand("stranger").await;
    let id = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Paid,
        )
        .await;
    let good = json!({"rating": 5, "comment": "  Clear brief,\r\n\r\n\r\npaid on time!  "});

    // Not before the deal is completed.
    app.review(&creator.token, id, &good)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    assert!(
        !app.get_deal(&creator.token, id).await.json()["can_review"]
            .as_bool()
            .unwrap()
    );
    app.expect_action(&creator.token, id, "confirm-payment", None)
        .await;

    // Validation: 1-5 stars, comment up to 500 characters.
    for bad in [
        json!({}),
        json!({"rating": 0}),
        json!({"rating": 6}),
        json!({"rating": 5, "comment": "c".repeat(501)}),
    ] {
        app.review(&brand.token, id, &bad)
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    app.review(&brand.token, id, &json!({"rating": 4.5}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
    // Strangers can't review it.
    app.review(&stranger.token, id, &good)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.review(&stranger.token, Uuid::now_v7(), &good)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    let res = app.review(&brand.token, id, &good).await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let review = res.json();
    assert_eq!(review["rating"], 5);
    assert_eq!(review["comment"], "Clear brief,\n\npaid on time!");
    assert_eq!(review["reviewer_role"], "brand");
    assert!(review["created_at"].is_string());
    // Once per side.
    app.review(&brand.token, id, &json!({"rating": 1}))
        .await
        .assert_problem(StatusCode::CONFLICT, "already_reviewed");

    // The creator was told (in-app with params, and by email).
    let notes = get(&app, &creator.token, "/api/v1/notifications").await;
    let note = &notes["items"][0];
    assert_eq!(note["kind"], "review_received");
    assert_eq!(note["params"]["rating"], 5);
    assert_eq!(note["params"]["deal_title"], "Winter lawn launch");
    assert_eq!(note["params"]["other_party"], "Chai Co.");
    assert!(note["body"].as_str().unwrap().contains("(5/5)"));
    let emails: Vec<_> = app
        .emails_to(&creator_email)
        .await
        .into_iter()
        .filter(|e| e.subject.contains("left you a review"))
        .collect();
    assert_eq!(emails.len(), 1);
    assert!(emails[0].text_body.contains("rated you 5 out of 5"));

    // The creator still can; the brand can't any more.
    let creator_view = app.get_deal(&creator.token, id).await.json();
    assert_eq!(creator_view["can_review"], true);
    assert_eq!(creator_view["reviews"].as_array().unwrap().len(), 1);
    assert_eq!(
        app.get_deal(&brand.token, id).await.json()["can_review"],
        false
    );
    let res = app
        .review(&creator.token, id, &json!({"rating": 3, "comment": ""}))
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    assert_eq!(res.json()["comment"], Value::Null);
    assert_eq!(res.json()["reviewer_role"], "creator");
    let deal = app.get_deal(&brand.token, id).await.json();
    let roles: Vec<&str> = deal["reviews"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["reviewer_role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["brand", "creator"]);
    assert_eq!(deal["can_review"], false);
    assert_eq!(
        app.notification_kinds(brand.user_id).await[0],
        ("review_received".to_owned(), false)
    );
    let brand_emails: Vec<_> = app
        .emails_to(&brand.email)
        .await
        .into_iter()
        .filter(|e| e.subject.contains("left you a review"))
        .collect();
    assert_eq!(brand_emails.len(), 1);
}

// ---------------------------------------------------------------- ratings

#[sqlx::test(migrations = "../../migrations")]
async fn ratings_show_on_profiles_cards_and_deals(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.onboarded_creator(0).await;
    let first = app.brand_with_sparks("first", 2).await;
    let second = app.brand_with_sparks("second", 2).await;

    // No reviews yet.
    let profile = app
        .get(&format!("/api/v1/creators/{}", creator.username))
        .await;
    assert_eq!(
        profile.json()["rating"],
        json!({"average": null, "count": 0})
    );

    let a = app
        .deal_at(
            &first,
            &creator,
            &offer_body(&creator.username),
            Stage::Completed,
        )
        .await;
    let b = app
        .deal_at(
            &second,
            &creator,
            &offer_body(&creator.username),
            Stage::Completed,
        )
        .await;
    for (token, deal, rating) in [
        (&first.token, a, 5),
        (&second.token, b, 4),
        (&creator.token, a, 3),
    ] {
        assert_eq!(
            app.review(token, deal, &json!({"rating": rating}))
                .await
                .status,
            StatusCode::CREATED
        );
    }
    let creator_rating = json!({"average": 4.5, "count": 2});

    // Public profile (no session needed).
    let profile = app
        .get(&format!("/api/v1/creators/{}", creator.username))
        .await;
    assert_eq!(profile.json()["rating"], creator_rating);
    // Discovery card.
    let cards = get(&app, &first.token, "/api/v1/creators?per_page=50").await;
    let card = cards["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["username"] == creator.username.as_str())
        .expect("card")
        .clone();
    assert_eq!(card["rating"], creator_rating);
    // Deal view and deal list, both parties.
    let deal = app.get_deal(&first.token, a).await.json();
    assert_eq!(deal["creator"]["rating"], creator_rating);
    assert_eq!(deal["brand"]["rating"], json!({"average": 3.0, "count": 1}));
    let other_deal = app.get_deal(&creator.token, b).await.json();
    assert_eq!(
        other_deal["brand"]["rating"],
        json!({"average": null, "count": 0})
    );
    let list = get(&app, &creator.token, "/api/v1/deals").await;
    for item in list["items"].as_array().unwrap() {
        assert_eq!(item["creator"]["rating"], creator_rating);
    }
    let first_item = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == a.to_string().as_str())
        .unwrap();
    assert_eq!(first_item["brand"]["rating"]["count"], 1);
}

// ---------------------------------------------------------------- brand profile

#[sqlx::test(migrations = "../../migrations")]
async fn brand_profiles_show_the_track_record(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let other_brand = app.verified_brand("other").await;
    let uri = format!("/api/v1/brands/{}", brand.user_id);

    let fresh = get(&app, &creator.token, &uri).await;
    assert_eq!(fresh["id"], brand.user_id.to_string());
    assert_eq!(fresh["brand_name"], "Chai Co.");
    assert_eq!(fresh["verified"], false);
    assert_eq!(fresh["completed_deals"], 0);
    assert_eq!(fresh["rating"], json!({"average": null, "count": 0}));
    assert_eq!(
        fresh["pays_on_time"],
        json!({"score": null, "paid_count": 0, "label": "new"})
    );
    assert_eq!(fresh["recent_reviews"], json!([]));
    assert!(fresh["member_since"].is_string());
    for key in ["city", "industry", "website", "instagram_handle", "about"] {
        assert!(fresh.get(key).is_some(), "{key}");
    }

    // Six completed deals reviewed by the creator: the newest 5 are listed.
    app.grant_sparks(brand.user_id, 3).await;
    for rating in [1, 2, 3, 4, 5, 5] {
        let id = app
            .deal_at(
                &brand,
                &creator,
                &offer_body(&creator.username),
                Stage::Completed,
            )
            .await;
        let res = app
            .review(
                &creator.token,
                id,
                &json!({"rating": rating, "comment": format!("{rating} stars")}),
            )
            .await;
        assert_eq!(res.status, StatusCode::CREATED);
    }
    let profile = get(&app, &other_brand.token, &uri).await;
    assert_eq!(profile["completed_deals"], 6);
    assert_eq!(profile["rating"], json!({"average": 3.3, "count": 6}));
    assert_eq!(profile["pays_on_time"]["paid_count"], 6);
    assert_eq!(profile["pays_on_time"]["score"], 100);
    let reviews = profile["recent_reviews"].as_array().unwrap();
    assert_eq!(reviews.len(), 5);
    assert_eq!(reviews[0]["comment"], "5 stars");
    assert_eq!(reviews[4]["comment"], "2 stars");
    assert!(reviews[0].get("reviewer_id").is_none());

    // Who may look: signed-in brands and creators; not admins or visitors.
    let admin = app.admin().await;
    app.call(ApiRequest::get(&uri).cookie(&admin.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(ApiRequest::get(&uri))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // Unknown ids, non-brands and suspended brands are 404.
    for missing in [
        format!("/api/v1/brands/{}", Uuid::now_v7()),
        "/api/v1/brands/not-a-uuid".to_owned(),
        format!("/api/v1/brands/{}", creator.user_id),
    ] {
        app.call(ApiRequest::get(&missing).cookie(&creator.token))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(brand.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    app.call(ApiRequest::get(&uri).cookie(&creator.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

// ---------------------------------------------------------------- pays on time

#[sqlx::test(migrations = "../../migrations")]
async fn pays_on_time_counts_late_payments(db: PgPool) {
    let app = spawn_app(db).await;
    let (brand, creator) = parties(&app).await;
    let uri = format!("/api/v1/brands/{}", brand.user_id);
    let pays = |deal: &Value| deal["brand"]["pays_on_time"].clone();

    // One deal paid on time: still "new".
    let on_time = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Paid,
        )
        .await;
    assert_eq!(
        pays(&app.get_deal(&creator.token, on_time).await.json()),
        json!({"score": null, "paid_count": 1, "label": "new"})
    );

    // The second is paid a day late: 1 of 2 on time.
    let late = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Approved,
        )
        .await;
    let res = app
        .call(
            ApiRequest::post(&format!("/api/v1/dev/deals/{late}/backdate-payment-due"))
                .cookie(&brand.token),
        )
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    app.expect_action(&brand.token, late, "mark-paid", Some(&json!({})))
        .await;
    let half = json!({"score": 50, "paid_count": 2, "label": "score"});
    assert_eq!(pays(&app.get_deal(&creator.token, late).await.json()), half);
    assert_eq!(get(&app, &creator.token, &uri).await["pays_on_time"], half);

    // A third on time: 2 of 3 (67%), the same everywhere it shows.
    app.deal_at(
        &brand,
        &creator,
        &offer_body(&creator.username),
        Stage::Paid,
    )
    .await;
    let score = json!({"score": 67, "paid_count": 3, "label": "score"});
    assert_eq!(get(&app, &creator.token, &uri).await["pays_on_time"], score);
    let list = get(&app, &creator.token, "/api/v1/deals").await;
    for item in list["items"].as_array().unwrap() {
        assert_eq!(item["brand"]["pays_on_time"], score);
    }
    // Another brand on the same page keeps its own score.
    let newcomer = app.brand_with_sparks("newcomer", 1).await;
    app.offer(&newcomer.token, &creator.username).await;
    let list = get(&app, &creator.token, "/api/v1/deals").await;
    let newest = &list["items"][0];
    assert_eq!(newest["brand"]["id"], newcomer.user_id.to_string());
    assert_eq!(
        newest["brand"]["pays_on_time"],
        json!({"score": null, "paid_count": 0, "label": "new"})
    );
    assert_eq!(list["items"][1]["brand"]["pays_on_time"], score);
}
