//! Creator profile editing and onboarding, creator email, the public creator profile,
//! `GET /options` and `GET /me/creator-stats` (SPEC §1, §6, §9).

mod common;

use axum::http::{Method, StatusCode};
use common::{ApiRequest, TestApp, spawn_app, token_in, unique_email};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;

async fn patch_profile(app: &TestApp, token: &str, body: &Value) -> common::TestResponse {
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/creator-profile")
            .cookie(token)
            .json(body),
    )
    .await
}

async fn onboarded_at(app: &TestApp, user_id: uuid::Uuid) -> Option<OffsetDateTime> {
    sqlx::query_scalar("SELECT onboarded_at FROM creator_profiles WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(&app.db)
        .await
        .expect("creator profile")
}

// ---------------------------------------------------------------- PATCH /me/creator-profile

#[sqlx::test(migrations = "../../migrations")]
async fn onboarding_completes_with_niche_city_and_a_rate_or_barter(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;

    // Paid-only without a rate: saved, but not onboarded.
    let res = patch_profile(
        &app,
        &creator.token,
        &json!({"niche": "Fashion", "city": "lahore", "paid_only": true, "bio": " Hi!\r\n\r\n\r\nLahore "}),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let me = res.json();
    assert_eq!(me["onboarding_complete"], false);
    assert_eq!(me["creator_profile"]["niche"], "fashion");
    assert_eq!(me["creator_profile"]["bio"], "Hi!\n\nLahore");
    assert!(onboarded_at(&app, creator.user_id).await.is_none());

    // A rate completes it.
    let me = patch_profile(&app, &creator.token, &json!({"rate_story_paisa": 500_000}))
        .await
        .json();
    assert_eq!(me["onboarding_complete"], true);
    assert_eq!(me["creator_profile"]["rate_story_paisa"], 500_000);
    let first = onboarded_at(&app, creator.user_id)
        .await
        .expect("onboarded");
    assert!(me["creator_profile"]["onboarded_at"].is_string());

    // Later edits keep the first onboarding time.
    let me = patch_profile(
        &app,
        &creator.token,
        &json!({"display_name": "  Sana   K  "}),
    )
    .await
    .json();
    assert_eq!(me["creator_profile"]["display_name"], "Sana K");
    assert_eq!(onboarded_at(&app, creator.user_id).await, Some(first));

    // Barter creators need no rate.
    let other = app.creator(1).await;
    let me = patch_profile(
        &app,
        &other.token,
        &json!({"niche": "food", "city": "karachi"}),
    )
    .await
    .json();
    assert_eq!(me["onboarding_complete"], true);
    assert_eq!(me["creator_profile"]["paid_only"], false);
}

#[sqlx::test(migrations = "../../migrations")]
async fn profile_validation_is_422_with_field_errors(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    let res = patch_profile(
        &app,
        &creator.token,
        &json!({
            "display_name": "",
            "niche": "crypto",
            "city": "london",
            "bio": "x".repeat(1001),
            "rate_reel_paisa": 0,
            "rate_story_paisa": 10_000_001,
            "rate_post_paisa": -1
        }),
    )
    .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let mut fields: Vec<String> = res.json()["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap().to_owned())
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        [
            "bio",
            "city",
            "display_name",
            "niche",
            "rate_post_paisa",
            "rate_reel_paisa",
            "rate_story_paisa"
        ]
    );
    // Nothing was saved.
    let me = app.me(&creator.token).await.json();
    assert_eq!(me["creator_profile"]["niche"], json!(null));

    // Wrong types are 422 invalid_body; rates are integer paisa.
    patch_profile(&app, &creator.token, &json!({"rate_reel_paisa": 1500.5}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
    patch_profile(&app, &creator.token, &json!({"paid_only": "yes"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
}

#[sqlx::test(migrations = "../../migrations")]
async fn onboarded_profiles_must_stay_complete(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.onboarded_creator(0).await;
    let res = patch_profile(&app, &creator.token, &json!({"rate_reel_paisa": null})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "paid_only");
    patch_profile(&app, &creator.token, &json!({"niche": null}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    // Clearing the rate while accepting barter is fine; null clears the bio.
    let me = patch_profile(
        &app,
        &creator.token,
        &json!({"rate_reel_paisa": null, "paid_only": false, "bio": null}),
    )
    .await
    .json();
    assert_eq!(me["creator_profile"]["rate_reel_paisa"], json!(null));
    assert_eq!(me["creator_profile"]["bio"], json!(null));
    assert_eq!(me["onboarding_complete"], true);
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_creators_edit_creator_profiles(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    patch_profile(&app, &brand.token, &json!({"niche": "food"}))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/creator-profile")
            .json(&json!({"niche": "food"})),
    )
    .await
    .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let creator = app.creator(0).await;
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/creator-profile")
            .cookie(&creator.token)
            .origin(Some("https://evil.example"))
            .json(&json!({"niche": "food"})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
}

// ---------------------------------------------------------------- POST /me/email

#[sqlx::test(migrations = "../../migrations")]
async fn creators_add_and_verify_an_email(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    let email = unique_email("creator");
    let res = app
        .call(
            ApiRequest::post("/api/v1/me/email")
                .cookie(&creator.token)
                .json(&json!({"email": format!("  {}  ", email.to_uppercase())})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::ACCEPTED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let me = app.me(&creator.token).await.json();
    assert_eq!(me["user"]["email"], email.as_str());
    assert_eq!(me["user"]["email_verified_at"], json!(null));

    let emails = app.emails_to(&email).await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].text_body.contains("creator account"));
    assert!(emails[0].text_body.contains("Hi Sana Khan!"));
    let token = token_in(&emails[0].text_body, "/verify-email").expect("link");
    let res = app
        .post_json("/api/v1/auth/verify-email", &json!({"token": token}))
        .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let me = app.me(&creator.token).await.json();
    assert!(me["user"]["email_verified_at"].is_string());

    // The same verified email again: nothing to do.
    let res = app
        .call(
            ApiRequest::post("/api/v1/me/email")
                .cookie(&creator.token)
                .json(&json!({"email": email})),
        )
        .await;
    assert_eq!(res.status, StatusCode::ACCEPTED);
    assert_eq!(app.emails_to(&email).await.len(), 1);

    // A new email resets verification.
    let next = unique_email("creator2");
    app.call(
        ApiRequest::post("/api/v1/me/email")
            .cookie(&creator.token)
            .json(&json!({"email": next})),
    )
    .await;
    let me = app.me(&creator.token).await.json();
    assert_eq!(me["user"]["email"], next.as_str());
    assert_eq!(me["user"]["email_verified_at"], json!(null));
}

#[sqlx::test(migrations = "../../migrations")]
async fn creator_email_conflicts_validation_and_roles(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let creator = app.creator(0).await;

    let res = app
        .call(
            ApiRequest::post("/api/v1/me/email")
                .cookie(&creator.token)
                .json(&json!({"email": brand.email.to_uppercase()})),
        )
        .await;
    res.assert_problem(StatusCode::CONFLICT, "email_taken");
    let me = app.me(&creator.token).await.json();
    assert_eq!(me["user"]["email"], json!(null));

    app.call(
        ApiRequest::post("/api/v1/me/email")
            .cookie(&creator.token)
            .json(&json!({"email": "nope"})),
    )
    .await
    .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    app.call(
        ApiRequest::post("/api/v1/me/email")
            .cookie(&brand.token)
            .json(&json!({"email": unique_email("x")})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}

#[sqlx::test(migrations = "../../migrations")]
async fn creator_email_changes_are_rate_limited(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    for _ in 0..5 {
        let res = app
            .call(
                ApiRequest::post("/api/v1/me/email")
                    .cookie(&creator.token)
                    .json(&json!({"email": unique_email("rl")})),
            )
            .await;
        assert_eq!(res.status, StatusCode::ACCEPTED);
    }
    app.call(
        ApiRequest::post("/api/v1/me/email")
            .cookie(&creator.token)
            .json(&json!({"email": unique_email("rl")})),
    )
    .await
    .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
}

// ---------------------------------------------------------------- GET /creators/{username}

#[sqlx::test(migrations = "../../migrations")]
async fn public_profiles_show_rates_only_to_brands(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.onboarded_creator(0).await;

    let res = app.get("/api/v1/creators/Sana.Styles").await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let profile = res.json();
    assert_eq!(profile["username"], "sana.styles");
    assert_eq!(profile["display_name"], "Sana Khan");
    assert_eq!(profile["niche"], "fashion");
    assert_eq!(profile["city"], "lahore");
    assert_eq!(profile["followers_count"], 12_400);
    assert_eq!(profile["paid_only"], true);
    assert_eq!(profile["rates"], json!(null));
    assert!(profile["realness"].as_i64().unwrap() >= 75);
    assert!(profile["engagement_rate"].as_f64().unwrap() > 0.0);
    assert!(profile["member_since"].as_str().unwrap().ends_with('Z'));
    let breakdown = &profile["realness_breakdown"];
    assert_eq!(breakdown["score"], profile["realness"]);
    assert!(["high", "medium", "low"].contains(&breakdown["band"].as_str().unwrap()));
    assert_eq!(breakdown["insufficient_data"], false);
    let factor = &breakdown["factors"][0];
    assert_eq!(factor["key"], "engagement");
    assert_eq!(factor["max"], 40);
    assert!(factor["reason"]["key"].is_string());
    assert!(factor["reason"]["text"].is_string());
    assert!(breakdown["reasons"].as_array().unwrap().len() >= 5);
    let media = profile["recent_media"].as_array().unwrap();
    assert_eq!(media.len(), 12);
    assert!(
        media[0]["permalink"]
            .as_str()
            .unwrap()
            .starts_with("https://www.instagram.com/")
    );
    assert!(media[0]["posted_at"].as_str().unwrap() >= media[1]["posted_at"].as_str().unwrap());
    assert!(profile.get("email").is_none());

    // The creator (or another creator) still doesn't see rates.
    let res = app
        .call(ApiRequest::get("/api/v1/creators/sana.styles").cookie(&creator.token))
        .await;
    assert_eq!(res.json()["rates"], json!(null));

    // Brands do.
    let brand = app.signup("brand").await;
    let res = app
        .call(ApiRequest::get("/api/v1/creators/@sana.styles").cookie(&brand.token))
        .await;
    assert_eq!(
        res.json()["rates"],
        json!({"reel_paisa": 1_500_000, "story_paisa": null, "post_paisa": null})
    );

    // A stale or garbage cookie just means anonymous.
    let res = app
        .call(ApiRequest::get("/api/v1/creators/sana.styles").cookie(&"A".repeat(43)))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json()["rates"], json!(null));
}

#[sqlx::test(migrations = "../../migrations")]
async fn hidden_creators_are_404(db: PgPool) {
    let app = spawn_app(db).await;
    // Not onboarded.
    app.creator(1).await;
    app.get("/api/v1/creators/karachi.khaana")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Unknown and malformed usernames.
    app.get("/api/v1/creators/nobody.here")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.get("/api/v1/creators/bad%20name")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Suspended.
    let creator = app.onboarded_creator(0).await;
    assert_eq!(
        app.get("/api/v1/creators/sana.styles").await.status,
        StatusCode::OK
    );
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(creator.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    app.get("/api/v1/creators/sana.styles")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // Deleted.
    let other = app.onboarded_creator(2).await;
    sqlx::query("UPDATE users SET deleted_at = now() WHERE id = $1")
        .bind(other.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    app.get("/api/v1/creators/glowwithhira")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

// ---------------------------------------------------------------- GET /options

#[sqlx::test(migrations = "../../migrations")]
async fn options_are_public_with_stable_keys(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/v1/options").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.header("cache-control"), Some("public, max-age=300"));
    let options = res.json();
    let keys = |list: &str| -> Vec<String> {
        options[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["key"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(keys("niches").contains(&"modest_wear".to_owned()));
    assert_eq!(keys("niches").len(), 15);
    assert_eq!(keys("cities").len(), 12);
    assert_eq!(
        keys("deliverable_kinds"),
        ["reel", "story", "post", "carousel"]
    );
    assert_eq!(
        options["niches"][0],
        json!({"key": "fashion", "label_en": "Fashion", "label_ur": "Fashion"})
    );
    assert_eq!(
        options["products"][2],
        json!({
            "id": "brand_pass", "kind": "pass", "price_paisa": 129_900, "sparks": 10,
            "days": 30, "buyer": "brand", "label_en": "Brand Pass (30 days)",
            "label_ur": "Brand Pass (30 din)"
        })
    );
    assert_eq!(options["products"][0]["days"], json!(null));
}

// ---------------------------------------------------------------- GET /me/creator-stats

#[sqlx::test(migrations = "../../migrations")]
async fn creator_stats_has_snapshots_breakdown_and_media(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    // An older snapshot inside the window, and one outside it.
    let today = domain::calendar::karachi_date(OffsetDateTime::now_utc());
    for (days_ago, followers) in [(30, 11_000), (120, 9_000)] {
        sqlx::query(
            "INSERT INTO ig_snapshots (user_id, taken_on, followers_count, follows_count, media_count, engagement_rate, realness) VALUES ($1, $2, $3, 300, 200, 4.2, 80)",
        )
        .bind(creator.user_id)
        .bind(today - time::Duration::days(days_ago))
        .bind(followers)
        .execute(&app.db)
        .await
        .unwrap();
    }
    let res = app
        .call(ApiRequest::get("/api/v1/me/creator-stats").cookie(&creator.token))
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let stats = res.json();
    let snapshots = stats["snapshots"].as_array().unwrap();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(
        snapshots[0],
        json!({
            "taken_on": (today - time::Duration::days(30)).to_string(),
            "followers_count": 11_000,
            "engagement_rate": 4.2,
            "realness": 80
        })
    );
    assert_eq!(snapshots[1]["taken_on"], today.to_string());
    assert_eq!(snapshots[1]["followers_count"], 12_400);
    assert!(stats["realness_breakdown"]["score"].is_number());
    assert_eq!(stats["recent_media"].as_array().unwrap().len(), 12);

    let brand = app.signup("brand").await;
    app.call(ApiRequest::get("/api/v1/me/creator-stats").cookie(&brand.token))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
}
