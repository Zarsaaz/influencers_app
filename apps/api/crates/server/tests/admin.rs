//! `/admin/*` (SPEC §1, §4, §9 Admin): who may call it, suspensions (sessions, sign-in,
//! discovery), brand verification, Spark adjustments, closing reports and disputes,
//! the lists, platform stats, the audit trail and `create-admin` session revocation.

mod common;

use axum::http::{Method, StatusCode};
use common::{
    ApiRequest, DEAD_REDIS_URL, PASSWORD, SignedIn, Stage, TestApp, campaign_body, offer_body,
    spawn_app, unique_email,
};
use integrations::instagram::MOCK_PERSONAS;
use secrecy::SecretString;
use serde_json::{Value, json};
use server::admin::{CreateAdminError, CreateAdminOutcome, create_admin_and_revoke};
use server::auth::SessionStore;
use sqlx::PgPool;
use uuid::Uuid;

async fn admin_get(app: &TestApp, token: &str, uri: &str) -> common::TestResponse {
    app.call(ApiRequest::get(uri).cookie(token)).await
}

async fn admin_post(
    app: &TestApp,
    token: &str,
    uri: &str,
    body: Option<&Value>,
) -> common::TestResponse {
    let mut request = ApiRequest::post(uri).cookie(token);
    if let Some(body) = body {
        request = request.json(body);
    }
    app.call(request).await
}

#[track_caller]
fn ok(res: &common::TestResponse) -> Value {
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()
}

/// `(action, actor, target_id)` of every audit entry, oldest first.
async fn audit(app: &TestApp) -> Vec<(String, Option<Uuid>, Option<Uuid>)> {
    sqlx::query_as("SELECT action, actor_id, target_id FROM audit_log ORDER BY created_at, id")
        .fetch_all(&app.db)
        .await
        .expect("audit log")
}

async fn audit_actions(app: &TestApp, prefix: &str) -> Vec<String> {
    audit(app)
        .await
        .into_iter()
        .map(|(action, _, _)| action)
        .filter(|action| action.starts_with(prefix))
        .collect()
}

async fn suspend(app: &TestApp, admin: &SignedIn, user_id: Uuid) -> common::TestResponse {
    admin_post(
        app,
        &admin.token,
        &format!("/api/v1/admin/users/{user_id}/suspend"),
        Some(&json!({"reason": "Bought followers"})),
    )
    .await
}

async fn unsuspend(app: &TestApp, admin: &SignedIn, user_id: Uuid) -> common::TestResponse {
    admin_post(
        app,
        &admin.token,
        &format!("/api/v1/admin/users/{user_id}/unsuspend"),
        None,
    )
    .await
}

async fn report(app: &TestApp, token: &str, target: Uuid, deal: Option<Uuid>) -> Uuid {
    let res = app
        .call(
            ApiRequest::post("/api/v1/reports")
                .cookie(token)
                .json(&json!({
                    "target_user_id": target,
                    "deal_id": deal,
                    "reason": "harassment",
                    "details": "Rude messages in the deal chat."
                })),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    res.json()["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("report id")
}

// ---------------------------------------------------------------- access

#[sqlx::test(migrations = "../../migrations")]
async fn admin_endpoints_need_an_admin(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.signup("brand").await;
    let creator = app.creator(0).await;
    let id = Uuid::now_v7();
    let gets = [
        "/api/v1/admin/stats".to_owned(),
        "/api/v1/admin/users".to_owned(),
        format!("/api/v1/admin/users/{id}"),
        "/api/v1/admin/reports".to_owned(),
        "/api/v1/admin/orders".to_owned(),
        "/api/v1/admin/deals".to_owned(),
        format!("/api/v1/admin/deals/{id}"),
        "/api/v1/admin/audit".to_owned(),
    ];
    let posts = [
        format!("/api/v1/admin/users/{id}/suspend"),
        format!("/api/v1/admin/users/{id}/unsuspend"),
        format!("/api/v1/admin/users/{id}/sparks"),
        format!("/api/v1/admin/brands/{id}/verify"),
        format!("/api/v1/admin/brands/{id}/unverify"),
        format!("/api/v1/admin/reports/{id}/resolve"),
        format!("/api/v1/admin/deals/{id}/resolve"),
    ];
    let requests = gets
        .iter()
        .map(|uri| (Method::GET, uri))
        .chain(posts.iter().map(|uri| (Method::POST, uri)));
    for (method, uri) in requests {
        let build = || {
            let request = ApiRequest::new(method.clone(), uri);
            if method == Method::POST {
                request.json(&json!({}))
            } else {
                request
            }
        };
        app.call(build())
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
        for token in [&brand.token, &creator.token] {
            app.call(build().cookie(token))
                .await
                .assert_problem(StatusCode::FORBIDDEN, "forbidden");
        }
    }
    // Admin writes are CSRF-checked like the rest of the API.
    let admin = app.admin().await;
    app.call(
        ApiRequest::post(&format!("/api/v1/admin/users/{}/suspend", brand.user_id))
            .cookie(&admin.token)
            .origin(None)
            .json(&json!({"reason": "Spam"})),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    assert!(audit_actions(&app, "user.").await.is_empty());
}

// ---------------------------------------------------------------- suspension

#[sqlx::test(migrations = "../../migrations")]
async fn suspending_a_creator_locks_them_out_and_hides_them(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.brand_with_sparks("brand", 2).await;
    let creator = app.onboarded_creator(0).await;
    // A second device that stays untouched while the account is suspended.
    let other_device = app.creator(0).await;
    assert_eq!(other_device.user_id, creator.user_id);
    let profile_uri = format!("/api/v1/creators/{}", creator.username);
    let listed = |page: &Value| {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|card| card["username"] == creator.username.as_str())
    };
    let cards = ok(&admin_get(&app, &brand.token, "/api/v1/creators").await);
    assert!(listed(&cards));
    let card = &cards["items"][0];
    assert_eq!(card["id"], creator.user_id.to_string());
    let profile = ok(&admin_get(&app, &brand.token, &profile_uri).await);
    assert_eq!(profile["id"], creator.user_id.to_string());

    let user = ok(&suspend(&app, &admin, creator.user_id).await);
    assert_eq!(user["status"], "suspended");
    assert_eq!(user["suspended_reason"], "Bought followers");
    assert_eq!(user["role"], "creator");
    assert_eq!(user["display"], creator.username.as_str());

    // The open session learns why it stops working (once: it is ended on the spot),
    // and Instagram sign-in is refused.
    app.me(&creator.token)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "account_suspended");
    app.me(&creator.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let login = app.ig_login(&MOCK_PERSONAS[0].login(), None).await;
    assert!(
        login
            .header("location")
            .is_some_and(|l| l.ends_with("/signin?error=account_suspended")),
        "{:?}",
        login.header("location")
    );
    // Hidden from discovery, the public profile and offers.
    assert!(!listed(&ok(&admin_get(
        &app,
        &brand.token,
        "/api/v1/creators"
    )
    .await)));
    admin_get(&app, &brand.token, &profile_uri)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.get(&profile_uri)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.send_offer(&brand.token, &offer_body(&creator.username))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    // Unsuspending restores everything.
    let user = ok(&unsuspend(&app, &admin, creator.user_id).await);
    assert_eq!(user["status"], "active");
    assert_eq!(user["suspended_reason"], Value::Null);
    assert!(listed(&ok(&admin_get(
        &app,
        &brand.token,
        "/api/v1/creators"
    )
    .await)));
    ok(&admin_get(&app, &brand.token, &profile_uri).await);
    // Sessions from before the unsuspension never come back; signing in works again.
    app.me(&other_device.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let again = app.creator(0).await;
    assert_eq!(again.user_id, creator.user_id);
    assert_eq!(app.me(&again.token).await.status, StatusCode::OK);

    assert_eq!(
        audit(&app)
            .await
            .into_iter()
            .filter(|(action, _, _)| action.starts_with("user."))
            .collect::<Vec<_>>(),
        [
            (
                "user.suspend".to_owned(),
                Some(admin.user_id),
                Some(creator.user_id)
            ),
            (
                "user.unsuspend".to_owned(),
                Some(admin.user_id),
                Some(creator.user_id)
            ),
        ]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn suspending_a_brand_blocks_sign_in_and_hides_its_campaigns(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.campaign_brand("brand", 0).await;
    let campaign = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let campaign_ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let list = ok(&admin_get(&app, &creator.token, "/api/v1/campaigns").await);
    assert_eq!(campaign_ids(&list), [campaign.to_string()]);

    ok(&suspend(&app, &admin, brand.user_id).await);
    // The existing cookie stops working, with the reason; signing in is refused.
    let res = app.me(&brand.token).await;
    res.assert_problem(StatusCode::FORBIDDEN, "account_suspended");
    assert!(
        res.json()["detail"]
            .as_str()
            .is_some_and(|d| d.contains("suspended"))
    );
    app.me(&brand.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.signin(&brand.email, &brand.password)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "account_suspended");
    // Creators no longer see the brand or its campaigns.
    let list = ok(&admin_get(&app, &creator.token, "/api/v1/campaigns").await);
    assert!(campaign_ids(&list).is_empty());
    admin_get(
        &app,
        &creator.token,
        &format!("/api/v1/brands/{}", brand.user_id),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");

    ok(&unsuspend(&app, &admin, brand.user_id).await);
    let res = app.signin(&brand.email, &brand.password).await;
    assert_eq!(res.status, StatusCode::OK);
    let list = ok(&admin_get(&app, &creator.token, "/api/v1/campaigns").await);
    assert_eq!(campaign_ids(&list), [campaign.to_string()]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn suspension_rules(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let other_admin = app.admin().await;
    let brand = app.signup("brand").await;

    // Not yourself, not another admin.
    suspend(&app, &admin, admin.user_id)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    suspend(&app, &admin, other_admin.user_id)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // A reason is required (3-500 characters), checked before anything else.
    for reason in [json!(null), json!("no"), json!("x".repeat(501))] {
        admin_post(
            &app,
            &admin.token,
            &format!("/api/v1/admin/users/{}/suspend", brand.user_id),
            Some(&json!({ "reason": reason })),
        )
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    // Twice is a conflict; so is unsuspending an active account.
    unsuspend(&app, &admin, brand.user_id)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    ok(&suspend(&app, &admin, brand.user_id).await);
    suspend(&app, &admin, brand.user_id)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // Unknown ids are 404.
    suspend(&app, &admin, Uuid::now_v7())
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    admin_post(
        &app,
        &admin.token,
        "/api/v1/admin/users/not-a-uuid/unsuspend",
        None,
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(audit_actions(&app, "user.").await, ["user.suspend"]);
}

// ---------------------------------------------------------------- brands

#[sqlx::test(migrations = "../../migrations")]
async fn verifying_and_unverifying_a_brand(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.campaign_brand("brand", 0).await;
    app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let brand_uri = format!("/api/v1/brands/{}", brand.user_id);
    let verify_uri = format!("/api/v1/admin/brands/{}/verify", brand.user_id);
    let unverify_uri = format!("/api/v1/admin/brands/{}/unverify", brand.user_id);
    assert_eq!(
        ok(&admin_get(&app, &creator.token, &brand_uri).await)["verified"],
        false
    );

    let user = ok(&admin_post(&app, &admin.token, &verify_uri, None).await);
    assert_eq!(user["verified_brand"], true);
    assert_eq!(
        ok(&admin_get(&app, &creator.token, &brand_uri).await)["verified"],
        true
    );
    let campaigns = ok(&admin_get(&app, &creator.token, "/api/v1/campaigns").await);
    assert_eq!(campaigns["items"][0]["brand"]["verified"], true);
    assert!(
        ok(&app.me(&brand.token).await)["brand_profile"]["verified_at"]
            .as_str()
            .is_some()
    );
    assert!(
        app.notification_kinds(brand.user_id)
            .await
            .contains(&("brand_verified".to_owned(), false))
    );
    // Verifying again changes nothing (no second audit entry or notification).
    ok(&admin_post(&app, &admin.token, &verify_uri, None).await);

    let user = ok(&admin_post(&app, &admin.token, &unverify_uri, None).await);
    assert_eq!(user["verified_brand"], false);
    assert_eq!(
        ok(&admin_get(&app, &creator.token, &brand_uri).await)["verified"],
        false
    );
    ok(&admin_post(&app, &admin.token, &unverify_uri, None).await);
    assert_eq!(
        audit_actions(&app, "brand.").await,
        ["brand.verify", "brand.unverify"]
    );
    let notified = app
        .notification_kinds(brand.user_id)
        .await
        .into_iter()
        .filter(|(kind, _)| kind == "brand_verified")
        .count();
    assert_eq!(notified, 1);

    // Only brands have the badge.
    admin_post(
        &app,
        &admin.token,
        &format!("/api/v1/admin/brands/{}/verify", creator.user_id),
        None,
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

// ---------------------------------------------------------------- sparks

#[sqlx::test(migrations = "../../migrations")]
async fn adjusting_a_brands_sparks(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.signup("brand").await;
    let creator = app.creator(0).await;
    let uri = format!("/api/v1/admin/users/{}/sparks", brand.user_id);
    let adjust = |delta: i64| json!({"delta": delta, "note": "  Goodwill   credit "});

    let res = ok(&admin_post(&app, &admin.token, &uri, Some(&adjust(5))).await);
    assert_eq!(
        res,
        json!({"user_id": brand.user_id, "delta": 5, "sparks": 5})
    );
    let res = ok(&admin_post(&app, &admin.token, &uri, Some(&adjust(-3))).await);
    assert_eq!(res["sparks"], 2);
    assert_eq!(app.sparks(brand.user_id).await, 2);
    // Never below zero.
    admin_post(&app, &admin.token, &uri, Some(&adjust(-3)))
        .await
        .assert_problem(StatusCode::CONFLICT, "insufficient_sparks");
    assert_eq!(app.sparks(brand.user_id).await, 2);

    // The ledger shows both rows with the note; the brand sees them.
    let ledger = ok(&admin_get(&app, &brand.token, "/api/v1/billing/ledger").await);
    let rows: Vec<(i64, String, String)> = ledger["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["delta"].as_i64().unwrap(),
                row["reason"].as_str().unwrap().to_owned(),
                row["note"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (-3, "admin_adjust".to_owned(), "Goodwill credit".to_owned()),
            (5, "admin_adjust".to_owned(), "Goodwill credit".to_owned()),
        ]
    );

    // Validation, creators and unknown users.
    for body in [
        json!({"delta": 0, "note": "Nothing"}),
        json!({"delta": 1001, "note": "Too many"}),
        json!({"delta": 1, "note": "no"}),
        json!({"note": "No delta"}),
    ] {
        admin_post(&app, &admin.token, &uri, Some(&body))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
    let res = admin_post(
        &app,
        &admin.token,
        &format!("/api/v1/admin/users/{}/sparks", creator.user_id),
        Some(&adjust(1)),
    )
    .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "delta");
    admin_post(
        &app,
        &admin.token,
        &format!("/api/v1/admin/users/{}/sparks", Uuid::now_v7()),
        Some(&adjust(1)),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        audit_actions(&app, "sparks.").await,
        ["sparks.adjust", "sparks.adjust"]
    );
    app.assert_ledger_invariant(creator.user_id).await;
}

// ---------------------------------------------------------------- reports

#[sqlx::test(migrations = "../../migrations")]
async fn admins_review_and_close_reports(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.brand_with_sparks("brand", 1).await;
    let creator = app.onboarded_creator(0).await;
    let deal = app.offer(&brand.token, &creator.username).await;
    let on_deal = report(&app, &creator.token, brand.user_id, Some(deal)).await;
    let general = report(&app, &brand.token, creator.user_id, None).await;

    let open = ok(&admin_get(&app, &admin.token, "/api/v1/admin/reports?status=open").await);
    assert_eq!(open["total"], 2);
    let item = open["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == on_deal.to_string())
        .unwrap()
        .clone();
    assert_eq!(item["reason"], "harassment");
    assert_eq!(item["reporter"]["id"], creator.user_id.to_string());
    assert_eq!(item["reporter"]["display"], creator.username.as_str());
    assert_eq!(item["target"]["display"], "Chai Co.");
    assert_eq!(item["target"]["role"], "brand");
    assert_eq!(item["deal"]["id"], deal.to_string());
    assert_eq!(item["deal"]["status"], "offered");
    assert_eq!(item["resolved_by"], Value::Null);
    let by_target = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/reports?target_user_id={}", creator.user_id),
    )
    .await);
    assert_eq!(by_target["total"], 1);
    assert_eq!(by_target["items"][0]["id"], general.to_string());

    let resolve = |id: Uuid, body: Value| {
        let app = &app;
        let token = admin.token.clone();
        async move {
            admin_post(
                app,
                &token,
                &format!("/api/v1/admin/reports/{id}/resolve"),
                Some(&body),
            )
            .await
        }
    };
    resolve(on_deal, json!({"status": "open", "note": "ok"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    resolve(
        Uuid::now_v7(),
        json!({"status": "resolved", "note": "Warned them."}),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let closed = ok(&resolve(
        on_deal,
        json!({"status": "resolved", "note": "Warned the brand about tone."}),
    )
    .await);
    assert_eq!(closed["status"], "resolved");
    assert_eq!(closed["resolution_note"], "Warned the brand about tone.");
    assert_eq!(closed["resolved_by"]["id"], admin.user_id.to_string());
    // Only open reports can be closed.
    resolve(
        on_deal,
        json!({"status": "dismissed", "note": "Changed my mind."}),
    )
    .await
    .assert_problem(StatusCode::CONFLICT, "invalid_state");
    let dismissed =
        ok(&resolve(general, json!({"status": "dismissed", "note": "No proof."})).await);
    assert_eq!(dismissed["status"], "dismissed");

    // Reporters hear back (without the admin's note).
    let (kind, body, link): (String, String, Option<String>) = sqlx::query_as(
        "SELECT kind, body, link FROM notifications WHERE user_id = $1 AND kind LIKE 'report_%'",
    )
    .bind(creator.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(kind, "report_resolved");
    assert!(body.contains("took action"));
    assert!(!body.contains("tone"));
    assert_eq!(link, Some(format!("/creator/deals/{deal}")));
    assert!(
        app.notification_kinds(brand.user_id)
            .await
            .contains(&("report_dismissed".to_owned(), false))
    );
    assert_eq!(
        ok(&admin_get(&app, &admin.token, "/api/v1/admin/reports?status=open").await)["total"],
        0
    );
    assert_eq!(
        audit_actions(&app, "report.").await,
        [
            "report.create",
            "report.create",
            "report.resolve",
            "report.resolve"
        ]
    );
}

// ---------------------------------------------------------------- disputes

#[sqlx::test(migrations = "../../migrations")]
async fn admins_close_disputes_either_way(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.brand_with_sparks("brand", 2).await;
    let creator = app.onboarded_creator(0).await;
    let creator_email = unique_email("creator");
    app.verify_email_as(creator.user_id, &creator_email).await;
    let second = app.onboarded_creator(1).await;
    let disputed = app
        .deal_at(
            &brand,
            &creator,
            &offer_body(&creator.username),
            Stage::Submitted,
        )
        .await;
    assert_eq!(
        app.post_message(&brand.token, disputed, "Hello?")
            .await
            .status,
        StatusCode::CREATED
    );
    app.expect_action(
        &brand.token,
        disputed,
        "dispute",
        Some(&json!({"reason": "The reel was deleted."})),
    )
    .await;
    let accepted = app
        .deal_at(
            &brand,
            &second,
            &offer_body(&second.username),
            Stage::Accepted,
        )
        .await;
    let sparks = app.sparks(brand.user_id).await;
    let resolve = |id: Uuid, body: Value| {
        let app = &app;
        let token = admin.token.clone();
        async move {
            admin_post(
                app,
                &token,
                &format!("/api/v1/admin/deals/{id}/resolve"),
                Some(&body),
            )
            .await
        }
    };

    // The admin view of any deal, and the disputed list.
    let detail = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/deals/{disputed}"),
    )
    .await);
    assert_eq!(detail["deal"]["status"], "disputed");
    assert_eq!(detail["deal"]["allowed_actions"], json!([]));
    assert_eq!(detail["deal"]["can_review"], false);
    assert_eq!(detail["deal"]["dispute_reason"], "The reel was deleted.");
    assert_eq!(detail["messages_count"], 1);
    assert_eq!(detail["can_resolve"], true);
    assert_eq!(detail["reports"], json!([]));
    let list = ok(&admin_get(&app, &admin.token, "/api/v1/admin/deals?status=disputed").await);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["id"], disputed.to_string());
    assert_eq!(list["items"][0]["brand"]["display"], "Chai Co.");
    assert_eq!(
        list["items"][0]["creator"]["display"],
        creator.username.as_str()
    );
    assert_eq!(list["items"][0]["dispute_reason"], "The reel was deleted.");
    let found = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/deals?q={}", second.username),
    )
    .await);
    assert_eq!(found["total"], 1);
    assert_eq!(found["items"][0]["id"], accepted.to_string());
    admin_get(&app, &admin.token, "/api/v1/admin/deals?status=nope")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    // Validation first, then 404 / 409.
    resolve(disputed, json!({"status": "paid", "note": "x"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    resolve(
        Uuid::now_v7(),
        json!({"status": "completed", "note": "Done."}),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    resolve(accepted, json!({"status": "completed", "note": "Done."}))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    let done = ok(&resolve(
        disputed,
        json!({"status": "completed", "note": "The reel is back up, so the deal counts as done."}),
    )
    .await);
    assert_eq!(done["deal"]["status"], "completed");
    assert!(done["deal"]["completed_at"].as_str().is_some());
    assert!(done["deal"]["closed_at"].as_str().is_some());
    assert_eq!(done["can_resolve"], false);
    resolve(disputed, json!({"status": "cancelled", "note": "Again."}))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // Reviews open for both sides.
    assert_eq!(
        ok(&app.get_deal(&creator.token, disputed).await)["can_review"],
        true
    );
    for user in [brand.user_id, creator.user_id] {
        assert!(
            app.notification_kinds(user)
                .await
                .contains(&("dispute_resolved_completed".to_owned(), false))
        );
    }
    let brand_mail = app.emails_to(&brand.email).await;
    assert!(
        brand_mail
            .iter()
            .any(|m| m.subject.starts_with("Dispute resolved"))
    );
    let creator_mail = app.emails_to(&creator_email).await;
    assert!(
        creator_mail
            .iter()
            .any(|m| m.subject.starts_with("Dispute resolved") && m.text_body.contains("back up"))
    );

    // Cancelled: the note becomes the cancel reason. No Sparks move either way.
    app.expect_action(
        &second.token,
        accepted,
        "dispute",
        Some(&json!({"reason": "No reply from the brand."})),
    )
    .await;
    let cancelled = ok(&resolve(
        accepted,
        json!({"status": "cancelled", "note": "The brand stopped replying."}),
    )
    .await);
    assert_eq!(cancelled["deal"]["status"], "cancelled");
    assert_eq!(
        cancelled["deal"]["cancel_reason"],
        "The brand stopped replying."
    );
    assert!(cancelled["deal"]["closed_at"].as_str().is_some());
    assert!(
        app.notification_kinds(second.user_id)
            .await
            .contains(&("dispute_resolved_cancelled".to_owned(), false))
    );
    assert_eq!(app.sparks(brand.user_id).await, sparks);
    assert_eq!(
        audit(&app)
            .await
            .into_iter()
            .filter(|(action, _, _)| action == "deal.resolve")
            .map(|(_, actor, target)| (actor, target))
            .collect::<Vec<_>>(),
        [
            (Some(admin.user_id), Some(disputed)),
            (Some(admin.user_id), Some(accepted))
        ]
    );
}

// ---------------------------------------------------------------- lists

#[sqlx::test(migrations = "../../migrations")]
async fn user_list_and_detail(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.brand_with_sparks("noorbrand", 3).await;
    let other = app.signup("other").await;
    let creator = app.onboarded_creator(0).await;
    let deal = app.offer(&brand.token, &creator.username).await;
    report(&app, &creator.token, brand.user_id, Some(deal)).await;
    sqlx::query("UPDATE brand_profiles SET brand_name = 'Noor Threads' WHERE user_id = $1")
        .bind(brand.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    ok(&admin_post(
        &app,
        &admin.token,
        &format!("/api/v1/admin/brands/{}/verify", brand.user_id),
        None,
    )
    .await);
    ok(&suspend(&app, &admin, other.user_id).await);

    let all = ok(&admin_get(&app, &admin.token, "/api/v1/admin/users").await);
    assert_eq!(all["total"], 4);
    let page = |query: &str| {
        let app = &app;
        let token = admin.token.clone();
        let uri = format!("/api/v1/admin/users?{query}");
        async move { ok(&admin_get(app, &token, &uri).await) }
    };
    let found = page("q=noor").await;
    assert_eq!(found["total"], 1);
    let row = &found["items"][0];
    assert_eq!(row["id"], brand.user_id.to_string());
    assert_eq!(row["display"], "Noor Threads");
    assert_eq!(row["email"], brand.email.as_str());
    assert_eq!(row["sparks"], 2);
    assert_eq!(row["verified_brand"], true);
    assert_eq!(row["status"], "active");
    assert!(row["email_verified_at"].as_str().is_some());
    // q matches Instagram usernames too (a leading @ is ignored) and escapes wildcards.
    assert_eq!(page(&format!("q=@{}", creator.username)).await["total"], 1);
    assert_eq!(page("q=%25").await["total"], 0);
    assert_eq!(page("role=creator").await["total"], 1);
    assert_eq!(
        page("role=admin").await["items"][0]["display"],
        admin.email.as_str()
    );
    assert_eq!(
        page("status=suspended").await["items"][0]["id"],
        other.user_id.to_string()
    );
    assert_eq!(page("verified=false").await["total"], 1);
    assert_eq!(page("verified=true").await["total"], 1);
    assert_eq!(
        page("per_page=1&page=2").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    admin_get(&app, &admin.token, "/api/v1/admin/users?role=owner")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    let detail = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/users/{}", brand.user_id),
    )
    .await);
    assert_eq!(detail["user"]["id"], brand.user_id.to_string());
    assert_eq!(detail["brand_profile"]["brand_name"], "Noor Threads");
    assert_eq!(detail["creator_profile"], Value::Null);
    assert_eq!(detail["deal_counts"]["offers"], 1);
    assert_eq!(detail["deal_counts"]["total"], 1);
    assert_eq!(detail["open_reports_against"], 1);
    assert_eq!(
        detail["reports_against"][0]["reporter"]["id"],
        creator.user_id.to_string()
    );
    assert_eq!(detail["reports_by"], json!([]));
    assert_eq!(detail["recent_audit"][0]["action"], "brand.verify");
    assert_eq!(
        detail["recent_audit"][0]["actor"]["id"],
        admin.user_id.to_string()
    );
    let creator_detail = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/users/{}", creator.user_id),
    )
    .await);
    assert_eq!(
        creator_detail["instagram"]["username"],
        creator.username.as_str()
    );
    assert_eq!(creator_detail["creator_profile"]["niche"], "fashion");
    assert_eq!(creator_detail["reports_by"].as_array().unwrap().len(), 1);
    admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/users/{}", Uuid::now_v7()),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = "../../migrations")]
async fn order_and_audit_lists(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let brand = app.verified_brand("buyer").await;
    let (paid, _) = app.start_checkout(&brand.token, "spark_5").await;
    app.mock_complete(paid, "paid", &[]).await;
    let (pending, _) = app.start_checkout(&brand.token, "spark_15").await;

    let orders = ok(&admin_get(&app, &admin.token, "/api/v1/admin/orders").await);
    assert_eq!(orders["total"], 2);
    assert_eq!(orders["items"][0]["id"], pending.to_string());
    let paid_only = ok(&admin_get(&app, &admin.token, "/api/v1/admin/orders?status=paid").await);
    assert_eq!(paid_only["total"], 1);
    let order = &paid_only["items"][0];
    assert_eq!(order["id"], paid.to_string());
    assert_eq!(order["buyer"]["id"], brand.user_id.to_string());
    assert_eq!(order["buyer"]["display"], "Chai Co.");
    assert_eq!(order["product"], "spark_5");
    assert_eq!(order["amount_paisa"], 49_900);
    assert_eq!(order["provider"], "mock");
    assert!(order["provider_txn_id"].as_str().is_some());
    assert!(order["paid_at"].as_str().is_some());
    admin_get(&app, &admin.token, "/api/v1/admin/orders?status=refunded")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");

    ok(&suspend(&app, &admin, brand.user_id).await);
    ok(&unsuspend(&app, &admin, brand.user_id).await);
    let entries = ok(&admin_get(&app, &admin.token, "/api/v1/admin/audit?action=user").await);
    assert_eq!(entries["total"], 2);
    let newest = &entries["items"][0];
    assert_eq!(newest["action"], "user.unsuspend");
    assert_eq!(newest["actor"]["id"], admin.user_id.to_string());
    assert_eq!(newest["target_type"], "user");
    assert_eq!(newest["target_user"]["id"], brand.user_id.to_string());
    assert_eq!(entries["items"][1]["meta"]["reason"], "Bought followers");
    let exact = ok(&admin_get(
        &app,
        &admin.token,
        "/api/v1/admin/audit?action=user.suspend",
    )
    .await);
    assert_eq!(exact["total"], 1);
    let by_actor = ok(&admin_get(
        &app,
        &admin.token,
        &format!("/api/v1/admin/audit?actor={}", admin.user_id),
    )
    .await);
    assert_eq!(by_actor["total"], 2);
    // The CLI entry has no actor.
    let cli = ok(&admin_get(&app, &admin.token, "/api/v1/admin/audit?action=admin").await);
    assert_eq!(cli["items"][0]["action"], "admin.create");
    assert_eq!(cli["items"][0]["actor"], Value::Null);
    for bad in ["action=User", "actor=nope"] {
        admin_get(&app, &admin.token, &format!("/api/v1/admin/audit?{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn stats_add_up(db: PgPool) {
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let verified = app.brand_with_sparks("verified", 4).await;
    let suspended = app.signup("suspended").await;
    let creator = app.onboarded_creator(0).await;
    let second = app.onboarded_creator(1).await;
    ok(&admin_post(
        &app,
        &admin.token,
        &format!("/api/v1/admin/brands/{}/verify", verified.user_id),
        None,
    )
    .await);
    ok(&suspend(&app, &admin, suspended.user_id).await);
    app.offer(&verified.token, &creator.username).await;
    let disputed = app
        .deal_at(
            &verified,
            &second,
            &offer_body(&second.username),
            Stage::Accepted,
        )
        .await;
    app.expect_action(
        &second.token,
        disputed,
        "dispute",
        Some(&json!({"reason": "Unpaid."})),
    )
    .await;
    report(&app, &creator.token, verified.user_id, None).await;
    let (order, _) = app.start_checkout(&verified.token, "spark_5").await;
    app.mock_complete(order, "paid", &[]).await;
    app.start_checkout(&verified.token, "spark_15").await;

    let stats = ok(&admin_get(&app, &admin.token, "/api/v1/admin/stats").await);
    assert_eq!(
        stats["users"],
        json!({
            "total": 5, "creators": 2, "brands": 2, "admins": 1, "active": 4,
            "suspended": 1, "deleted": 0, "new_7d": 5, "new_30d": 5
        })
    );
    assert_eq!(stats["brands"], json!({"verified": 1, "unverified": 1}));
    assert_eq!(stats["deals"]["total"], 2);
    assert_eq!(stats["deals"]["disputed"], 1);
    assert_eq!(stats["deals"]["by_status"]["offered"], 1);
    assert_eq!(stats["deals"]["by_status"]["disputed"], 1);
    assert_eq!(stats["deals"]["by_status"]["completed"], 0);
    assert_eq!(stats["reports"], json!({"open": 1, "total": 1}));
    assert_eq!(
        stats["orders"],
        json!({
            "paid_30d": 1, "pending": 1, "revenue_paisa_30d": 49_900,
            "revenue_paisa_all_time": 49_900
        })
    );
    // 4 granted - 2 offers + 5 bought.
    assert_eq!(stats["sparks_in_circulation"], 7);
    assert!(stats["generated_at"].as_str().is_some());
}

// ---------------------------------------------------------------- create-admin

#[sqlx::test(migrations = "../../migrations")]
async fn resetting_an_admin_signs_them_out_everywhere(db: PgPool) {
    const NEW_PASSWORD: &str = "Biryani-Raita-2027";
    let app = spawn_app(db).await;
    let admin = app.admin().await;
    let second = app
        .signin(&admin.email, PASSWORD)
        .await
        .session_token()
        .unwrap();
    ok(&admin_get(&app, &admin.token, "/api/v1/admin/stats").await);

    // Redis down: nothing changes, and the error says why.
    let dead = SessionStore::new(
        server::state::connect_redis(&SecretString::from(DEAD_REDIS_URL)).unwrap(),
    );
    let error = create_admin_and_revoke(&app.db, &dead, &admin.email, NEW_PASSWORD)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        CreateAdminError::SessionStoreUnavailable(_)
    ));
    assert!(error.to_string().contains("REDIS_URL"));
    ok(&admin_get(&app, &admin.token, "/api/v1/admin/stats").await);
    assert_eq!(
        app.signin(&admin.email, PASSWORD).await.status,
        StatusCode::OK
    );

    let (outcome, revoked) =
        create_admin_and_revoke(&app.db, &app.state.sessions, &admin.email, NEW_PASSWORD)
            .await
            .unwrap();
    assert_eq!(outcome, CreateAdminOutcome::Updated(admin.user_id));
    assert!(revoked >= 2);
    for token in [&admin.token, &second] {
        admin_get(&app, token, "/api/v1/admin/stats")
            .await
            .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    }
    assert_eq!(
        app.signin(&admin.email, NEW_PASSWORD).await.status,
        StatusCode::OK
    );

    // A new admin has nothing to revoke.
    let email = unique_email("fresh-admin");
    let (outcome, revoked) =
        create_admin_and_revoke(&app.db, &app.state.sessions, &email, PASSWORD)
            .await
            .unwrap();
    assert!(matches!(outcome, CreateAdminOutcome::Created(_)));
    assert_eq!(revoked, 0);
}

// ---------------------------------------------------------------- campaigns follow-up

#[sqlx::test(migrations = "../../migrations")]
async fn campaign_bodies_carry_product_details(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let with = |changes: Value| {
        let mut body = campaign_body();
        for (key, value) in changes.as_object().unwrap() {
            body[key] = value.clone();
        }
        body
    };
    // Paid campaigns have none; barter needs it.
    app.post_campaign(&brand.token, &with(json!({"product_details": "A shawl"})))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let res = app
        .post_campaign(
            &brand.token,
            &with(json!({"compensation": "barter", "budget_per_creator_paisa": null})),
        )
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"][0]["field"], "product_details");
    let paid = ok(&admin_get(
        &app,
        &brand.token,
        &format!("/api/v1/campaigns/{}", app.campaign(&brand.token).await),
    )
    .await);
    assert_eq!(paid["product_details"], Value::Null);
    let id = paid["id"].as_str().unwrap();
    // Switching to paid + product needs the product; clearing it needs paid again.
    let patch = |body: Value| {
        let app = &app;
        let token = brand.token.clone();
        let uri = format!("/api/v1/campaigns/{id}");
        async move {
            app.call(
                ApiRequest::new(Method::PATCH, &uri)
                    .cookie(&token)
                    .json(&body),
            )
            .await
        }
    };
    patch(json!({"compensation": "paid_plus_product"}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let both = ok(&patch(
        json!({"compensation": "paid_plus_product", "product_details": "One shawl"}),
    )
    .await);
    assert_eq!(both["product_details"], "One shawl");
    patch(json!({"product_details": null}))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let back = ok(&patch(json!({"compensation": "paid"})).await);
    assert_eq!(back["product_details"], Value::Null);
}

#[sqlx::test(migrations = "../../migrations")]
async fn one_application_for_its_brand_or_applicant(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.campaign_brand("brand", 0).await;
    let campaign = app.campaign(&brand.token).await;
    let creator = app.onboarded_creator(0).await;
    let application = app.application(&creator.token, campaign).await;
    let uri = format!("/api/v1/applications/{application}");

    let owned = ok(&admin_get(&app, &brand.token, &uri).await);
    assert_eq!(owned["id"], application.to_string());
    assert_eq!(owned["creator"]["id"], creator.user_id.to_string());
    assert_eq!(
        owned["allowed_actions"],
        json!(["shortlist", "reject", "offer"])
    );
    let mine = ok(&admin_get(&app, &creator.token, &uri).await);
    assert_eq!(mine["allowed_actions"], json!([]));
    assert_eq!(mine["status"], "pending");

    let stranger_brand = app.signup("stranger").await;
    let stranger = app.onboarded_creator(1).await;
    for token in [&stranger_brand.token, &stranger.token] {
        admin_get(&app, token, &uri)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    admin_get(&app, &brand.token, "/api/v1/applications/not-a-uuid")
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let admin = app.admin().await;
    admin_get(&app, &admin.token, &uri)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "forbidden");
    app.get(&uri)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
}
