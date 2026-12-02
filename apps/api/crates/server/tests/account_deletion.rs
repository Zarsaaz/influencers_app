//! `DELETE /me` (SPEC §9): anonymizing your own account. Who may, what proves it, the
//! open-deals guard, what is removed (credentials, profile details, Instagram data,
//! notifications, sessions), what stays for the other party, and starting over.

mod common;

use axum::http::{Method, StatusCode};
use common::{
    ApiRequest, Creator, PASSWORD, SignedIn, Stage, TestApp, offer_body, spawn_app, unique_email,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

fn delete_me(token: &str, body: &Value) -> ApiRequest {
    ApiRequest::new(Method::DELETE, "/api/v1/me")
        .cookie(token)
        .json(body)
}

async fn delete_creator(app: &TestApp, creator: &Creator) -> common::TestResponse {
    app.call(delete_me(&creator.token, &json!({"confirm": "DELETE"})))
        .await
}

async fn delete_brand(app: &TestApp, brand: &SignedIn) -> common::TestResponse {
    app.call(delete_me(
        &brand.token,
        &json!({"password": brand.password}),
    ))
    .await
}

#[track_caller]
fn assert_deleted(res: &common::TestResponse) {
    assert_eq!(
        res.status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let cookie = res.session_set_cookie().expect("clears the cookie");
    assert!(cookie.starts_with("dp_session=;"), "{cookie}");
    assert!(cookie.contains("Max-Age=0"), "{cookie}");
}

async fn rows(app: &TestApp, sql: &'static str, user_id: Uuid) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .bind(user_id)
        .fetch_one(&app.db)
        .await
        .expect("count")
}

/// `(actor, target, meta)` of the `user.delete` audit entries.
async fn deletion_audit(app: &TestApp) -> Vec<(Option<Uuid>, Option<Uuid>, Value)> {
    sqlx::query_as(
        "SELECT actor_id, target_id, meta FROM audit_log WHERE action = 'user.delete' ORDER BY created_at",
    )
    .fetch_all(&app.db)
    .await
    .expect("audit")
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_creator_deletes_their_account_and_its_instagram_data(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 2).await;
    let creator = app.onboarded_creator(0).await;
    app.verify_email_as(creator.user_id, &unique_email("creator"))
        .await;
    // A second device, and a finished deal the brand keeps in its history.
    let other_device = app.creator(0).await;
    assert_eq!(other_device.user_id, creator.user_id);
    let deal = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Completed,
        )
        .await;
    assert!(
        rows(
            &app,
            "SELECT count(*) FROM ig_media WHERE user_id = $1",
            creator.user_id
        )
        .await
            > 0
    );
    assert!(
        rows(
            &app,
            "SELECT count(*) FROM notifications WHERE user_id = $1",
            creator.user_id
        )
        .await
            > 0
    );

    assert_deleted(&delete_creator(&app, &other_device).await);

    // Every session is over.
    for token in [&creator.token, &other_device.token] {
        app.me(token)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
    // Credentials and personal details are gone; the row stays for the deal history.
    let (deleted, email, verified, name, bio, rate, onboarded): (
        bool,
        Option<String>,
        bool,
        String,
        Option<String>,
        Option<i64>,
        bool,
    ) = sqlx::query_as(
        "SELECT u.deleted_at IS NOT NULL, u.email::text, u.email_verified_at IS NOT NULL,
                c.display_name, c.bio, c.rate_reel_paisa, c.onboarded_at IS NOT NULL
         FROM users u JOIN creator_profiles c ON c.user_id = u.id WHERE u.id = $1",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert!(deleted);
    assert_eq!(email, None);
    assert!(!verified);
    assert_eq!(name, "Deleted account");
    assert_eq!((bio, rate), (None, None));
    assert!(onboarded, "kept, so the deal history still renders");
    for sql in [
        "SELECT count(*) FROM instagram_accounts WHERE user_id = $1",
        "SELECT count(*) FROM ig_media WHERE user_id = $1",
        "SELECT count(*) FROM ig_snapshots WHERE user_id = $1",
        "SELECT count(*) FROM notifications WHERE user_id = $1",
        "SELECT count(*) FROM email_tokens WHERE user_id = $1",
    ] {
        assert_eq!(rows(&app, sql, creator.user_id).await, 0, "{sql}");
    }
    let audit = deletion_audit(&app).await;
    assert_eq!(audit.len(), 1);
    let (actor, target, meta) = &audit[0];
    assert_eq!(
        (*actor, *target),
        (Some(creator.user_id), Some(creator.user_id))
    );
    assert_eq!(meta["role"], "creator");
    assert!(
        meta["deleted_notifications"].as_u64().unwrap() > 0,
        "{meta}"
    );

    // Hidden from discovery and the public profile; offers can't reach it.
    let profile_uri = format!("/api/v1/creators/{}", creator.username);
    app.get(&profile_uri)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let cards = app
        .call(ApiRequest::get("/api/v1/creators").cookie(&brand.token))
        .await
        .json();
    assert_eq!(cards["total"], 0, "{cards}");
    app.send_offer(&brand.token, &offer_body(&creator.username))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    // The brand still has the deal, with the creator shown as deleted.
    let view = app.get_deal(&brand.token, deal).await;
    assert_eq!(view.status, StatusCode::OK);
    let view = view.json();
    assert_eq!(view["status"], "completed");
    assert_eq!(view["creator"]["display_name"], "Deleted account");
    assert_eq!(view["creator"]["username"], Value::Null);
    assert_eq!(view["creator"]["profile_picture_url"], Value::Null);
    let list = app
        .call(ApiRequest::get("/api/v1/deals").cookie(&brand.token))
        .await
        .json();
    assert_eq!(list["total"], 1, "{list}");

    // The same Instagram account can start over: a brand-new, un-onboarded creator.
    let again = app.creator(0).await;
    assert_ne!(again.user_id, creator.user_id);
    let me = app.me(&again.token).await.json();
    assert_eq!(me["onboarding_complete"], false);
    assert_eq!(me["instagram"]["username"], creator.username.as_str());
    assert_eq!(me["user"]["email"], Value::Null);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_brand_deletes_its_account_with_its_password(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 3).await;
    let campaign = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let deal = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Completed,
        )
        .await;
    let other_device = app
        .signin(&brand.email, PASSWORD)
        .await
        .session_token()
        .unwrap();

    // A wrong or missing password changes nothing.
    let res = app
        .call(delete_me(
            &brand.token,
            &json!({"password": "Not-My-Password-1"}),
        ))
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "password");
    let res = app
        .call(delete_me(&brand.token, &json!({"confirm": "DELETE"})))
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "password");
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);

    assert_deleted(&delete_brand(&app, &brand).await);

    for token in [&brand.token, &other_device] {
        app.me(token)
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
    // No email and no password: signing in again is impossible.
    app.signin(&brand.email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    let (email, hash, name, website, verified, status): (
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        bool,
        String,
    ) = sqlx::query_as(
        "SELECT u.email::text, u.password_hash, b.brand_name, b.website,
                b.verified_at IS NOT NULL, c.status
         FROM users u JOIN brand_profiles b ON b.user_id = u.id
         JOIN campaigns c ON c.brand_id = u.id WHERE u.id = $1 AND c.id = $2",
    )
    .bind(brand.user_id)
    .bind(campaign)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!((email, hash), (None, None));
    assert_eq!(name, "Deleted brand");
    assert_eq!(website, None);
    assert!(!verified);
    assert_eq!(status, "closed", "open campaigns close");
    let audit = deletion_audit(&app).await;
    assert_eq!(audit.len(), 1);
    let (actor, target, meta) = &audit[0];
    assert_eq!(
        (*actor, *target),
        (Some(brand.user_id), Some(brand.user_id))
    );
    assert_eq!(meta["role"], "brand");
    assert_eq!(meta["closed_campaigns"], 1);
    // The Sparks ledger and wallet stay consistent.
    app.assert_ledger_invariant(brand.user_id).await;

    // The public brand page is gone; the creator keeps the deal, from "Deleted brand".
    app.call(ApiRequest::get(&format!("/api/v1/brands/{}", brand.user_id)).cookie(&creator.token))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let view = app.get_deal(&creator.token, deal).await.json();
    assert_eq!(view["brand"]["brand_name"], "Deleted brand");
    assert_eq!(view["brand"]["instagram_handle"], Value::Null);
    let campaigns = app
        .call(ApiRequest::get("/api/v1/campaigns").cookie(&creator.token))
        .await
        .json();
    assert_eq!(campaigns["total"], 0, "{campaigns}");

    // Its email is free for a new account.
    let res = app.signup_brand(&brand.email, PASSWORD, "Chai Co.").await;
    assert_eq!(res.status, StatusCode::CREATED);
}

#[sqlx::test(migrations = "../../migrations")]
async fn open_deals_block_deletion_on_both_sides(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 1).await;
    let creator = app.onboarded_creator(0).await;
    let deal = app.offer(&brand.token, &creator.username).await;

    let res = delete_brand(&app, &brand).await;
    res.assert_problem(StatusCode::CONFLICT, "active_deals");
    assert!(
        res.json()["detail"]
            .as_str()
            .unwrap()
            .contains("open deals")
    );
    delete_creator(&app, &creator)
        .await
        .assert_problem(StatusCode::CONFLICT, "active_deals");
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);
    assert_eq!(app.me(&creator.token).await.status, StatusCode::OK);

    // In progress and in dispute still count.
    app.expect_action(&creator.token, deal, "accept", None)
        .await;
    delete_creator(&app, &creator)
        .await
        .assert_problem(StatusCode::CONFLICT, "active_deals");
    app.expect_action(
        &creator.token,
        deal,
        "dispute",
        Some(&json!({"reason": "The brand stopped answering."})),
    )
    .await;
    delete_brand(&app, &brand)
        .await
        .assert_problem(StatusCode::CONFLICT, "active_deals");
    assert!(deletion_audit(&app).await.is_empty());

    // Once the deal is closed (an admin resolves the dispute), both may leave.
    sqlx::query("UPDATE deals SET status = 'cancelled', closed_at = now() WHERE id = $1")
        .bind(deal)
        .execute(&app.db)
        .await
        .unwrap();
    assert_deleted(&delete_creator(&app, &creator).await);
    assert_deleted(&delete_brand(&app, &brand).await);
    assert_eq!(deletion_audit(&app).await.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn who_may_delete_and_what_proves_it(db: PgPool) {
    let app = spawn_app(db).await;

    // Anonymous, admins, a missing body.
    app.call(ApiRequest::new(Method::DELETE, "/api/v1/me").json(&json!({"confirm": "DELETE"})))
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let admin = app.admin().await;
    app.call(delete_me(&admin.token, &json!({"password": PASSWORD})))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    assert_eq!(app.me(&admin.token).await.status, StatusCode::OK);

    // Creators type DELETE exactly.
    let creator = app.creator(1).await;
    for body in [
        json!({}),
        json!({"confirm": "delete"}),
        json!({"password": "x"}),
    ] {
        let res = app.call(delete_me(&creator.token, &body)).await;
        res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
        assert_eq!(res.json()["errors"][0]["field"], "confirm", "{body}");
    }
    let res = app
        .call(
            ApiRequest::new(Method::DELETE, "/api/v1/me")
                .cookie(&creator.token)
                .origin(None)
                .json(&json!({"confirm": "DELETE"})),
        )
        .await;
    res.assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    // A creator who never finished onboarding can leave too.
    assert_deleted(&delete_creator(&app, &creator).await);
    app.me(&creator.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test(migrations = "../../migrations")]
async fn deletion_attempts_are_rate_limited(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("ratelimit").await;
    for _ in 0..5 {
        app.call(delete_me(
            &brand.token,
            &json!({"password": "Wrong-Password-11"}),
        ))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let res = delete_brand(&app, &brand).await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    assert_eq!(app.me(&brand.token).await.status, StatusCode::OK);
}
