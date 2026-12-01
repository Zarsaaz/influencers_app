//! `PATCH /me/brand-profile` and the industries option (SPEC §9).

mod common;

use axum::http::{Method, StatusCode};
use common::{ApiRequest, TestApp, spawn_app};
use serde_json::{Value, json};
use sqlx::PgPool;

async fn patch_profile(app: &TestApp, token: &str, body: &Value) -> common::TestResponse {
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/brand-profile")
            .cookie(token)
            .json(body),
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn brands_edit_their_profile(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;

    let res = patch_profile(
        &app,
        &brand.token,
        &json!({
            "brand_name": "  Noor   Threads ",
            "website": "noorthreads.example",
            "instagram_handle": "@Noor.Threads",
            "city": "LAHORE",
            "industry": "fashion",
            "about": " Lawn and pret.\r\n\r\n\r\nMade in Lahore. "
        }),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let me = res.json();
    assert_eq!(me["user"]["role"], "brand");
    assert_eq!(
        me["brand_profile"],
        json!({
            "brand_name": "Noor Threads",
            "website": "https://noorthreads.example",
            "instagram_handle": "noor.threads",
            "city": "lahore",
            "industry": "fashion",
            "about": "Lawn and pret.\n\nMade in Lahore.",
            "verified_at": null
        })
    );
    assert_eq!(me["creator_profile"], json!(null));
    assert_eq!(me["onboarding_complete"], true);

    // Omitted fields stay; null and blank clear optional ones.
    let me = patch_profile(
        &app,
        &brand.token,
        &json!({"website": null, "about": "  ", "city": "karachi"}),
    )
    .await
    .json();
    let profile = &me["brand_profile"];
    assert_eq!(profile["brand_name"], "Noor Threads");
    assert_eq!(profile["website"], json!(null));
    assert_eq!(profile["about"], json!(null));
    assert_eq!(profile["city"], "karachi");
    assert_eq!(profile["instagram_handle"], "noor.threads");

    // An empty patch changes nothing; GET /me shows the saved profile.
    let res = patch_profile(&app, &brand.token, &json!({})).await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(app.me(&brand.token).await.json()["brand_profile"], *profile);
}

#[sqlx::test(migrations = "../../migrations")]
async fn brand_profile_validation_is_422_with_field_errors(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let res = patch_profile(
        &app,
        &brand.token,
        &json!({
            "brand_name": "X",
            "website": "javascript:alert(1)",
            "instagram_handle": "chai co",
            "city": "london",
            "industry": "crypto",
            "about": "x".repeat(1001)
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
            "about",
            "brand_name",
            "city",
            "industry",
            "instagram_handle",
            "website"
        ]
    );
    // Nothing was saved.
    let me = app.me(&brand.token).await.json();
    assert_eq!(me["brand_profile"]["brand_name"], "Chai Co.");
    assert_eq!(me["brand_profile"]["city"], json!(null));

    // The brand name can't be cleared.
    let res = patch_profile(&app, &brand.token, &json!({"brand_name": null})).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "brand_name");
    for website in [
        "ftp://chai.pk",
        "https://localhost",
        &format!("https://chai.pk/{}", "a".repeat(190)),
    ] {
        patch_profile(&app, &brand.token, &json!({ "website": website }))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    // Wrong types are 422 invalid_body.
    patch_profile(&app, &brand.token, &json!({"city": 5}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_brands_edit_brand_profiles(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    patch_profile(&app, &creator.token, &json!({"brand_name": "Sana Co."}))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/brand-profile")
            .json(&json!({"brand_name": "Chai Co."})),
    )
    .await
    .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let brand = app.signup("brand").await;
    app.call(
        ApiRequest::new(Method::PATCH, "/api/v1/me/brand-profile")
            .cookie(&brand.token)
            .origin(None)
            .json(&json!({"brand_name": "Chai Co."})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn options_list_brand_industries(db: PgPool) {
    let app = spawn_app(db).await;
    let options = app.get("/api/v1/options").await.json();
    let keys: Vec<&str> = options["industries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "fashion",
            "beauty",
            "food_beverage",
            "tech",
            "education",
            "health_fitness",
            "travel",
            "retail",
            "services",
            "other"
        ]
    );
    assert_eq!(
        options["industries"][2],
        json!({"key": "food_beverage", "label_en": "Food and beverage", "label_ur": "Khana peena"})
    );
}
