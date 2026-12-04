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
    campaigns: i64,
    applications: i64,
    reports: i64,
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
        campaigns: count(db, "SELECT count(*) FROM campaigns").await,
        applications: count(db, "SELECT count(*) FROM applications").await,
        reports: count(db, "SELECT count(*) FROM reports").await,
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
            users: 17,
            onboarded_creators: 12,
            brands: 4,
            admins: 1,
            // 30 days of history + today, per creator.
            snapshots: 12 * 31,
            media: 12 * 25,
            // brand1: admin_adjust + pass_grant; brand2 and brand4: admin_adjust; then
            // one offer_hold per demo deal (13), a refund for the declined, withdrawn
            // and expired ones (3), a demo-seed Spark for brand3's first offer (1), and
            // the hold of the offer brand1 made from a campaign application (1).
            ledger: 4 + 13 + 3 + 1 + 1,
            // brand1's Brand Pass + two Creator Passes.
            passes: 3,
            // seed.demo + admin.create, then report.create x3 and report.resolve x2.
            audit: 2 + 3 + 2,
            // 13 demo deals + the offer from a converted application.
            deals: 14,
            // C5: the accepted deal (4) and the cancelled one (2). C6: submitted 3,
            // approved 3, paid 3, completed 2, disputed 3, barter 1.
            messages: 6 + 15,
            // C5: offer_received x7, accepted: offer_accepted + new_message, declined:
            // 1, withdrawn: 1, expired: 2, cancelled: offer_accepted + deal_cancelled.
            // C6 (offer_received + offer_accepted each, then their steps): submitted
            // 3, approved 4, paid 5, completed 9 (incl. 2 reviews), disputed 4,
            // barter 8 (1 review). C7: application_received x11, shortlisted x3
            // (incl. the converted one), rejected x2, and the converted application's
            // offer_received. C8: report_resolved + report_dismissed.
            notifications: 7 + 2 + 1 + 1 + 2 + 2 + 3 + 4 + 5 + 9 + 4 + 8 + 11 + 3 + 2 + 1 + 2,
            // Completed: both sides; barter: the brand only.
            reviews: 3,
            campaigns: 4,
            applications: 11,
            // One open, one resolved, one dismissed.
            reports: 3,
        }
    );
    assert!(first.reports.iter().all(|r| r.created && !r.skipped));
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM reports WHERE status = 'open' AND resolved_by IS NULL"
        )
        .await,
        1
    );
    // Every seeded notification carries params (for the Roman Urdu text).
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM notifications WHERE params IS NULL"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM notifications WHERE kind = 'offer_received' AND params->>'date' IS NULL"
        )
        .await,
        0
    );
    // Campaigns with a product say what it is.
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM campaigns WHERE (compensation = 'paid') <> (product_details IS NULL)"
        )
        .await,
        0
    );
    assert_eq!(ledger_mismatches(&db).await, 0);

    // Sparks: 20 / 5 / 0 / 20 seeded, minus the offers that stayed spent (brand1: two
    // open offers + the accepted deal; brand2: the cancelled deal), with brand1's Brand
    // Pass active. brand4 has no deals yet.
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
            ("brand1@demo.pk".to_owned(), 13, true),
            ("brand2@demo.pk".to_owned(), 2, false),
            ("brand3@demo.pk".to_owned(), 0, false),
            ("brand4@demo.pk".to_owned(), 20, false),
        ]
    );
    assert_eq!(
        first.brands.iter().map(|b| b.sparks).collect::<Vec<_>>(),
        [13, 2, 0, 20]
    );
    // brand1's campaigns: one closed; one application turned into a real offer.
    assert_eq!(first.campaigns.len(), 4);
    assert!(first.campaigns.iter().all(|c| c.created));
    assert_eq!(
        first
            .campaigns
            .iter()
            .map(|c| c.new_applications)
            .sum::<usize>(),
        11
    );
    let converted: Vec<_> = first
        .campaigns
        .iter()
        .filter_map(|c| c.converted_deal)
        .collect();
    assert_eq!(converted.len(), 1);
    let (campaign_id, status, hold): (Option<Uuid>, String, i64) = sqlx::query_as(
        "SELECT d.campaign_id, d.status, (SELECT count(*) FROM spark_ledger l WHERE l.ref_type = 'deal' AND l.ref_id = d.id AND l.reason = 'offer_hold') FROM deals d WHERE d.id = $1",
    )
    .bind(converted[0])
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(campaign_id.is_some());
    assert_eq!((status.as_str(), hold), ("offered", 1));
    let statuses: Vec<(String, i64)> =
        sqlx::query_as("SELECT status, count(*) FROM applications GROUP BY status ORDER BY status")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(
        statuses,
        [
            ("converted".to_owned(), 1),
            ("pending".to_owned(), 6),
            ("rejected".to_owned(), 2),
            ("shortlisted".to_owned(), 2),
        ]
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
            ("offered".to_owned(), 3),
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
        5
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
    assert!(
        second
            .campaigns
            .iter()
            .all(|c| !c.created && c.new_applications == 0)
    );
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
        "Lawn launch: get ready with me",
        "non_payment",
        "dismissed",
        "Nothing to do",
    ] {
        assert!(table.contains(needle), "{needle} missing from:\n{table}");
    }

    // Older notifications without params (from before they existed) get them back.
    let nulled = sqlx::query(
        "UPDATE notifications SET params = NULL \
         WHERE kind IN ('offer_received', 'offer_declined', 'new_message', 'deal_cancelled')",
    )
    .execute(&db)
    .await
    .unwrap()
    .rows_affected();
    assert!(nulled > 5);
    let refilled = seed::run(&db, &app.state.token_cipher, &options)
        .await
        .unwrap();
    assert_eq!(refilled.backfilled_notifications, nulled);
    assert!(refilled.changed_anything());
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM notifications WHERE params IS NULL"
        )
        .await,
        0
    );
    let (title, other, text, date): (String, String, Option<String>, Option<String>) =
        sqlx::query_as(
            "SELECT params->>'deal_title', params->>'other_party', \
                    (SELECT params->>'text' FROM notifications WHERE kind = 'offer_declined'), \
                    params->>'date' \
             FROM notifications WHERE kind = 'offer_received' ORDER BY created_at LIMIT 1",
        )
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(!title.is_empty());
    assert!(!other.is_empty());
    assert!(text.is_some_and(|text| !text.is_empty()));
    assert!(date.is_some());
    assert_eq!(counts(&db).await, after_first);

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
    assert_eq!(me["wallet"]["sparks"], 13);
    assert_eq!(me["passes"][0]["kind"], "brand_pass");

    // brand1's seeded deals: three open offers (one from a campaign application),
    // newest activity first.
    let deals = app
        .call(ApiRequest::get("/api/v1/deals?per_page=50").cookie(&token))
        .await
        .json();
    assert_eq!(deals["total"], 9);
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
        serde_json::json!({"offers": 3, "active": 3, "closed": 3})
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
    assert_eq!(offers["total"], 3);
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

    // The admin's printed password works, and the admin has work waiting: the open
    // report and the disputed deal.
    let admin = session_for(&app, "admin@demo.pk", "DealPakki-admin-1").await;
    assert_eq!(app.me(&admin).await.json()["user"]["role"], "admin");
    let open = app
        .call(ApiRequest::get("/api/v1/admin/reports?status=open").cookie(&admin))
        .await
        .json();
    assert_eq!(open["total"], 1);
    assert_eq!(open["items"][0]["reason"], "non_payment");
    assert_eq!(open["items"][0]["target"]["display"], "Byte Bazaar");
    assert_eq!(
        open["items"][0]["deal"]["title"],
        "Budget earbuds honest review"
    );
    let report_id = open["items"][0]["id"].as_str().unwrap().to_owned();
    let res = app
        .call(
            ApiRequest::post(&format!("/api/v1/admin/reports/{report_id}/resolve"))
                .cookie(&admin)
                .json(&serde_json::json!({"status": "resolved", "note": "Reminded the brand to pay."})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    let disputed = app
        .call(ApiRequest::get("/api/v1/admin/deals?status=disputed").cookie(&admin))
        .await
        .json();
    assert_eq!(disputed["total"], 1);
    let disputed_id = disputed["items"][0]["id"].as_str().unwrap().to_owned();
    let res = app
        .call(
            ApiRequest::post(&format!("/api/v1/admin/deals/{disputed_id}/resolve"))
                .cookie(&admin)
                .json(&serde_json::json!({"status": "completed", "note": "The reel is back up."})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json()["deal"]["status"], "completed");
    let stats = app
        .call(ApiRequest::get("/api/v1/admin/stats").cookie(&admin))
        .await
        .json();
    assert_eq!(stats["reports"]["open"], 0);
    assert_eq!(stats["deals"]["disputed"], 0);
    assert_eq!(
        stats["brands"],
        serde_json::json!({"verified": 1, "unverified": 3})
    );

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

    // Campaigns: brand1 sees its four with applicant counts; Ayesha's application was
    // turned into an offer.
    let campaigns = app
        .call(ApiRequest::get("/api/v1/campaigns?per_page=50").cookie(&token))
        .await
        .json();
    assert_eq!(campaigns["total"], 4);
    let shawl = campaigns["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["title"] == "Winter shawl styling")
        .unwrap()
        .clone();
    assert_eq!(
        shawl["applicant_counts"],
        serde_json::json!({"pending": 2, "shortlisted": 0, "rejected": 1, "converted": 1})
    );
    let mine = app
        .call(ApiRequest::get("/api/v1/me/applications").cookie(&creator))
        .await
        .json();
    assert_eq!(mine["total"], 1);
    assert_eq!(mine["items"][0]["status"], "converted");
    let offer_id = mine["items"][0]["deal_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let offer = app.get_deal(&creator, offer_id).await.json();
    assert_eq!(offer["status"], "offered");
    assert_eq!(offer["campaign_id"], shawl["id"]);
    assert_eq!(mine["quota"]["limit"], 30);
    assert_eq!(mine["quota"]["used"], 1);
    let open = app
        .call(ApiRequest::get("/api/v1/campaigns").cookie(&creator))
        .await
        .json();
    assert_eq!(open["total"], 3);

    // karachi.chatkhara used 4 of the 5 free applications: one more, then 429.
    let hamza = DEMO_CREATORS
        .iter()
        .find(|c| c.username == "karachi.chatkhara")
        .unwrap();
    let hamza = app
        .ig_login(&hamza.login().unwrap(), None)
        .await
        .session_token()
        .unwrap();
    let quota = &app
        .call(ApiRequest::get("/api/v1/me/applications").cookie(&hamza))
        .await
        .json()["quota"];
    assert_eq!(
        (quota["used"].as_i64(), quota["limit"].as_i64()),
        (Some(4), Some(5))
    );
    let first_new = app.campaign(&token).await;
    let second_new = app.campaign(&token).await;
    let res = app.apply(&hamza, first_new, "Count me in!").await;
    assert_eq!(res.status, StatusCode::CREATED);
    app.apply(&hamza, second_new, "And this one?")
        .await
        .assert_problem(StatusCode::TOO_MANY_REQUESTS, "quota_exceeded");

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
fn seeding_needs_development_or_a_demo_deployment() {
    let defaults = SeedOptions::default();
    let own_admin = SeedOptions {
        admin_email: "admin@demo.example".to_owned(),
        admin_password: "Demo-Server-Admin-42".to_owned(),
    };
    let mut dev = test_config_with(&redis_url(), &[("APP_ENV", "development")]);
    assert!(seed::ensure_allowed(&dev, &defaults).is_ok());
    assert!(matches!(
        seed::ensure_allowed(&test_config(&redis_url()), &defaults),
        Err(SeedError::NotDevelopment(_))
    ));

    // A deployed server only when it opted into the mock providers (a demo deployment),
    // and never with the public development admin password.
    for env in ["staging", "production"] {
        let demo = deployed_config(env, &[("ALLOW_MOCK_PROVIDERS", "true")]);
        assert!(seed::ensure_allowed(&demo, &own_admin).is_ok(), "{env}");
        assert!(
            matches!(
                seed::ensure_allowed(&demo, &defaults),
                Err(SeedError::DefaultAdminPassword)
            ),
            "{env}"
        );
        let mut real = deployed_config(env, &[("ALLOW_MOCK_PROVIDERS", "true")]);
        real.allow_mock_providers = false;
        assert!(
            matches!(
                seed::ensure_allowed(&real, &own_admin),
                Err(SeedError::NotDevelopment(_))
            ),
            "{env}"
        );
        let mut live = demo;
        live.instagram.provider = server::config::ProviderMode::Live;
        assert!(
            matches!(
                seed::ensure_allowed(&live, &own_admin),
                Err(SeedError::LiveInstagram)
            ),
            "{env}"
        );
    }

    dev.instagram.provider = server::config::ProviderMode::Live;
    assert!(matches!(
        seed::ensure_allowed(&dev, &defaults),
        Err(SeedError::LiveInstagram)
    ));
}
