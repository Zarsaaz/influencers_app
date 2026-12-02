//! Background jobs: the advisory-lock guard, `instagram_sync`, `pass_reminders`,
//! `payment_reminders` and the dev triggers (SPEC §10).

mod common;

use axum::http::StatusCode;
use common::{ApiRequest, Stage, deployed_config, offer_body, spawn_app, spawn_app_with_config};
use server::jobs::{self, Job};
use sqlx::PgPool;
use time::OffsetDateTime;

#[sqlx::test(migrations = "../../migrations")]
async fn a_held_lock_skips_the_run(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    sqlx::query("UPDATE instagram_accounts SET last_synced_at = now() - interval '2 days' WHERE user_id = $1")
        .bind(creator.user_id)
        .execute(&app.db)
        .await
        .unwrap();

    // Another instance holds the lock.
    let mut other = app.db.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(Job::InstagramSync.lock_key())
        .execute(&mut *other)
        .await
        .unwrap();
    let report = jobs::run(&app.state, Job::InstagramSync).await.unwrap();
    assert!(!report.ran);
    assert_eq!(report.processed, 0);
    assert!(report.note.unwrap().contains("another instance"));

    // Once released, the job runs and releases the lock again itself.
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(Job::InstagramSync.lock_key())
        .execute(&mut *other)
        .await
        .unwrap();
    let report = jobs::run(&app.state, Job::InstagramSync).await.unwrap();
    assert!(report.ran);
    assert_eq!(report.processed, 1);
    let free: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(Job::InstagramSync.lock_key())
        .fetch_one(&mut *other)
        .await
        .unwrap();
    assert!(free, "the job released its lock");
}

#[sqlx::test(migrations = "../../migrations")]
async fn instagram_sync_refreshes_stale_accounts(db: PgPool) {
    let app = spawn_app(db).await;
    let stale = app.creator(0).await;
    let fresh = app.creator(1).await;
    let today = domain::calendar::karachi_date(OffsetDateTime::now_utc());
    // Stale: synced 2 days ago, token expiring tomorrow, no snapshot for today yet,
    // yesterday's snapshot present.
    sqlx::query(
        "UPDATE instagram_accounts SET last_synced_at = now() - interval '2 days', token_expires_at = now() + interval '1 day', followers_count = 5, sync_error = 'old' WHERE user_id = $1",
    )
    .bind(stale.user_id)
    .execute(&app.db)
    .await
    .unwrap();
    sqlx::query("UPDATE ig_snapshots SET taken_on = $2 WHERE user_id = $1")
        .bind(stale.user_id)
        .bind(today - time::Duration::days(1))
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE creator_profiles SET realness = NULL, realness_breakdown = NULL WHERE user_id = $1",
    )
    .bind(stale.user_id)
    .execute(&app.db)
    .await
    .unwrap();

    let report = jobs::run(&app.state, Job::InstagramSync).await.unwrap();
    assert!(report.ran);
    assert_eq!(
        (report.processed, report.succeeded, report.failed),
        (1, 1, 0)
    );

    let (followers, synced, expires, error): (i32, OffsetDateTime, OffsetDateTime, Option<String>) =
        sqlx::query_as(
            "SELECT followers_count, last_synced_at, token_expires_at, sync_error FROM instagram_accounts WHERE user_id = $1",
        )
        .bind(stale.user_id)
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(followers, 12_400);
    assert!(OffsetDateTime::now_utc() - synced < time::Duration::minutes(1));
    assert!(
        (expires - OffsetDateTime::now_utc()).whole_days() >= 59,
        "token refreshed"
    );
    assert_eq!(error, None);
    let snapshots: Vec<(time::Date, i16)> = sqlx::query_as(
        "SELECT taken_on, realness FROM ig_snapshots WHERE user_id = $1 ORDER BY taken_on",
    )
    .bind(stale.user_id)
    .fetch_all(&app.db)
    .await
    .unwrap();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(snapshots[1].0, today);
    let realness: Option<i16> =
        sqlx::query_scalar("SELECT realness FROM creator_profiles WHERE user_id = $1")
            .bind(stale.user_id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(realness, Some(snapshots[1].1));

    // The fresh account was left alone; running again finds nothing to do.
    let _ = fresh;
    let report = jobs::run(&app.state, Job::InstagramSync).await.unwrap();
    assert_eq!(report.processed, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn sync_failures_are_recorded(db: PgPool) {
    let app = spawn_app(db).await;
    let creator = app.creator(0).await;
    // A token that no longer decrypts (e.g. the key changed).
    sqlx::query(
        "UPDATE instagram_accounts SET last_synced_at = NULL, access_token_enc = '\\x00112233445566778899aabbccddeeff00112233445566778899' WHERE user_id = $1",
    )
    .bind(creator.user_id)
    .execute(&app.db)
    .await
    .unwrap();
    let report = jobs::run(&app.state, Job::InstagramSync).await.unwrap();
    assert_eq!((report.processed, report.failed), (1, 1));
    let me = app.me(&creator.token).await.json();
    assert!(
        me["instagram"]["sync_error"]
            .as_str()
            .unwrap()
            .contains("Sign in with Instagram again")
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn dev_endpoint_runs_jobs(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .call(ApiRequest::post("/api/v1/dev/jobs/instagram_sync/run").origin(None))
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&res.body)
    );
    let report = res.json();
    assert_eq!(report["job"], "instagram_sync");
    assert_eq!(report["ran"], true);
    assert_eq!(report["processed"], 0);
    assert!(report["started_at"].as_str().unwrap().ends_with('Z'));

    app.call(ApiRequest::post("/api/v1/dev/jobs/nope/run"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = "../../migrations")]
async fn dev_job_endpoint_is_404_when_deployed(db: PgPool) {
    let config = deployed_config("production", &[("ALLOW_MOCK_PROVIDERS", "true")]);
    let app = spawn_app_with_config(db, config).await;
    app.call(ApiRequest::post("/api/v1/dev/jobs/instagram_sync/run"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}

// ---------------------------------------------------------------- pass_reminders

async fn add_pass(app: &common::TestApp, user_id: uuid::Uuid, kind: &str, ends_in_hours: i32) {
    sqlx::query(
        "INSERT INTO passes (id, user_id, kind, starts_at, ends_at) VALUES ($1, $2, $3, now() - interval '20 days', now() + make_interval(hours => $4))",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(user_id)
    .bind(kind)
    .bind(ends_in_hours)
    .execute(&app.db)
    .await
    .expect("insert pass");
}

/// Pass reminder emails to `address` (signup also sent a verification email).
async fn reminder_emails(app: &common::TestApp, address: &str) -> Vec<integrations::OutgoingEmail> {
    app.emails_to(address)
        .await
        .into_iter()
        .filter(|e| e.subject.contains(" Pass "))
        .collect()
}

async fn notifications(
    app: &common::TestApp,
    user_id: uuid::Uuid,
) -> Vec<(String, String, Option<String>)> {
    sqlx::query_as("SELECT kind, title, link FROM notifications WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(&app.db)
        .await
        .expect("notifications")
}

#[sqlx::test(migrations = "../../migrations")]
async fn pass_reminders_go_out_once(db: PgPool) {
    let app = spawn_app(db).await;
    let soon = app.verified_brand("soon").await;
    add_pass(&app, soon.user_id, "brand_pass", 48).await;
    let later = app.verified_brand("later").await;
    add_pass(&app, later.user_id, "brand_pass", 24 * 10).await;
    let unverified = app.signup("unverified").await;
    add_pass(&app, unverified.user_id, "brand_pass", 70).await;
    let creator = app.creator(0).await;
    add_pass(&app, creator.user_id, "creator_pass", 12).await;

    let report = jobs::run(&app.state, Job::PassReminders).await.unwrap();
    assert!(report.ran);
    assert_eq!(
        (report.processed, report.succeeded, report.failed),
        (3, 3, 0)
    );

    // Email only to a verified address; a notification for everyone reminded.
    let emails = reminder_emails(&app, &soon.email).await;
    assert_eq!(emails.len(), 1);
    assert!(
        emails[0].subject.starts_with("Your Brand Pass ends on "),
        "{}",
        emails[0].subject
    );
    assert!(
        emails[0]
            .text_body
            .contains("http://localhost:3000/brand/billing")
    );
    assert!(emails[0].text_body.contains("Assalam-o-Alaikum Chai Co.!"));
    assert!(reminder_emails(&app, &unverified.email).await.is_empty());
    assert_eq!(
        notifications(&app, soon.user_id).await,
        [(
            "pass_expiring".to_owned(),
            "Your Brand Pass ends soon".to_owned(),
            Some("/brand/billing".to_owned())
        )]
    );
    assert_eq!(notifications(&app, unverified.user_id).await.len(), 1);
    assert_eq!(
        notifications(&app, creator.user_id).await[0].2.as_deref(),
        Some("/creator/billing")
    );
    assert!(notifications(&app, later.user_id).await.is_empty());

    // Running again (or via the dev endpoint) sends nothing new.
    let report = jobs::run(&app.state, Job::PassReminders).await.unwrap();
    assert_eq!(report.processed, 0);
    let res = app
        .call(ApiRequest::post("/api/v1/dev/jobs/pass_reminders/run"))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json()["processed"], 0);
    assert_eq!(reminder_emails(&app, &soon.email).await.len(), 1);
    assert_eq!(notifications(&app, soon.user_id).await.len(), 1);
}

// ---------------------------------------------------------------- payment_reminders

/// Late-payment emails to `address`.
async fn late_emails(app: &common::TestApp, address: &str) -> Vec<integrations::OutgoingEmail> {
    app.emails_to(address)
        .await
        .into_iter()
        .filter(|e| e.subject.starts_with("Payment overdue"))
        .collect()
}

async fn backdate(app: &common::TestApp, token: &str, id: uuid::Uuid) -> common::TestResponse {
    app.call(
        ApiRequest::post(&format!("/api/v1/dev/deals/{id}/backdate-payment-due")).cookie(token),
    )
    .await
}

#[sqlx::test(migrations = "../../migrations")]
async fn payment_reminders_go_out_once_a_day(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 5).await;
    let creator = app.onboarded_creator(0).await;
    let body = offer_body(&creator.username);
    // Overdue and approved: reminded.
    let overdue = app.deal_at(&brand, &creator, &body, Stage::Approved).await;
    assert_eq!(
        backdate(&app, &brand.token, overdue).await.status,
        StatusCode::NO_CONTENT
    );
    // Approved but not due yet: skipped.
    app.deal_at(&brand, &creator, &body, Stage::Approved).await;
    // Overdue but already paid: skipped.
    let paid = app.deal_at(&brand, &creator, &body, Stage::Approved).await;
    assert_eq!(
        backdate(&app, &creator.token, paid).await.status,
        StatusCode::NO_CONTENT
    );
    app.expect_action(
        &brand.token,
        paid,
        "mark-paid",
        Some(&serde_json::json!({})),
    )
    .await;

    let report = jobs::run(&app.state, Job::PaymentReminders).await.unwrap();
    assert!(report.ran);
    assert_eq!(
        (report.processed, report.succeeded, report.failed),
        (1, 1, 0)
    );
    let emails = late_emails(&app, &brand.email).await;
    assert_eq!(emails.len(), 1);
    assert!(emails[0].subject.ends_with("Winter lawn launch"));
    assert!(emails[0].text_body.contains("Payment of Rs 25,000 "));
    assert!(emails[0].text_body.contains("(1 day ago)"));
    assert!(
        emails[0]
            .text_body
            .contains(&format!("http://localhost:3000/brand/deals/{overdue}"))
    );
    let brand_kinds = app.notification_kinds(brand.user_id).await;
    assert_eq!(brand_kinds[0], ("payment_late".to_owned(), false));
    let creator_kinds = app.notification_kinds(creator.user_id).await;
    assert_eq!(
        creator_kinds[0],
        ("payment_reminder_sent".to_owned(), false)
    );
    let params: serde_json::Value = sqlx::query_scalar(
        "SELECT params FROM notifications WHERE user_id = $1 AND kind = 'payment_late'",
    )
    .bind(brand.user_id)
    .fetch_one(&app.db)
    .await
    .unwrap();
    assert_eq!(params["days_late"], 1);
    assert_eq!(params["amount_paisa"], 2_500_000);
    let reminded_on: Option<time::Date> =
        sqlx::query_scalar("SELECT last_late_reminder_on FROM deals WHERE id = $1")
            .bind(overdue)
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(reminded_on, Some(server::deals::karachi_today()));

    // The same day again (job or dev endpoint): nothing new.
    let report = jobs::run(&app.state, Job::PaymentReminders).await.unwrap();
    assert_eq!(report.processed, 0);
    let res = app
        .call(ApiRequest::post("/api/v1/dev/jobs/payment_reminders/run"))
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json()["processed"], 0);
    assert_eq!(late_emails(&app, &brand.email).await.len(), 1);

    // The next day it is reminded again.
    sqlx::query("UPDATE deals SET last_late_reminder_on = last_late_reminder_on - 1 WHERE id = $1")
        .bind(overdue)
        .execute(&app.db)
        .await
        .unwrap();
    let report = jobs::run(&app.state, Job::PaymentReminders).await.unwrap();
    assert_eq!(report.succeeded, 1);
    assert_eq!(late_emails(&app, &brand.email).await.len(), 2);

    // Once paid, reminders stop.
    app.expect_action(
        &brand.token,
        overdue,
        "mark-paid",
        Some(&serde_json::json!({})),
    )
    .await;
    sqlx::query("UPDATE deals SET last_late_reminder_on = NULL WHERE id = $1")
        .bind(overdue)
        .execute(&app.db)
        .await
        .unwrap();
    let report = jobs::run(&app.state, Job::PaymentReminders).await.unwrap();
    assert_eq!(report.processed, 0);
    assert_eq!(late_emails(&app, &brand.email).await.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn backdating_payment_due_is_a_dev_tool_for_participants(db: PgPool) {
    let app = spawn_app(db).await;
    let brand = app.brand_with_sparks("brand", 3).await;
    let creator = app.onboarded_creator(0).await;
    let stranger = app.verified_brand("stranger").await;
    let offered = app.offer(&brand.token, &creator.username).await;
    // Only deals not paid yet (and past the offer stage).
    backdate(&app, &brand.token, offered)
        .await
        .assert_problem(StatusCode::CONFLICT, "invalid_state");
    app.expect_action(&creator.token, offered, "accept", None)
        .await;
    let id = offered;
    backdate(&app, &stranger.token, id)
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    app.call(
        ApiRequest::post("/api/v1/dev/deals/not-a-uuid/backdate-payment-due").cookie(&brand.token),
    )
    .await
    .assert_problem(StatusCode::NOT_FOUND, "not_found");
    let admin = app.admin().await;
    assert_eq!(
        backdate(&app, &admin.token, id).await.status,
        StatusCode::NO_CONTENT
    );
    let (deadline, due): (time::Date, time::Date) =
        sqlx::query_as("SELECT deadline, payment_due FROM deals WHERE id = $1")
            .bind(id)
            .fetch_one(&app.db)
            .await
            .unwrap();
    let yesterday = server::deals::karachi_today() - time::Duration::days(1);
    assert_eq!(due, yesterday);
    assert!(deadline <= due);
    // Not in deployed environments.
    let deployed = spawn_app_with_config(
        app.db.clone(),
        deployed_config("production", &[("ALLOW_MOCK_PROVIDERS", "true")]),
    )
    .await;
    let token = deployed
        .signin(&brand.email, &brand.password)
        .await
        .session_token()
        .unwrap();
    deployed
        .call(
            ApiRequest::post(&format!("/api/v1/dev/deals/{id}/backdate-payment-due"))
                .cookie(&token),
        )
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
    deployed
        .call(ApiRequest::post("/api/v1/dev/jobs/payment_reminders/run"))
        .await
        .assert_problem(StatusCode::NOT_FOUND, "not_found");
}
