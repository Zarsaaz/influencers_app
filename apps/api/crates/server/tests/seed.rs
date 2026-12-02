//! `seed-demo` (SPEC §13): idempotent demo data, the Sparks ledger invariant, and
//! that the seeded data works end to end (discovery, mock sign-in).

mod common;

use axum::http::StatusCode;
use common::{
    ApiRequest, TestApp, deployed_config, redis_url, spawn_app, test_config, test_config_with,
};
use domain::Role;
use server::seed::{self, AdminStatus, DEMO_BRAND_PASSWORD, DEMO_CREATORS, SeedError, SeedOptions};
use sqlx::PgPool;
use uuid::Uuid;

async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(db)
        .await
        .expect("count query")
}

/// Users whose cached balance differs from their ledger sum.
async fn ledger_mismatches(db: &PgPool) -> i64 {
    count(
        db,
        r"
        SELECT count(*) FROM users u
        LEFT JOIN wallets w ON w.user_id = u.id
        WHERE COALESCE(w.sparks, 0)
              <> COALESCE((SELECT sum(delta) FROM spark_ledger l WHERE l.user_id = u.id), 0)
        ",
    )
    .await
}

#[derive(Debug, PartialEq, Eq)]
struct Counts {
    users: i64,
    onboarded_creators: i64,
    brands: i64,
    admins: i64,
    snapshots: i64,
    media: i64,
    ledger: i64,
    passes: i64,
    audit: i64,
    deals: i64,
    messages: i64,
    notifications: i64,
    reviews: i64,
}

async fn counts(db: &PgPool) -> Counts {
    Counts {
        users: count(db, "SELECT count(*) FROM users").await,
        onboarded_creators: count(
            db,
            "SELECT count(*) FROM creator_profiles WHERE onboarded_at IS NOT NULL",
        )
        .await,
        brands: count(db, "SELECT count(*) FROM users WHERE role = 'brand'").await,
        admins: count(db, "SELECT count(*) FROM users WHERE role = 'admin'").await,
        snapshots: count(db, "SELECT count(*) FROM ig_snapshots").await,
        media: count(db, "SELECT count(*) FROM ig_media").await,
        ledger: count(db, "SELECT count(*) FROM spark_ledger").await,
        passes: count(db, "SELECT count(*) FROM passes").await,
        audit: count(db, "SELECT count(*) FROM audit_log").await,
        deals: count(db, "SELECT count(*) FROM deals").await,
        messages: count(db, "SELECT count(*) FROM messages").await,
        notifications: count(db, "SELECT count(*) FROM notifications").await,
        reviews: count(db, "SELECT count(*) FROM reviews").await,
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn seeding_twice_creates_the_demo_data_once(db: PgPool) {
    let app = spawn_app(db.clone()).await;
    let options = SeedOptions::default();

    let first = seed::run(&db, &app.state.token_cipher, &options)
        .await
        .expect("first seed");
    assert!(first.changed_anything());
    assert_eq!(first.creators.len(), 12);
    assert!(first.creators.iter().all(|c| c.created));
    assert!(first.brands.iter().all(|b| b.created));
    assert_eq!(first.admin.status, AdminStatus::Created);
    let after_first = counts(&db).await;
    assert_eq!(
        after_first,
        Counts {
            users: 16,
            onboarded_creators: 12,
            brands: 3,
            admins: 1,
            // 30 days of history + today, per creator.
            snapshots: 12 * 31,
            media: 12 * 25,
            // brand1: admin_adjust + pass_grant; brand2: admin_adjust; then one
            // offer_hold per demo deal (13), a refund for the declined, withdrawn and
            // expired ones (3), and a demo-seed Spark for brand3's first offer (1).
            ledger: 3 + 13 + 3 + 1,
            // brand1's Brand Pass + two Creator Passes.
            passes: 3,
            // seed.demo + admin.create.
            audit: 2,
            deals: 13,
            // C5: the accepted deal (4) and the cancelled one (2). C6: submitted 3,
            // approved 3, paid 3, completed 2, disputed 3, barter 1.
            messages: 6 + 15,
            // C5: offer_received x7, accepted: offer_accepted + new_message, declined:
            // 1, withdrawn: 1, expired: 2, cancelled: offer_accepted + deal_cancelled.
            // C6 (offer_received + offer_accepted each, then their steps): submitted
            // 3, approved 4, paid 5, completed 9 (incl. 2 reviews), disputed 4,
            // barter 8 (1 review).
            notifications: 7 + 2 + 1 + 1 + 2 + 2 + 3 + 4 + 5 + 9 + 4 + 8,
            // Completed: both sides; barter: the brand only.
            reviews: 3,
        }
    );
    assert_eq!(ledger_mismatches(&db).await, 0);

    // Sparks: 20 / 5 / 0 seeded, minus the offers that stayed spent (brand1: two open
    // offers + the accepted deal; brand2: the cancelled deal), with brand1's Brand Pass
    // active.
    let sparks: Vec<(String, i32, bool)> = sqlx::query_as(
        r"
        SELECT u.email::text, w.sparks,
               EXISTS (SELECT 1 FROM passes p WHERE p.user_id = u.id AND p.kind = 'brand_pass'
                       AND p.starts_at <= now() AND p.ends_at > now())
        FROM users u JOIN wallets w ON w.user_id = u.id
        WHERE u.role = 'brand' ORDER BY u.email
        ",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(
        sparks,
        [
            ("brand1@demo.pk".to_owned(), 14, true),
            ("brand2@demo.pk".to_owned(), 2, false),
            ("brand3@demo.pk".to_owned(), 0, false),
        ]
    );
    assert_eq!(
        first.brands.iter().map(|b| b.sparks).collect::<Vec<_>>(),
        [14, 2, 0]
    );
    // Deals in every status; the wallet matches the ledger for everyone.
    assert_eq!(first.deals.len(), 13);
    assert!(first.deals.iter().all(|d| d.created && !d.skipped));
    let statuses: Vec<(String, i64)> =
        sqlx::query_as("SELECT status, count(*) FROM deals GROUP BY status ORDER BY status")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        statuses,
        [
            ("accepted".to_owned(), 1),
            ("approved".to_owned(), 1),
            ("cancelled".to_owned(), 1),
            ("completed".to_owned(), 2),
            ("declined".to_owned(), 1),
            ("disputed".to_owned(), 1),
            ("expired".to_owned(), 1),
            ("offered".to_owned(), 2),
            ("paid".to_owned(), 1),
            ("submitted".to_owned(), 1),
            ("withdrawn".to_owned(), 1),
        ]
    );
    // Delivered deals carry a verified post with metrics; one approved deal is overdue.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM deals WHERE submitted_at IS NOT NULL AND post_verified AND post_url LIKE 'https://www.instagram.com/%' AND post_metrics ? 'likes'"
        )
        .await,
        6
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM deals WHERE status = 'approved' AND payment_due < (now() AT TIME ZONE 'Asia/Karachi')::date"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM deals WHERE status = 'disputed' AND disputed_at IS NOT NULL AND dispute_reason IS NOT NULL"
        )
        .await,
        1
    );
    // One open offer expires within hours (and is not due yet).
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM deals WHERE status = 'offered' AND expires_at BETWEEN now() AND now() + interval '6 hours'"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM spark_ledger WHERE note = 'demo seed' AND reason IN ('admin_adjust', 'pass_grant')"
        )
        .await,
        4
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM users WHERE role IN ('brand', 'admin') AND email_verified_at IS NULL"
        )
        .await,
        0
    );
    // Two weak Real-ness scores, two active Creator Passes.
    let weak = first
        .creators
        .iter()
        .filter(|c| c.realness.is_some_and(|score| score < 50))
        .count();
    assert_eq!(weak, 2, "{:?}", first.creators);
    let distinct: std::collections::HashSet<_> =
        first.creators.iter().map(|c| c.realness).collect();
    assert!(distinct.len() >= 6, "{:?}", first.creators);
    assert_eq!(first.creators.iter().filter(|c| c.creator_pass).count(), 2);

    // The second run is a no-op that still reports everything.
    let second = seed::run(&db, &app.state.token_cipher, &options)
        .await
        .expect("second seed");
    assert!(!second.changed_anything());
    assert!(second.creators.iter().all(|c| !c.created));
    assert!(second.brands.iter().all(|b| !b.created));
    assert_eq!(second.admin.status, AdminStatus::Unchanged);
    assert_eq!(counts(&db).await, after_first);
    assert_eq!(ledger_mismatches(&db).await, 0);
    let ids = |report: &seed::SeedReport| -> Vec<_> {
        report
            .creators
            .iter()
            .map(|c| c.user_id)
            .chain(report.brands.iter().map(|b| b.user_id))
            .collect()
    };
    assert_eq!(ids(&first), ids(&second));

    let mut table = Vec::new();
    second
        .write_table(&mut table, "http://localhost:3002/signin")
        .unwrap();
    let table = String::from_utf8(table).unwrap();
    for needle in [
        "brand1@demo.pk",
        DEMO_BRAND_PASSWORD,
        "admin@demo.pk / DealPakki-admin-1",
        "ayesha.threads",
        "parhai.with.fatima",
        "bought_followers",
        "Winter shawl collection reel",
        "Nothing to do",
    ] {
        assert!(table.contains(needle), "{needle} missing from:\n{table}");
    }

    // A changed ADMIN_PASSWORD resets the admin (and only that).
    let changed = SeedOptions {
        admin_password: "Another-admin-pass-2".to_owned(),
        ..SeedOptions::default()
    };
    let third = seed::run(&db, &app.state.token_cipher, &changed)
        .await
        .unwrap();
    assert_eq!(third.admin.status, AdminStatus::Reset);
    assert!(third.creators.iter().all(|c| !c.created));
}

/// A session for a seeded account after checking its printed password. (Not through
/// `POST /auth/signin`: its per-email limit lives in Redis across runs, and these
/// emails are fixed.)
async fn session_for(app: &TestApp, email: &str, password: &str) -> String {
    let (id, role, hash): (Uuid, String, Option<String>) =
        sqlx::query_as("SELECT id, role, password_hash FROM users WHERE email = $1::text::citext")
            .bind(email)
            .fetch_one(&app.db)
            .await
            .expect("seeded account");
    assert!(
        server::auth::password::verify(password.to_owned(), hash)
            .await
            .expect("verify"),
        "wrong password for {email}"
    );
    app.state
        .sessions
        .create(id, role.parse::<Role>().expect("role"))
        .await
        .expect("session")
}

#[sqlx::test(migrations = "../../migrations")]
async fn seeded_data_works_end_to_end(db: PgPool) {
    let app = spawn_app(db.clone()).await;
    seed::run(&db, &app.state.token_cipher, &SeedOptions::default())
        .await
        .expect("seed");

    // brand1 (Brand Pass) discovers every demo creator, best first.
    let token = session_for(&app, "brand1@demo.pk", DEMO_BRAND_PASSWORD).await;
    let me = app.me(&token).await.json();
    assert_eq!(me["brand_profile"]["brand_name"], "Noor Threads");
    assert_eq!(me["brand_profile"]["industry"], "fashion");
    assert!(me["brand_profile"]["verified_at"].is_string());
    assert_eq!(me["wallet"]["sparks"], 14);
    assert_eq!(me["passes"][0]["kind"], "brand_pass");

    // brand1's seeded deals: two open offers, newest activity first.
    let deals = app
        .call(ApiRequest::get("/api/v1/deals?per_page=50").cookie(&token))
        .await
        .json();
    assert_eq!(deals["total"], 8);
    // Two deals marked paid on time give brand1 a pays-on-time score.
    assert_eq!(
        deals["items"][0]["brand"]["pays_on_time"],
        serde_json::json!({"score": 100, "paid_count": 2, "label": "score"})
    );
    let counts = app
        .call(ApiRequest::get("/api/v1/deals/counts").cookie(&token))
        .await
        .json();
    assert_eq!(
        counts,
        serde_json::json!({"offers": 2, "active": 3, "closed": 3})
    );
    let brand1_id = me["user"]["id"].as_str().unwrap().to_owned();
    let profile = app
        .call(ApiRequest::get(&format!("/api/v1/brands/{brand1_id}")).cookie(&token))
        .await
        .json();
    assert_eq!(profile["completed_deals"], 1);
    assert_eq!(
        profile["rating"],
        serde_json::json!({"average": 5.0, "count": 1})
    );
    assert_eq!(profile["recent_reviews"].as_array().unwrap().len(), 1);
    assert_eq!(profile["pays_on_time"]["score"], 100);
    let offers = app
        .call(ApiRequest::get("/api/v1/deals?status=offered").cookie(&token))
        .await
        .json();
    assert_eq!(offers["total"], 2);
    assert!(
        offers["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["allowed_actions"] == serde_json::json!(["withdraw"]))
    );

    let body = app
        .call(ApiRequest::get("/api/v1/creators?per_page=50").cookie(&token))
        .await
        .json();
    assert_eq!(body["total"], 12);
    let items = body["items"].as_array().unwrap();
    let key = |item: &serde_json::Value| {
        item["realness"].as_i64().unwrap() + if item["boosted"] == true { 10 } else { 0 }
    };
    assert!(
        items.windows(2).all(|w| key(&w[0]) >= key(&w[1])),
        "{items:?}"
    );
    assert_eq!(items.iter().filter(|i| i["boosted"] == true).count(), 2);
    // ayesha.threads: 92 + the Creator Pass boost ranks above the 100s.
    assert_eq!(items[0]["username"], "ayesha.threads");
    assert_eq!(items[0]["boosted"], true);
    assert!(items[0]["realness"].as_i64().unwrap() < 100);
    assert!(
        items
            .iter()
            .all(|i| i["recent_thumbnails"].as_array().unwrap().len() == 3)
    );

    let strong = app
        .call(ApiRequest::get("/api/v1/creators?min_realness=60&per_page=50").cookie(&token))
        .await
        .json();
    assert_eq!(strong["total"], 10);
    let food = app
        .call(ApiRequest::get("/api/v1/creators?niche=food").cookie(&token))
        .await
        .json();
    assert_eq!(food["items"][0]["username"], "karachi.chatkhara");

    // brand2 has no Brand Pass.
    let brand2 = session_for(&app, "brand2@demo.pk", DEMO_BRAND_PASSWORD).await;
    app.call(ApiRequest::get("/api/v1/creators?min_realness=60").cookie(&brand2))
        .await
        .assert_problem(StatusCode::FORBIDDEN, "pass_required");

    // The admin's printed password works.
    let admin = session_for(&app, "admin@demo.pk", "DealPakki-admin-1").await;
    assert_eq!(app.me(&admin).await.json()["user"]["role"], "admin");

    // Signing in on the mock page as a demo creator continues the seeded account.
    let demo = &DEMO_CREATORS[0];
    let res = app.ig_login(&demo.login().unwrap(), None).await;
    assert_eq!(
        res.header("location"),
        Some("http://localhost:3000/creator")
    );
    let creator = res.session_token().unwrap();
    let me = app.me(&creator).await.json();
    assert_eq!(me["creator_profile"]["display_name"], demo.display_name);
    assert_eq!(me["onboarding_complete"], true);
    assert_eq!(me["passes"][0]["kind"], "creator_pass");
    // Her accepted deal has a chat and an open deal room.
    let deals = app
        .call(ApiRequest::get("/api/v1/deals?status=accepted").cookie(&creator))
        .await
        .json();
    assert_eq!(deals["total"], 1);
    let deal_id = deals["items"][0]["id"].as_str().unwrap().to_owned();
    let messages = app
        .call(ApiRequest::get(&format!("/api/v1/deals/{deal_id}/messages")).cookie(&creator))
        .await
        .json();
    assert_eq!(messages["items"].as_array().unwrap().len(), 4);
    let res = app
        .post_message(&creator, deal_id.parse().unwrap(), "Draft is ready!")
        .await;
    assert_eq!(res.status, StatusCode::CREATED);
    let stats = app
        .call(ApiRequest::get("/api/v1/me/creator-stats").cookie(&creator))
        .await
        .json();
    assert_eq!(stats["snapshots"].as_array().unwrap().len(), 31);
    assert_eq!(
        count(&db, "SELECT count(*) FROM users WHERE role = 'creator'").await,
        12
    );
    // Her completed deal: both reviews are in, so she can't review again.
    let completed = app
        .call(ApiRequest::get("/api/v1/deals?status=completed").cookie(&creator))
        .await
        .json();
    assert_eq!(completed["total"], 1);
    assert_eq!(
        completed["items"][0]["creator"]["rating"],
        serde_json::json!({"average": 5.0, "count": 1})
    );
    let completed_id = completed["items"][0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let deal = app.get_deal(&creator, completed_id).await.json();
    assert_eq!(deal["reviews"].as_array().unwrap().len(), 2);
    assert_eq!(deal["can_review"], false);
    assert_eq!(deal["post_verified"], true);
    assert!(deal["post_metrics"]["likes"].as_i64().unwrap() > 0);
    let earnings = app
        .call(ApiRequest::get("/api/v1/me/earnings").cookie(&creator))
        .await
        .json();
    assert_eq!(earnings["completed_deals"], 1);
    assert_eq!(earnings["earned_paisa"], 2_000_000);
    assert_eq!(earnings["pending_paisa"], 0);

    // The overdue approved deal: brand3 gets one late-payment email per day.
    let run = || async {
        app.call(ApiRequest::post("/api/v1/dev/jobs/payment_reminders/run"))
            .await
            .json()
    };
    assert_eq!(run().await["succeeded"], 1);
    assert_eq!(run().await["succeeded"], 0);
    let late: Vec<_> = app
        .emails_to("brand3@demo.pk")
        .await
        .into_iter()
        .filter(|e| e.subject.starts_with("Payment overdue"))
        .collect();
    assert_eq!(late.len(), 1);
    assert!(late[0].text_body.contains("Rs 9,000"));
}

#[test]
fn seeding_is_development_only() {
    let mut dev = test_config_with(&redis_url(), &[("APP_ENV", "development")]);
    assert!(seed::ensure_allowed(&dev).is_ok());
    assert!(matches!(
        seed::ensure_allowed(&test_config(&redis_url())),
        Err(SeedError::NotDevelopment(_))
    ));
    assert!(matches!(
        seed::ensure_allowed(&deployed_config(
            "production",
            &[("ALLOW_MOCK_PROVIDERS", "true")]
        )),
        Err(SeedError::NotDevelopment(_))
    ));
    dev.instagram.provider = server::config::ProviderMode::Live;
    assert!(matches!(
        seed::ensure_allowed(&dev),
        Err(SeedError::LiveInstagram)
    ));
}
