//! `GET /creators`: brand discovery with filters, sorting, paging, Brand Pass filters
//! and the Creator Pass boost (SPEC §6, §9).

mod common;

use axum::http::{Method, StatusCode};
use common::{ApiRequest, Creator, PASSWORD, SignedIn, TestApp, spawn_app, unique_email};
use integrations::AccountType;
use integrations::instagram::{MockLogin, MockStyle};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// A creator signed in through the mock flow and onboarded.
async fn onboard(app: &TestApp, username: &str, followers: u64, profile: &Value) -> Creator {
    let login = MockLogin::new(
        username,
        followers,
        AccountType::MediaCreator,
        MockStyle::Natural,
    )
    .expect("valid mock login");
    let res = app.ig_login(&login, None).await;
    let token = res.session_token().expect("signed in");
    let me = app.me(&token).await.json();
    let mut body = json!({"niche": "fashion", "city": "lahore", "rate_reel_paisa": 1_500_000});
    for (key, value) in profile.as_object().expect("object") {
        body[key] = value.clone();
    }
    let res = app
        .call(
            ApiRequest::new(Method::PATCH, "/api/v1/me/creator-profile")
                .cookie(&token)
                .json(&body),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    Creator {
        user_id: me["user"]["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("user id"),
        username: login.username,
        token,
    }
}

/// Pins the scores the sorts and filters look at.
async fn set_scores(app: &TestApp, user_id: Uuid, realness: i16, er: f64) {
    sqlx::query(
        "UPDATE creator_profiles SET realness = $2, engagement_rate = $3::float8 WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(realness)
    .bind(er)
    .execute(&app.db)
    .await
    .expect("set scores");
}

async fn set_onboarded_days_ago(app: &TestApp, user_id: Uuid, days: i32) {
    sqlx::query(
        "UPDATE creator_profiles SET onboarded_at = now() - make_interval(days => $2) WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(days)
    .execute(&app.db)
    .await
    .expect("set onboarded_at");
}

/// A pass that is active (`active`) or ended yesterday.
async fn grant_pass(app: &TestApp, user_id: Uuid, kind: &str, active: bool) {
    let query = if active {
        sqlx::query(
            "INSERT INTO passes (id, user_id, kind, starts_at, ends_at) VALUES ($1, $2, $3, now() - interval '1 day', now() + interval '29 days')",
        )
    } else {
        sqlx::query(
            "INSERT INTO passes (id, user_id, kind, starts_at, ends_at) VALUES ($1, $2, $3, now() - interval '31 days', now() - interval '1 day')",
        )
    };
    query
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(kind)
        .execute(&app.db)
        .await
        .expect("insert pass");
}

async fn discover(app: &TestApp, token: &str, query: &str) -> common::TestResponse {
    app.call(ApiRequest::get(&format!("/api/v1/creators{query}")).cookie(token))
        .await
}

/// 200 and the page body.
#[track_caller]
fn page(res: &common::TestResponse) -> Value {
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

fn usernames(page: &Value) -> Vec<String> {
    page["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["username"].as_str().expect("username").to_owned())
        .collect()
}

async fn admin(app: &TestApp) -> String {
    let email = unique_email("admin");
    server::admin::create_admin(&app.db, &email, PASSWORD)
        .await
        .expect("admin");
    app.signin(&email, PASSWORD)
        .await
        .session_token()
        .expect("admin session")
}

// ---------------------------------------------------------------- results and cards

#[sqlx::test(migrations = "../../migrations")]
async fn lists_only_active_onboarded_creators_as_cards(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let shown = onboard(
        &app,
        "sana.styles",
        12_400,
        &json!({"rate_story_paisa": 500_000, "paid_only": true}),
    )
    .await;
    // Not onboarded, suspended and deleted creators are hidden.
    app.creator(1).await;
    let suspended = onboard(&app, "suspended.one", 9_000, &json!({})).await;
    let deleted = onboard(&app, "deleted.one", 9_000, &json!({})).await;
    sqlx::query("UPDATE users SET status = 'suspended' WHERE id = $1")
        .bind(suspended.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET deleted_at = now() WHERE id = $1")
        .bind(deleted.user_id)
        .execute(&app.db)
        .await
        .unwrap();

    let body = page(&discover(&app, &brand.token, "").await);
    assert_eq!(body["total"], 1);
    assert_eq!(body["page"], 1);
    assert_eq!(body["per_page"], 20);
    assert_eq!(usernames(&body), [shown.username.as_str()]);
    let card = &body["items"][0];
    assert_eq!(card["display_name"], "Sana Khan");
    assert_eq!(card["niche"], "fashion");
    assert_eq!(card["city"], "lahore");
    assert_eq!(card["followers_count"], 12_400);
    assert_eq!(card["paid_only"], true);
    assert_eq!(
        card["rates"],
        json!({"reel_paisa": 1_500_000, "story_paisa": 500_000, "post_paisa": null})
    );
    assert!(card["engagement_rate"].as_f64().unwrap() > 0.0);
    let realness = card["realness"].as_i64().unwrap();
    assert!(realness >= 75, "{realness}");
    assert_eq!(card["band"], "high");
    assert!(
        card["profile_picture_url"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
    let reasons = card["top_reasons"].as_array().unwrap();
    assert_eq!(reasons.len(), 2);
    for reason in reasons {
        assert!(reason["key"].is_string());
        assert!(reason["text"].as_str().is_some_and(|t| !t.is_empty()));
        assert!(["positive", "neutral", "negative"].contains(&reason["tone"].as_str().unwrap()));
        assert!(reason["value"].is_number() || reason["value"].is_null());
    }
    let thumbnails = card["recent_thumbnails"].as_array().unwrap();
    assert_eq!(thumbnails.len(), 3);
    assert!(
        thumbnails[0]["id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(
        thumbnails[0]["thumbnail_url"]
            .as_str()
            .unwrap()
            .starts_with("https://")
    );
    // Newest first: the same posts the public profile shows first.
    let profile = app
        .call(ApiRequest::get("/api/v1/creators/sana.styles").cookie(&brand.token))
        .await
        .json();
    let media = profile["recent_media"].as_array().unwrap();
    for (thumb, post) in thumbnails.iter().zip(media) {
        assert_eq!(thumb["id"], post["id"]);
        assert_eq!(thumb["thumbnail_url"], post["thumbnail_url"]);
    }
    assert!(media[0]["caption"].is_string());
    assert_eq!(card["boosted"], false);
    assert!(card.get("user_id").is_none() && card.get("email").is_none());
}

// ---------------------------------------------------------------- filters

#[sqlx::test(migrations = "../../migrations")]
async fn filters_narrow_the_results(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    onboard(&app, "lahore.fashion", 4_000, &json!({"paid_only": true})).await;
    onboard(
        &app,
        "karachi.food",
        15_000,
        &json!({"niche": "food", "city": "karachi"}),
    )
    .await;
    onboard(
        &app,
        "lahore.food",
        30_000,
        &json!({"niche": "food", "city": "lahore", "paid_only": true}),
    )
    .await;

    let names = |body: Value| {
        let mut names = usernames(&body);
        names.sort_unstable();
        (names, body["total"].as_i64().unwrap())
    };
    let cases: [(&str, &[&str]); 9] = [
        ("?niche=food", &["karachi.food", "lahore.food"]),
        ("?niche=FASHION", &["lahore.fashion"]),
        ("?city=lahore", &["lahore.fashion", "lahore.food"]),
        ("?min_followers=15000", &["karachi.food", "lahore.food"]),
        ("?max_followers=15000", &["karachi.food", "lahore.fashion"]),
        ("?min_followers=5000&max_followers=20000", &["karachi.food"]),
        ("?paid_only=true", &["lahore.fashion", "lahore.food"]),
        ("?paid_only=false", &["karachi.food"]),
        (
            "?niche=food&city=lahore&paid_only=true&min_followers=20000",
            &["lahore.food"],
        ),
    ];
    for (query, expected) in cases {
        let (found, total) = names(page(&discover(&app, &brand.token, query).await));
        assert_eq!(found, expected, "{query}");
        assert_eq!(total, i64::try_from(expected.len()).unwrap(), "{query}");
    }
    // Nothing matches: an empty page, not an error.
    let body = page(&discover(&app, &brand.token, "?niche=gaming").await);
    assert_eq!(body["items"], json!([]));
    assert_eq!(body["total"], 0);
    // Blank values (an empty form field) are ignored.
    let body = page(&discover(&app, &brand.token, "?niche=&city=&sort=&q=").await);
    assert_eq!(body["total"], 3);
}

#[sqlx::test(migrations = "../../migrations")]
async fn search_matches_username_and_display_name(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let baker = onboard(
        &app,
        "the_baker",
        5_000,
        &json!({"display_name": "Ayesha Bakes"}),
    )
    .await;
    onboard(&app, "thexbaker", 5_000, &json!({"display_name": "Bilal"})).await;
    onboard(
        &app,
        "chai.time",
        5_000,
        &json!({"display_name": "Sana 100% Chai"}),
    )
    .await;

    let search = |q: &str| {
        let query = format!(
            "?{}",
            url::form_urlencoded::Serializer::new(String::new())
                .append_pair("q", q)
                .finish()
        );
        let app = &app;
        let token = brand.token.clone();
        async move {
            let mut names = usernames(&page(&discover(app, &token, &query).await));
            names.sort_unstable();
            names
        }
    };
    assert_eq!(search("BAKER").await, ["the_baker", "thexbaker"]);
    assert_eq!(search("  @The_Baker ").await, [baker.username.as_str()]);
    // LIKE wildcards are literal: `_` and `%` only match themselves.
    assert_eq!(search("the_b").await, ["the_baker"]);
    assert_eq!(search("100%").await, ["chai.time"]);
    assert_eq!(search("%").await, ["chai.time"]);
    assert!(search("x_x").await.is_empty());
    // Display names, case-insensitive.
    assert_eq!(search("ayesha").await, ["the_baker"]);
    assert_eq!(search("sana 100").await, ["chai.time"]);
}

// ---------------------------------------------------------------- sorting

#[sqlx::test(migrations = "../../migrations")]
async fn sorts_by_realness_followers_er_and_newest(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let a = onboard(&app, "creator.a", 10_000, &json!({})).await;
    let b = onboard(&app, "creator.b", 30_000, &json!({})).await;
    let c = onboard(&app, "creator.c", 20_000, &json!({})).await;
    set_scores(&app, a.user_id, 90, 2.5).await;
    set_scores(&app, b.user_id, 60, 5.0).await;
    set_scores(&app, c.user_id, 75, 3.75).await;
    set_onboarded_days_ago(&app, a.user_id, 3).await;
    set_onboarded_days_ago(&app, b.user_id, 1).await;
    set_onboarded_days_ago(&app, c.user_id, 2).await;

    for (query, expected) in [
        ("", ["creator.a", "creator.c", "creator.b"]),
        ("?sort=realness", ["creator.a", "creator.c", "creator.b"]),
        ("?sort=followers", ["creator.b", "creator.c", "creator.a"]),
        ("?sort=er", ["creator.b", "creator.c", "creator.a"]),
        ("?sort=newest", ["creator.b", "creator.c", "creator.a"]),
        ("?sort=Followers", ["creator.b", "creator.c", "creator.a"]),
    ] {
        assert_eq!(
            usernames(&page(&discover(&app, &brand.token, query).await)),
            expected,
            "{query}"
        );
    }
    let body = page(&discover(&app, &brand.token, "?sort=er").await);
    assert_eq!(body["items"][0]["engagement_rate"], 5.0);
    assert_eq!(body["items"][1]["band"], "high");
    assert_eq!(body["items"][2]["band"], "high");
    assert_eq!(body["items"][0]["band"], "medium");

    // Ties are broken by account (newest account first), the same on every request.
    set_scores(&app, b.user_id, 90, 2.5).await;
    let first = usernames(&page(&discover(&app, &brand.token, "").await));
    assert_eq!(first, ["creator.b", "creator.a", "creator.c"]);
    for _ in 0..3 {
        assert_eq!(
            usernames(&page(&discover(&app, &brand.token, "").await)),
            first
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn creator_pass_boosts_the_realness_sort_only(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let plain = onboard(&app, "no.pass", 10_000, &json!({})).await;
    let boosted = onboard(&app, "has.pass", 20_000, &json!({})).await;
    let expired = onboard(&app, "old.pass", 30_000, &json!({})).await;
    let brand_pass_only = onboard(&app, "wrong.pass", 40_000, &json!({})).await;
    set_scores(&app, plain.user_id, 80, 3.0).await;
    set_scores(&app, boosted.user_id, 75, 3.0).await;
    set_scores(&app, expired.user_id, 78, 3.0).await;
    set_scores(&app, brand_pass_only.user_id, 77, 3.0).await;
    grant_pass(&app, boosted.user_id, "creator_pass", true).await;
    grant_pass(&app, expired.user_id, "creator_pass", false).await;
    grant_pass(&app, brand_pass_only.user_id, "brand_pass", true).await;

    // 75 + 10 = 85 beats 80; the shown score stays 75.
    let body = page(&discover(&app, &brand.token, "").await);
    assert_eq!(
        usernames(&body),
        ["has.pass", "no.pass", "old.pass", "wrong.pass"]
    );
    assert_eq!(body["items"][0]["realness"], 75);
    assert_eq!(body["items"][0]["boosted"], true);
    assert!(
        body["items"].as_array().unwrap()[1..]
            .iter()
            .all(|i| i["boosted"] == false)
    );

    // The boost is only a sort key: other sorts ignore it and nothing is "boosted".
    let body = page(&discover(&app, &brand.token, "?sort=followers").await);
    assert_eq!(
        usernames(&body),
        ["wrong.pass", "old.pass", "has.pass", "no.pass"]
    );
    assert!(
        body["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["boosted"] == false)
    );
    // Not enough to pass a much better creator.
    set_scores(&app, plain.user_id, 86, 3.0).await;
    let body = page(&discover(&app, &brand.token, "?sort=realness").await);
    assert_eq!(usernames(&body)[..2], ["no.pass", "has.pass"]);
}

// ---------------------------------------------------------------- paging

#[sqlx::test(migrations = "../../migrations")]
async fn pages_through_results_with_a_stable_total(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    for (i, realness) in [50_i16, 60, 70, 80, 90].into_iter().enumerate() {
        let creator = onboard(&app, &format!("page.creator{i}"), 5_000, &json!({})).await;
        set_scores(&app, creator.user_id, realness, 3.0).await;
    }
    let mut seen = Vec::new();
    for (page_no, expected_len) in [(1, 2), (2, 2), (3, 1), (4, 0)] {
        let body =
            page(&discover(&app, &brand.token, &format!("?per_page=2&page={page_no}")).await);
        assert_eq!(body["total"], 5);
        assert_eq!(body["page"], page_no);
        assert_eq!(body["per_page"], 2);
        assert_eq!(
            body["items"].as_array().unwrap().len(),
            expected_len,
            "page {page_no}"
        );
        seen.extend(usernames(&body));
    }
    assert_eq!(
        seen,
        [
            "page.creator4",
            "page.creator3",
            "page.creator2",
            "page.creator1",
            "page.creator0"
        ]
    );
    let body = page(&discover(&app, &brand.token, "?per_page=50").await);
    assert_eq!(body["per_page"], 50);
    assert_eq!(body["items"].as_array().unwrap().len(), 5);

    for (query, field) in [
        ("?per_page=51", "per_page"),
        ("?per_page=0", "per_page"),
        ("?page=0", "page"),
        ("?page=abc", "page"),
    ] {
        let res = discover(&app, &brand.token, query).await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], field, "{query}");
    }
}

// ---------------------------------------------------------------- Brand Pass filters

#[sqlx::test(migrations = "../../migrations")]
async fn pass_filters_need_an_active_brand_pass(db: PgPool) {
    let app = spawn_app(db).await;
    let strong = onboard(&app, "strong.one", 10_000, &json!({})).await;
    let weak = onboard(&app, "weak.one", 10_000, &json!({})).await;
    set_scores(&app, strong.user_id, 85, 4.5).await;
    set_scores(&app, weak.user_id, 40, 1.2).await;

    let without: SignedIn = app.signup("nopass").await;
    for query in ["?min_realness=70", "?min_er=3", "?min_er=0&min_realness=0"] {
        discover(&app, &without.token, query)
            .await
            .assert_problem(StatusCode::FORBIDDEN, "pass_required");
    }
    // Basic filters still work without a pass.
    assert_eq!(
        page(&discover(&app, &without.token, "?city=lahore").await)["total"],
        2
    );

    // An expired Brand Pass (or someone else's Creator Pass) doesn't count.
    let expired = app.signup("expired").await;
    grant_pass(&app, expired.user_id, "brand_pass", false).await;
    grant_pass(&app, expired.user_id, "creator_pass", true).await;
    discover(&app, &expired.token, "?min_realness=70")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "pass_required");

    let with = app.signup("withpass").await;
    grant_pass(&app, with.user_id, "brand_pass", true).await;
    for (query, expected) in [
        ("?min_realness=70", vec!["strong.one"]),
        ("?min_realness=40", vec!["strong.one", "weak.one"]),
        ("?min_er=4.5", vec!["strong.one"]),
        ("?min_er=1.2&sort=er", vec!["strong.one", "weak.one"]),
        ("?min_er=5", vec![]),
        ("?min_realness=80&min_er=4&city=lahore", vec!["strong.one"]),
    ] {
        assert_eq!(
            usernames(&page(&discover(&app, &with.token, query).await)),
            expected,
            "{query}"
        );
    }
    // Validation comes first.
    discover(&app, &without.token, "?min_realness=101")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

// ---------------------------------------------------------------- validation and access

#[sqlx::test(migrations = "../../migrations")]
async fn invalid_filters_are_422_with_field_errors(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let res = discover(
        &app,
        &brand.token,
        "?sort=random&niche=crypto&city=london&min_followers=20000&max_followers=5000&paid_only=maybe&min_er=abc",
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
            "city",
            "max_followers",
            "min_er",
            "niche",
            "paid_only",
            "sort"
        ]
    );
    let res = discover(&app, &brand.token, &format!("?q={}", "a".repeat(101))).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    discover(&app, &brand.token, "?min_followers=-1")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    // A repeated parameter can't be parsed at all.
    discover(&app, &brand.token, "?niche=food&niche=tech")
        .await
        .assert_problem(StatusCode::BAD_REQUEST, "bad_request");
}

#[sqlx::test(migrations = "../../migrations")]
async fn only_brands_can_discover(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = onboard(&app, "sana.styles", 12_400, &json!({})).await;
    app.get("/api/v1/creators")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    discover(&app, &creator.token, "")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    let admin = admin(&app).await;
    discover(&app, &admin, "")
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    // A stale cookie is 401, even with bad filters.
    discover(&app, &"A".repeat(43), "?sort=random")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    // An unverified brand can browse (verification gates offers and purchases).
    let brand = app.signup("brand").await;
    assert_eq!(page(&discover(&app, &brand.token, "").await)["total"], 1);
}
