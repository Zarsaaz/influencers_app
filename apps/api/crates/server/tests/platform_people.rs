//! The owner console's people and admins (C11): owner-only access, the people list and
//! person page, owner suspensions, badges and deletions, the per-person timeline and
//! its cursor, owner messages (stored, emailed, notified), admin management, the audit
//! trail and rate limits.

mod common;

use std::collections::HashSet;

use axum::http::{Method, StatusCode};
use common::{
    ApiRequest, Creator, PASSWORD, SignedIn, Stage, TestApp, offer_body, spawn_app,
    spawn_owner_app, unique_email,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

#[track_caller]
fn status(res: &common::TestResponse, expected: StatusCode) -> Value {
    assert_eq!(
        res.status,
        expected,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    if res.body.is_empty() {
        Value::Null
    } else {
        res.json()
    }
}

#[track_caller]
fn ok(res: &common::TestResponse) -> Value {
    status(res, StatusCode::OK)
}

fn owner_post(owner: &str, uri: &str, body: &Value) -> ApiRequest {
    ApiRequest::post(uri).owner(owner).json(body)
}

fn owner_delete(owner: &str, uri: &str, body: Option<&Value>) -> ApiRequest {
    let request = ApiRequest::new(Method::DELETE, uri).owner(owner);
    match body {
        Some(body) => request.json(body),
        None => request,
    }
}

fn person_uri(id: Uuid) -> String {
    format!("/api/v1/platform/users/{id}")
}

fn at(value: &Value) -> OffsetDateTime {
    OffsetDateTime::parse(
        value.as_str().expect("a time"),
        &time::format_description::well_known::Rfc3339,
    )
    .expect("RFC 3339")
}

/// `(action, actor_id, target_id, meta)` of audit entries whose action starts with
/// `prefix`, oldest first.
async fn audit(app: &TestApp, prefix: &str) -> Vec<(String, Option<Uuid>, Option<Uuid>, Value)> {
    sqlx::query_as(
        "SELECT action, actor_id, target_id, meta FROM audit_log WHERE starts_with(action, $1) ORDER BY created_at, id",
    )
    .bind(prefix)
    .fetch_all(&app.db)
    .await
    .expect("audit")
}

async fn report(app: &TestApp, token: &str, target: Uuid) {
    let res = app
        .call(
            ApiRequest::post("/api/v1/reports")
                .cookie(token)
                .json(&json!({
                    "target_user_id": target,
                    "reason": "fake_followers",
                    "details": "Most followers look bought."
                })),
        )
        .await;
    status(&res, StatusCode::CREATED);
}

/// A completed deal with reviews both ways (brand gives `stars` to the creator, the
/// creator gives 5), plus two chat messages from the creator.
async fn reviewed_deal(app: &TestApp, brand: &SignedIn, creator: &Creator, stars: i64) -> Uuid {
    let deal = app
        .deal_at(
            brand,
            creator,
            &offer_body(&creator.username),
            Stage::Accepted,
        )
        .await;
    for text in ["Hi! Starting today.", "Draft is ready."] {
        status(
            &app.post_message(&creator.token, deal, text).await,
            StatusCode::CREATED,
        );
    }
    app.expect_action(
        &creator.token,
        deal,
        "submit",
        Some(&json!({"post_url": common::POST_URL})),
    )
    .await;
    app.expect_action(&brand.token, deal, "approve", None).await;
    app.expect_action(&brand.token, deal, "mark-paid", Some(&json!({})))
        .await;
    app.expect_action(&creator.token, deal, "confirm-payment", None)
        .await;
    for (token, rating) in [(&brand.token, stars), (&creator.token, 5)] {
        status(
            &app.review(token, deal, &json!({"rating": rating, "comment": "Fine."}))
                .await,
            StatusCode::CREATED,
        );
    }
    deal
}

// ---------------------------------------------------------------- access

#[sqlx::test(migrations = "../../migrations")]
async fn people_and_admin_routes_are_owner_only(db: PgPool) {
    let app = spawn_owner_app(db.clone()).await;
    let brand = app.signup("only").await;
    let admin = app.admin().await;
    let id = brand.user_id;
    let reads = [
        "/api/v1/platform/people".to_owned(),
        person_uri(id),
        format!("{}/activity", person_uri(id)),
        format!("{}/deals", person_uri(id)),
        format!("{}/messages", person_uri(id)),
        "/api/v1/platform/admins".to_owned(),
    ];
    let writes = [
        format!("{}/suspend", person_uri(id)),
        format!("{}/unsuspend", person_uri(id)),
        format!("/api/v1/platform/brands/{id}/verify"),
        format!("/api/v1/platform/brands/{id}/unverify"),
        format!("{}/messages", person_uri(id)),
        "/api/v1/platform/admins".to_owned(),
        format!("/api/v1/platform/admins/{}/password", admin.user_id),
    ];
    // Anonymous, a brand's session and an admin's session: all 401.
    for token in [None, Some(&brand.token), Some(&admin.token)] {
        let with = |request: ApiRequest| match token {
            Some(token) => request.cookie(token),
            None => request,
        };
        for uri in &reads {
            app.call(with(ApiRequest::get(uri)))
                .await
                .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
        for uri in &writes {
            app.call(with(ApiRequest::post(uri).json(&json!({}))))
                .await
                .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
        for uri in [
            person_uri(id),
            format!("/api/v1/platform/admins/{}", admin.user_id),
        ] {
            app.call(with(ApiRequest::new(Method::DELETE, &uri).json(&json!({}))))
                .await
                .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
        }
    }
    // Owner writes need our Origin like every other write.
    let owner = app.owner().await;
    app.call(
        owner_post(
            &owner,
            &format!("{}/suspend", person_uri(id)),
            &json!({"reason": "Spam"}),
        )
        .origin(None),
    )
    .await
    .assert_problem(StatusCode::FORBIDDEN, "bad_origin");
    assert_eq!(
        app.count("SELECT count(*) FROM users WHERE status = 'suspended'")
            .await,
        0
    );

    // A console without the owner hashes has none of these routes.
    let disabled = spawn_app(db).await;
    for uri in &reads {
        disabled
            .get(uri)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
}

// ---------------------------------------------------------------- list and detail

#[sqlx::test(migrations = "../../migrations")]
async fn the_people_list_filters_and_sorts(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.campaign_brand("listed", 5).await;
    let quiet = app.verified_brand("quiet").await;
    let creator = app.onboarded_creator(0).await;
    let rated_well = app.onboarded_creator(1).await;
    let admin = app.admin().await;
    reviewed_deal(&app, &brand, &creator, 2).await;
    reviewed_deal(&app, &brand, &rated_well, 4).await;
    report(&app, &quiet.token, creator.user_id).await;
    sqlx::query("UPDATE brand_profiles SET verified_at = now() WHERE user_id = $1")
        .bind(quiet.user_id)
        .execute(&app.db)
        .await
        .unwrap();

    let list = |query: &str| {
        let uri = format!("/api/v1/platform/people{query}");
        let owner = owner.clone();
        let app = &app;
        async move { ok(&app.owner_get(&owner, &uri).await) }
    };
    let ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let all = list("").await;
    assert_eq!(all["total"], 4, "{all}");
    assert!(
        !ids(&all).contains(&admin.user_id.to_string()),
        "admins are not people"
    );
    // Newest first.
    assert_eq!(ids(&all)[0], rated_well.user_id.to_string());

    let person = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == creator.user_id.to_string())
        .unwrap();
    assert_eq!(person["role"], "creator");
    assert_eq!(person["username"], creator.username);
    assert_eq!(person["rating"], json!({"average": 2.0, "count": 1}));
    assert_eq!(person["open_reports"], 1);
    assert_eq!(person["reports_total"], 1);
    assert_eq!(person["email_verified"], false);
    assert_eq!(person["verified_brand"], false);
    assert!(person["last_active_at"].is_string());

    // Lowest rating first, unrated last.
    let by_rating = ids(&list("?sort=rating").await);
    assert_eq!(by_rating[0], creator.user_id.to_string());
    assert_eq!(by_rating[1], rated_well.user_id.to_string());
    assert_eq!(by_rating[2], brand.user_id.to_string());
    assert_eq!(by_rating[3], quiet.user_id.to_string());
    assert_eq!(
        ids(&list("?sort=reports").await)[0],
        creator.user_id.to_string()
    );
    let active = list("?sort=active").await;
    assert_eq!(active["total"], 4);

    // Filters.
    assert_eq!(list("?role=brand").await["total"], 2);
    let verified = list("?verified=true").await;
    assert_eq!(ids(&verified), [quiet.user_id.to_string()]);
    assert_eq!(verified["items"][0]["verified_brand"], true);
    assert_eq!(verified["items"][0]["email_verified"], true);
    assert_eq!(list("?verified=false").await["total"], 1);
    let found = list(&format!("?q=@{}", creator.username)).await;
    assert_eq!(ids(&found), [creator.user_id.to_string()]);
    assert_eq!(list("?status=suspended").await["total"], 0);
    assert_eq!(list("?status=deleted").await["total"], 0);
    assert_eq!(
        list("?per_page=1&page=2").await["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Validation.
    let res = app
        .owner_get(
            &owner,
            "/api/v1/platform/people?role=admin&sort=cheap&status=gone&page=0",
        )
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let problem = res.json();
    let fields: Vec<&str> = problem["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["role", "status", "sort", "page"]);
    app.owner_get(&owner, "/api/v1/platform/people?role=creator&verified=true")
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_person_page_shows_everything(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.campaign_brand("page", 5).await;
    let reporter = app.verified_brand("reporter").await;
    let creator = app.onboarded_creator(0).await;
    let admin = app.admin().await;
    let deal = reviewed_deal(&app, &brand, &creator, 3).await;
    app.offer(&brand.token, &creator.username).await;
    report(&app, &reporter.token, creator.user_id).await;
    let (paid, _) = app.start_checkout(&brand.token, "spark_5").await;
    status(
        &app.mock_complete(paid, "paid", &[]).await,
        StatusCode::SEE_OTHER,
    );

    let page = ok(&app.owner_get(&owner, &person_uri(creator.user_id)).await);
    assert_eq!(page["person"]["id"], creator.user_id.to_string());
    assert_eq!(page["instagram"]["username"], creator.username);
    assert_eq!(page["creator_profile"]["niche"], "fashion");
    assert!(page["brand_profile"].is_null());
    assert_eq!(
        page["rating"]["summary"],
        json!({"average": 3.0, "count": 1})
    );
    let review = &page["rating"]["recent"][0];
    assert_eq!(review["rating"], 3);
    assert_eq!(review["deal_id"], deal.to_string());
    assert_eq!(review["reviewer"]["id"], brand.user_id.to_string());
    assert_eq!(page["deals"]["total"], 2);
    assert_eq!(page["deals"]["open"], 1);
    assert_eq!(page["deals"]["by_status"]["completed"], 1);
    assert_eq!(page["deals"]["by_status"]["offered"], 1);
    let completed = page["deals"]["recent"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == deal.to_string())
        .unwrap();
    assert_eq!(completed["side"], "creator");
    assert_eq!(completed["counterpart"]["id"], brand.user_id.to_string());
    assert_eq!(completed["messages"], 2);
    assert_eq!(completed["messages_sent"], 2);
    assert_eq!(page["reports"]["open_against"], 1);
    assert_eq!(
        page["reports"]["against"][0]["reporter"]["id"],
        reporter.user_id.to_string()
    );
    assert_eq!(page["reports"]["by_total"], 0);
    assert_eq!(page["messages"], json!({"total": 0, "recent": []}));
    assert_eq!(
        page["actions"],
        json!({
            "suspend": true, "unsuspend": false, "verify": false, "unverify": false,
            "delete": false, "message": true, "message_by_email": false
        })
    );

    // The brand: orders, wallet, the badge actions.
    let page = ok(&app.owner_get(&owner, &person_uri(brand.user_id)).await);
    assert_eq!(page["orders"]["paid"], 1);
    assert!(page["orders"]["paid_paisa"].as_i64().unwrap() > 0);
    assert_eq!(page["orders"]["recent"][0]["status"], "paid");
    assert!(page["person"]["sparks"].as_i64().is_some());
    assert_eq!(page["actions"]["verify"], true);
    assert_eq!(page["actions"]["message_by_email"], true);
    assert_eq!(page["deals"]["recent"][0]["side"], "brand");

    // The deals list pages.
    let deals = ok(&app
        .owner_get(
            &owner,
            &format!("{}/deals?per_page=1", person_uri(creator.user_id)),
        )
        .await);
    assert_eq!(deals["total"], 2);
    assert_eq!(deals["items"].as_array().unwrap().len(), 1);

    // Admins, unknown ids and junk ids are not people.
    for uri in [
        person_uri(admin.user_id),
        person_uri(Uuid::now_v7()),
        "/api/v1/platform/users/not-a-uuid".to_owned(),
        format!("{}/activity", person_uri(admin.user_id)),
        format!("{}/messages", person_uri(admin.user_id)),
    ] {
        app.owner_get(&owner, &uri)
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
}

// ---------------------------------------------------------------- actions

#[sqlx::test(migrations = "../../migrations")]
async fn the_owner_suspends_unsuspends_and_verifies(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.signup("acted").await;
    let creator = app.onboarded_creator(0).await;
    let admin = app.admin().await;
    let suspend = |id: Uuid, reason: &str| {
        owner_post(
            &owner,
            &format!("{}/suspend", person_uri(id)),
            &json!({"reason": reason}),
        )
    };

    app.call(suspend(creator.user_id, "x"))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let person = ok(&app.call(suspend(creator.user_id, "Bought followers")).await);
    assert_eq!(person["status"], "suspended");
    assert_eq!(person["suspended_reason"], "Bought followers");
    // Their open session gets the notice once.
    app.me(&creator.token)
        .await
        .assert_problem(StatusCode::FORBIDDEN, "account_suspended");
    app.call(suspend(creator.user_id, "Again"))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    // Admins are not people here.
    app.call(suspend(admin.user_id, "Nope"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");

    let unsuspend = format!("{}/unsuspend", person_uri(creator.user_id));
    let person = ok(&app.call(ApiRequest::post(&unsuspend).owner(&owner)).await);
    assert_eq!(person["status"], "active");
    assert!(person["suspended_reason"].is_null());
    app.call(ApiRequest::post(&unsuspend).owner(&owner))
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");

    let verify = format!("/api/v1/platform/brands/{}/verify", brand.user_id);
    let person = ok(&app.call(ApiRequest::post(&verify).owner(&owner)).await);
    assert_eq!(person["verified_brand"], true);
    // Idempotent: no second audit row.
    ok(&app.call(ApiRequest::post(&verify).owner(&owner)).await);
    assert!(
        app.notification_kinds(brand.user_id)
            .await
            .iter()
            .any(|(kind, _)| kind == "brand_verified")
    );
    let unverify = format!("/api/v1/platform/brands/{}/unverify", brand.user_id);
    assert_eq!(
        ok(&app.call(ApiRequest::post(&unverify).owner(&owner)).await)["verified_brand"],
        false
    );
    app.call(
        ApiRequest::post(&format!(
            "/api/v1/platform/brands/{}/verify",
            creator.user_id
        ))
        .owner(&owner),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");

    // Audited with no actor and `by: owner`.
    let rows = audit(&app, "user.").await;
    let actions: Vec<&str> = rows.iter().map(|(a, ..)| a.as_str()).collect();
    assert_eq!(actions, ["user.suspend", "user.unsuspend"]);
    for (_, actor, target, meta) in &rows {
        assert_eq!(*actor, None);
        assert_eq!(*target, Some(creator.user_id));
        assert_eq!(meta["by"], "owner");
    }
    assert_eq!(rows[0].3["reason"], "Bought followers");
    let badges = audit(&app, "brand.").await;
    assert_eq!(badges.len(), 2);
    assert!(
        badges
            .iter()
            .all(|(_, actor, _, meta)| actor.is_none() && meta["by"] == "owner")
    );

    // The admin audit log says the owner did it.
    let log = ok(&app
        .call(ApiRequest::get("/api/v1/admin/audit?action=user").cookie(&admin.token))
        .await);
    let entry = &log["items"][0];
    assert!(entry["actor"].is_null());
    assert_eq!(entry["by_owner"], true);
    let seeded = ok(&app
        .call(ApiRequest::get("/api/v1/admin/audit?action=admin").cookie(&admin.token))
        .await);
    assert_eq!(
        seeded["items"][0]["by_owner"], false,
        "the CLI is not the owner"
    );
    // So does the owner's activity feed.
    let feed = ok(&app
        .owner_get(&owner, "/api/v1/platform/activity?kind=audit")
        .await);
    assert!(
        feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["summary"]
                .as_str()
                .unwrap()
                .starts_with("user.suspend on")
                && item["actor"] == "Owner"),
        "{feed}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn the_owner_deletes_accounts_without_open_deals(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.brand_with_sparks("deleter", 2).await;
    let creator = app.onboarded_creator(0).await;
    let admin = app.admin().await;
    app.verify_email_as(creator.user_id, &unique_email("gone"))
        .await;
    let deal = app.offer(&brand.token, &creator.username).await;
    let delete = |id: Uuid, reason: &str| {
        owner_delete(&owner, &person_uri(id), Some(&json!({"reason": reason})))
    };

    app.call(delete(creator.user_id, ""))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let res = app.call(delete(creator.user_id, "Fake account")).await;
    res.assert_problem(StatusCode::CONFLICT, "active_deals");
    assert_eq!(res.json()["active_deals"], 1);
    assert!(res.json()["detail"].as_str().unwrap().contains("Suspend"));
    // Nothing changed.
    ok(&app.me(&creator.token).await);

    app.expect_action(&brand.token, deal, "withdraw", None)
        .await;
    let page = ok(&app.owner_get(&owner, &person_uri(creator.user_id)).await);
    assert_eq!(page["actions"]["delete"], true);
    status(
        &app.call(delete(creator.user_id, "Fake account")).await,
        StatusCode::NO_CONTENT,
    );
    // Signed out everywhere; Instagram data gone; the record stays for the owner.
    app.me(&creator.token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    assert_eq!(
        app.count("SELECT count(*) FROM instagram_accounts").await,
        0,
        "the creator's Instagram data is deleted"
    );
    let page = ok(&app.owner_get(&owner, &person_uri(creator.user_id)).await);
    assert_eq!(page["person"]["deleted"], true);
    assert_eq!(page["person"]["display"], "Deleted account");
    assert!(page["person"]["email"].is_null());
    assert_eq!(page["actions"]["delete"], false);
    assert_eq!(page["actions"]["message"], false);
    let deleted = ok(&app
        .owner_get(&owner, "/api/v1/platform/people?status=deleted")
        .await);
    assert_eq!(deleted["total"], 1);

    let rows = audit(&app, "user.delete").await;
    assert_eq!(rows.len(), 1);
    let (_, actor, target, meta) = &rows[0];
    assert_eq!(*actor, None);
    assert_eq!(*target, Some(creator.user_id));
    assert_eq!(meta["by"], "owner");
    assert_eq!(meta["reason"], "Fake account");
    assert_eq!(meta["role"], "creator");

    // Gone, an admin, or unknown: 404.
    for id in [creator.user_id, admin.user_id, Uuid::now_v7()] {
        app.call(delete(id, "Again"))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    // A brand without deals.
    let idle = app.verified_brand("idle").await;
    status(
        &app.call(delete(idle.user_id, "Duplicate")).await,
        StatusCode::NO_CONTENT,
    );
    app.signin(&idle.email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
}

// ---------------------------------------------------------------- activity

#[sqlx::test(migrations = "../../migrations")]
async fn the_timeline_is_ordered_and_pages_with_a_cursor(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.campaign_brand("timeline", 5).await;
    let reporter = app.verified_brand("reporter").await;
    let creator = app.onboarded_creator(0).await;
    reviewed_deal(&app, &brand, &creator, 4).await;
    report(&app, &reporter.token, creator.user_id).await;
    ok(&app
        .call(owner_post(
            &owner,
            &format!("{}/suspend", person_uri(creator.user_id)),
            &json!({"reason": "Checking"}),
        ))
        .await);
    status(
        &app.call(owner_post(
            &owner,
            &format!("{}/messages", person_uri(creator.user_id)),
            &json!({"kind": "warning", "subject": "Please check", "body": "Your reviews need work."}),
        ))
        .await,
        StatusCode::CREATED,
    );

    let uri = format!("{}/activity", person_uri(creator.user_id));
    let all = ok(&app.owner_get(&owner, &format!("{uri}?limit=100")).await);
    assert!(all["next_before"].is_null());
    let items = all["items"].as_array().unwrap().clone();
    let kinds: HashSet<&str> = items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    for kind in [
        "account",
        "deal",
        "message",
        "review",
        "report",
        "moderation",
        "owner_message",
    ] {
        assert!(kinds.contains(kind), "missing {kind}: {all}");
    }
    let times: Vec<OffsetDateTime> = items.iter().map(|i| at(&i["at"])).collect();
    assert!(
        times.windows(2).all(|w| w[0] >= w[1]),
        "newest first: {all}"
    );
    assert_eq!(items[0]["kind"], "owner_message", "{all}");
    assert_eq!(items[0]["action"], "warning");
    let summaries: Vec<&str> = items
        .iter()
        .map(|i| i["summary"].as_str().unwrap())
        .collect();
    assert!(
        summaries.contains(&"Suspended by the owner: Checking"),
        "{summaries:?}"
    );
    assert!(
        summaries
            .iter()
            .any(|s| s.starts_with("Sent 2 chat messages in deal")),
        "{summaries:?}"
    );
    assert!(
        summaries.iter().any(|s| s.starts_with("Got 4/5 from")),
        "{summaries:?}"
    );
    assert!(
        summaries.iter().any(|s| s.starts_with("Got an offer from")),
        "{summaries:?}"
    );
    assert!(
        summaries
            .iter()
            .any(|s| s.starts_with("Reported by") && s.contains("fake followers")),
        "{summaries:?}"
    );
    assert!(
        summaries.contains(&"Signed up as a creator"),
        "{summaries:?}"
    );
    // Counterparts link to their own page; the message bodies are never shown.
    let deal_item = items.iter().find(|i| i["kind"] == "deal").unwrap();
    assert_eq!(
        deal_item["link"],
        format!("/owner/people/{}", brand.user_id)
    );
    assert!(!all.to_string().contains("Draft is ready"));

    // Paging three at a time gives the same events in the same order, once each.
    let mut paged = Vec::new();
    let mut before: Option<String> = None;
    for _ in 0..50 {
        let query = before.as_ref().map_or_else(String::new, |b| {
            format!(
                "&before={}",
                url::form_urlencoded::byte_serialize(b.as_bytes()).collect::<String>()
            )
        });
        let page = ok(&app
            .owner_get(&owner, &format!("{uri}?limit=3{query}"))
            .await);
        paged.extend(page["items"].as_array().unwrap().iter().cloned());
        match page["next_before"].as_str() {
            Some(next) => before = Some(next.to_owned()),
            None => break,
        }
    }
    assert_eq!(paged, items);

    for bad in [
        "?limit=0",
        "?limit=101",
        "?before=yesterday",
        "?before=2026-01-01T00:00:00Z",
    ] {
        app.owner_get(&owner, &format!("{uri}{bad}"))
            .await
            .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    }
}

// ---------------------------------------------------------------- messages

#[sqlx::test(migrations = "../../migrations")]
async fn owner_messages_are_stored_emailed_and_notified(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.verified_brand("mailed").await;
    let creator = app.onboarded_creator(0).await;
    let send =
        |id: Uuid, body: &Value| owner_post(&owner, &format!("{}/messages", person_uri(id)), body);
    let message = json!({
        "kind": "final_warning",
        "subject": "About your payments",
        "body": "Hi,\n\nTwo creators say you paid late.\nPlease pay on time. <b>Thanks</b>"
    });

    let sent = status(
        &app.call(send(brand.user_id, &message)).await,
        StatusCode::CREATED,
    );
    assert_eq!(sent["delivered"], true, "{sent}");
    assert!(sent["error"].is_null());
    assert_eq!(sent["sent_to_email"], brand.email);
    assert_eq!(sent["kind"], "final_warning");
    assert_eq!(
        sent["body"],
        "Hi,\n\nTwo creators say you paid late.\nPlease pay on time. <b>Thanks</b>"
    );
    let emails = app.emails_to(&brand.email).await;
    let email = emails.last().expect("emailed");
    assert_eq!(email.subject, "About your payments");
    assert!(email.text_body.contains("Two creators say you paid late."));
    assert!(email.text_body.contains("aakhri warning"));
    let html = email.html_body.as_deref().unwrap();
    assert!(html.contains("&lt;b&gt;Thanks&lt;/b&gt;"));
    assert!(!html.contains("<b>Thanks"));
    let stored: (bool, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT delivered, error, sent_to_email FROM owner_messages WHERE user_id = $1",
    )
    .bind(brand.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(stored, (true, None, Some(brand.email.clone())));

    // In the app too, with the message kind for the web.
    let notes = ok(&app
        .call(ApiRequest::get("/api/v1/notifications").cookie(&brand.token))
        .await);
    let note = notes["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["kind"] == "platform_message")
        .expect("a platform_message notification");
    assert_eq!(note["title"], "About your payments");
    assert_eq!(note["params"]["message_kind"], "final_warning");

    // A creator without an email: stored and notified, not emailed.
    let quiet = status(
        &app.call(send(
            creator.user_id,
            &json!({"kind": "info", "subject": "Welcome", "body": "Glad to have you here."}),
        ))
        .await,
        StatusCode::CREATED,
    );
    assert_eq!(quiet["delivered"], false);
    assert_eq!(quiet["error"], "no verified email");
    assert!(quiet["sent_to_email"].is_null());
    assert!(
        app.notification_kinds(creator.user_id)
            .await
            .iter()
            .any(|(kind, _)| kind == "platform_message")
    );

    // Listed on the person page and the messages list, newest first.
    let list = ok(&app
        .owner_get(&owner, &format!("{}/messages", person_uri(brand.user_id)))
        .await);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["subject"], "About your payments");
    let page = ok(&app.owner_get(&owner, &person_uri(creator.user_id)).await);
    assert_eq!(page["messages"]["total"], 1);
    assert_eq!(page["messages"]["recent"][0]["delivered"], false);

    // Audited (without the text), never as a timeline duplicate.
    let rows = audit(&app, "user.message").await;
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(_, actor, _, meta)| actor.is_none()
        && meta["by"] == "owner"
        && meta.get("body").is_none()));

    // Validation, and nobody to send to.
    let res = app
        .call(send(
            brand.user_id,
            &json!({"kind": "shout", "subject": "a", "body": "short"}),
        ))
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"].as_array().unwrap().len(), 3);
    let admin = app.admin().await;
    app.call(send(admin.user_id, &message))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    sqlx::query("UPDATE users SET deleted_at = now() WHERE id = $1")
        .bind(creator.user_id)
        .execute(&app.db)
        .await
        .unwrap();
    app.call(send(creator.user_id, &message))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(app.count("SELECT count(*) FROM owner_messages").await, 2);
}

// ---------------------------------------------------------------- admins

#[sqlx::test(migrations = "../../migrations")]
async fn the_owner_creates_resets_and_removes_admins(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let brand = app.signup("taken").await;
    let email = unique_email("moderator");
    let create = |email: &str, password: &str| {
        owner_post(
            &owner,
            "/api/v1/platform/admins",
            &json!({"email": email, "password": password}),
        )
    };

    let admin = status(
        &app.call(create(&email, PASSWORD)).await,
        StatusCode::CREATED,
    );
    let id: Uuid = admin["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(admin["email"], email);
    assert_eq!(admin["status"], "active");
    assert!(admin["last_login_at"].is_null());
    let list = ok(&app.owner_get(&owner, "/api/v1/platform/admins").await);
    assert_eq!(list["items"][0]["id"], id.to_string());

    // The new admin signs in (verified email) and moderates.
    let signed_in = app.signin(&email, PASSWORD).await;
    assert_eq!(status(&signed_in, StatusCode::OK)["user"]["role"], "admin");
    let token = signed_in.session_token().unwrap();
    ok(&app
        .call(ApiRequest::get("/api/v1/admin/stats").cookie(&token))
        .await);

    // Duplicates and other people's emails.
    app.call(create(&email.to_uppercase(), PASSWORD))
        .await
        .assert_problem(StatusCode::CONFLICT, "already_admin");
    app.call(create(&brand.email, PASSWORD))
        .await
        .assert_problem(StatusCode::CONFLICT, "email_taken");
    let res = app.call(create("not-an-email", "short")).await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(res.json()["errors"].as_array().unwrap().len(), 2);

    // A password reset ends their sessions.
    let reset = format!("/api/v1/platform/admins/{id}/password");
    app.call(owner_post(&owner, &reset, &json!({"password": "short"})))
        .await
        .assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    status(
        &app.call(owner_post(
            &owner,
            &reset,
            &json!({"password": "Nimco-Mithai-2027"}),
        ))
        .await,
        StatusCode::NO_CONTENT,
    );
    app.me(&token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.signin(&email, PASSWORD)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    let token = app
        .signin(&email, "Nimco-Mithai-2027")
        .await
        .session_token()
        .expect("signs in with the new password");

    // Removing them ends their session and their sign-in; audit rows stay.
    let remove = format!("/api/v1/platform/admins/{id}");
    status(
        &app.call(owner_delete(&owner, &remove, None)).await,
        StatusCode::NO_CONTENT,
    );
    app.me(&token)
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    app.signin(&email, "Nimco-Mithai-2027")
        .await
        .assert_problem(StatusCode::UNAUTHORIZED, "invalid_credentials");
    let list = ok(&app.owner_get(&owner, "/api/v1/platform/admins").await);
    assert!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["id"] != id.to_string())
    );
    let row: (Option<String>, Option<String>, String, bool) = sqlx::query_as(
        "SELECT email::text, password_hash, status, deleted_at IS NOT NULL FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(row, (None, None, "suspended".to_owned(), true));
    for uri in [
        remove.clone(),
        format!("/api/v1/platform/admins/{}", brand.user_id),
    ] {
        app.call(owner_delete(&owner, &uri, None))
            .await
            .assert_problem(StatusCode::NOT_FOUND, "not_found");
    }
    app.call(owner_post(
        &owner,
        &reset,
        &json!({"password": "Nimco-Mithai-2028"}),
    ))
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    // The same email can become an admin again (a fresh account).
    status(
        &app.call(create(&email, PASSWORD)).await,
        StatusCode::CREATED,
    );

    let rows = audit(&app, "admin.").await;
    let actions: Vec<&str> = rows.iter().map(|(a, ..)| a.as_str()).collect();
    assert_eq!(
        actions,
        [
            "admin.create",
            "admin.reset_password",
            "admin.delete",
            "admin.create"
        ]
    );
    assert!(
        rows.iter()
            .all(|(_, actor, _, meta)| actor.is_none() && meta["by"] == "owner")
    );
    assert_eq!(rows[0].2, Some(id));
}

// ---------------------------------------------------------------- rate limits

#[sqlx::test(migrations = "../../migrations")]
async fn owner_writes_are_rate_limited(db: PgPool) {
    let app = spawn_owner_app(db).await;
    let owner = app.owner().await;
    let creator = app.onboarded_creator(0).await;
    let prefix = &app.state.config.console_key_prefix;
    let mut conn = app.state.redis.clone();
    for (policy, used) in [
        (&server::rate_limit::PLATFORM_ADMIN_WRITES, 30),
        (&server::rate_limit::PLATFORM_MESSAGES, 30),
        (&server::rate_limit::PLATFORM_PEOPLE_ACTIONS, 60),
    ] {
        let key = server::rate_limit::key_for(policy, prefix);
        redis::cmd("SET")
            .arg(&key)
            .arg(used)
            .arg("EX")
            .arg(3600)
            .query_async::<()>(&mut conn)
            .await
            .unwrap();
    }
    let res = app
        .call(owner_post(
            &owner,
            "/api/v1/platform/admins",
            &json!({"email": unique_email("limited"), "password": PASSWORD}),
        ))
        .await;
    res.assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(res.header("retry-after").is_some());
    app.call(owner_post(
        &owner,
        &format!("{}/messages", person_uri(creator.user_id)),
        &json!({"kind": "info", "subject": "Hello", "body": "Just saying hello."}),
    ))
    .await
    .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    app.call(owner_post(
        &owner,
        &format!("{}/suspend", person_uri(creator.user_id)),
        &json!({"reason": "Spam"}),
    ))
    .await
    .assert_problem(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert_eq!(
        app.count("SELECT count(*) FROM users WHERE role = 'admin'")
            .await,
        0
    );
    assert_eq!(app.count("SELECT count(*) FROM owner_messages").await, 0);
    // Reads are not limited.
    ok(&app.owner_get(&owner, "/api/v1/platform/people").await);
}
