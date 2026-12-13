//! Cross-cutting HTTP behaviour (health, docs, errors, headers, CORS) and the
//! database schema invariants.

mod common;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use common::{
    APP_ORIGIN, ApiRequest, DEAD_REDIS_URL, PASSWORD, PROBLEM_JSON, spawn_app, spawn_app_with,
    unique_email,
};
use integrations::InMemoryMailer;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

// ---------------------------------------------------------------- health / meta / docs

#[sqlx::test(migrations = "../../migrations")]
async fn health_live_is_ok(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/health/live").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(res.json(), json!({"status": "ok"}));
}

#[sqlx::test(migrations = "../../migrations")]
async fn health_ready_checks_dependencies(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/health/ready").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        res.json(),
        json!({"status": "ok", "checks": {"postgres": "ok", "redis": "ok"}})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn health_ready_reports_failing_dependency(db: PgPool) {
    let app = spawn_app_with(db, DEAD_REDIS_URL, InMemoryMailer::new()).await;
    let res = app.get("/health/ready").await;
    assert_eq!(res.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        res.json(),
        json!({"status": "error", "checks": {"postgres": "ok", "redis": "error"}})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn meta_reports_service_info(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/v1/meta").await;
    assert_eq!(res.status, StatusCode::OK);
    assert_eq!(
        res.json(),
        json!({"name": "collabseal-api", "version": env!("CARGO_PKG_VERSION"), "env": "test"})
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn openapi_document_is_served(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/docs/openapi.json").await;
    assert_eq!(res.status, StatusCode::OK);
    let doc = res.json();
    assert!(doc["openapi"].as_str().unwrap().starts_with("3."));
    for path in [
        "/health/live",
        "/health/ready",
        "/api/v1/meta",
        "/api/v1/auth/brand/signup",
        "/api/v1/auth/signin",
        "/api/v1/auth/signout",
        "/api/v1/auth/verify-email",
        "/api/v1/auth/resend-verification",
        "/api/v1/auth/forgot-password",
        "/api/v1/auth/reset-password",
        "/api/v1/me",
        "/api/v1/me/password",
        "/api/v1/auth/instagram/start",
        "/api/v1/auth/instagram/callback",
        "/api/v1/me/creator-profile",
        "/api/v1/me/email",
        "/api/v1/me/instagram/refresh",
        "/api/v1/me/creator-stats",
        "/api/v1/me/brand-profile",
        "/api/v1/options",
        "/api/v1/creators",
        "/api/v1/creators/{username}",
        "/api/v1/dev/instagram/authorize",
        "/api/v1/dev/jobs/{job}/run",
        "/api/v1/billing/summary",
        "/api/v1/billing/checkout",
        "/api/v1/billing/orders",
        "/api/v1/billing/orders/{id}",
        "/api/v1/billing/ledger",
        "/api/v1/payments/jazzcash/return",
        "/api/v1/dev/payments/{order_id}",
        "/api/v1/dev/payments/{order_id}/complete",
        "/api/v1/deals",
        "/api/v1/deals/{id}",
        "/api/v1/deals/{id}/accept",
        "/api/v1/deals/{id}/decline",
        "/api/v1/deals/{id}/withdraw",
        "/api/v1/deals/{id}/cancel",
        "/api/v1/deals/{id}/messages",
        "/api/v1/notifications",
        "/api/v1/notifications/unread-count",
        "/api/v1/notifications/read",
        "/api/v1/dev/deals/{id}/force-expire",
        "/api/v1/dev/deals/{id}/backdate-payment-due",
        "/api/v1/deals/counts",
        "/api/v1/deals/{id}/submit",
        "/api/v1/deals/{id}/request-revision",
        "/api/v1/deals/{id}/approve",
        "/api/v1/deals/{id}/mark-paid",
        "/api/v1/deals/{id}/confirm-payment",
        "/api/v1/deals/{id}/dispute",
        "/api/v1/deals/{id}/review",
        "/api/v1/brands/{id}",
        "/api/v1/me/earnings",
        "/api/v1/campaigns",
        "/api/v1/campaigns/{id}",
        "/api/v1/campaigns/{id}/applications",
        "/api/v1/applications/{id}/shortlist",
        "/api/v1/applications/{id}/reject",
        "/api/v1/applications/{id}/offer",
        "/api/v1/me/applications",
        "/api/v1/applications/{id}",
        "/api/v1/reports",
        "/api/v1/admin/stats",
        "/api/v1/admin/users",
        "/api/v1/admin/users/{id}",
        "/api/v1/admin/users/{id}/suspend",
        "/api/v1/admin/users/{id}/unsuspend",
        "/api/v1/admin/users/{id}/sparks",
        "/api/v1/admin/brands/{id}/verify",
        "/api/v1/admin/brands/{id}/unverify",
        "/api/v1/admin/reports",
        "/api/v1/admin/reports/{id}/resolve",
        "/api/v1/admin/orders",
        "/api/v1/admin/deals",
        "/api/v1/admin/deals/{id}",
        "/api/v1/admin/deals/{id}/resolve",
        "/api/v1/admin/audit",
    ] {
        assert!(doc["paths"].get(path).is_some(), "missing {path}");
    }
    assert!(doc["paths"].get("/api/v1/waitlist").is_none());
    for schema in [
        "Me",
        "MeUser",
        "BrandProfile",
        "MyCreatorProfile",
        "CreatorProfile",
        "CreatorStats",
        "Realness",
        "ReasonKey",
        "Options",
        "Product",
        "JobReport",
        "InstagramAccount",
        "Wallet",
        "Pass",
        "Problem",
        "BrandProfileUpdate",
        "CreatorCard",
        "Page_CreatorCard",
        "BillingSummary",
        "DeleteAccountRequest",
        "CheckoutRequest",
        "CheckoutResponse",
        "CheckoutAction",
        "FormField",
        "Order",
        "Page_Order",
        "LedgerEntry",
        "Page_LedgerEntry",
        "OfferInput",
        "Deal",
        "DealSummary",
        "Page_DealSummary",
        "DealStatus",
        "DealAction",
        "Deliverable",
        "Message",
        "MessagePage",
        "Notification",
        "Page_Notification",
        "UnreadCount",
        "PaysOnTime",
        "TimelineEvent",
        "ChatState",
        "Review",
        "Rating",
        "PostMetrics",
        "PublicBrandProfile",
        "BrandReview",
        "DealCounts",
        "Earnings",
        "MonthlyEarnings",
        "NotificationParams",
        "Campaign",
        "Page_Campaign",
        "CampaignInput",
        "CampaignUpdate",
        "CampaignBrand",
        "CampaignStatus",
        "ApplicantCounts",
        "CampaignApplicationRef",
        "Application",
        "Page_Application",
        "ApplicationStatus",
        "ApplicationAction",
        "ApplicationRequest",
        "Applicant",
        "MyApplications",
        "MyApplication",
        "MyApplicationCampaign",
        "ApplicationQuota",
        "ReportInput",
        "Report",
        "ReportReason",
        "ReportStatus",
        "AdminStats",
        "AdminUser",
        "Page_AdminUser",
        "AdminUserDetail",
        "AdminReport",
        "Page_AdminReport",
        "AdminOrder",
        "Page_AdminOrder",
        "AdminDeal",
        "Page_AdminDeal",
        "AdminDealDetail",
        "AuditEntry",
        "Page_AuditEntry",
        "UserRef",
        "SparksAdjusted",
    ] {
        assert!(
            doc["components"]["schemas"].get(schema).is_some(),
            "missing schema {schema}"
        );
    }
    // Every `$ref` resolves (a dangling one breaks the generated web types).
    let mut refs = Vec::new();
    collect_refs(&doc, &mut refs);
    assert!(!refs.is_empty());
    for reference in refs {
        let name = reference
            .strip_prefix("#/components/schemas/")
            .unwrap_or_else(|| panic!("unexpected $ref {reference}"));
        assert!(
            doc["components"]["schemas"].get(name).is_some(),
            "dangling $ref {reference}"
        );
    }
    // Every operation has its own `operationId` (openapi-typescript keys operations by
    // it, so a duplicate makes one path borrow another's types).
    let mut operations = std::collections::HashMap::new();
    for (path, item) in doc["paths"].as_object().expect("paths") {
        for (method, operation) in item.as_object().expect("path item") {
            let id = operation["operationId"]
                .as_str()
                .unwrap_or_else(|| panic!("{method} {path} has no operationId"));
            if let Some(previous) = operations.insert(id.to_owned(), format!("{method} {path}")) {
                panic!("operationId {id} is used by {previous} and {method} {path}");
            }
        }
    }
    assert!(operations.len() > 80, "{}", operations.len());
    let session = &doc["components"]["securitySchemes"]["session"];
    assert_eq!(session["type"], "apiKey");
    assert_eq!(session["in"], "cookie");
    assert_eq!(session["name"], "dp_session");
    let tags: Vec<&str> = doc["tags"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert_eq!(
        tags,
        [
            "health",
            "meta",
            "auth",
            "me",
            "instagram",
            "creators",
            "brands",
            "options",
            "billing",
            "deals",
            "campaigns",
            "notifications",
            "reports",
            "admin",
            "payments",
            "platform",
            "dev"
        ]
    );
    // Real-ness reason keys are an enum the web app can translate exhaustively.
    let keys = doc["components"]["schemas"]["ReasonKey"]["enum"]
        .as_array()
        .expect("ReasonKey enum");
    assert_eq!(keys.len(), domain::realness::ReasonKey::ALL.len());
    assert!(keys.contains(&serde_json::json!("engagement_suspicious")));
    // The interactive UI is development-only.
    assert_eq!(app.get("/api/docs").await.status, StatusCode::NOT_FOUND);
}

/// The document's schema under `T`'s name must be `T`'s own schema. utoipa keeps only
/// one schema per name, so two Rust types sharing a name (in different modules) would
/// silently make one endpoint document the other's shape; this catches it.
#[track_caller]
fn assert_own_schema<T: utoipa::ToSchema>(doc: &Value) {
    let name = T::name();
    let expected = serde_json::to_value(T::schema()).expect("schema JSON");
    assert_eq!(
        doc["components"]["schemas"][name.as_ref()],
        expected,
        "components.schemas.{name} is not the schema of {}: two types share the name `{name}`",
        std::any::type_name::<T>()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn schema_names_are_not_shared_by_two_types(db: PgPool) {
    use server::platform::view as p;

    let app = spawn_app(db).await;
    let doc = app.get("/api/docs/openapi.json").await.json();
    // Owner console DTOs, plus the existing types with generic names they could clash
    // with.
    assert_own_schema::<p::PlatformSignedIn>(&doc);
    assert_own_schema::<p::PlatformOverview>(&doc);
    assert_own_schema::<p::PlatformUserTotals>(&doc);
    assert_own_schema::<p::PlatformActiveUsers>(&doc);
    assert_own_schema::<p::PlatformDayCount>(&doc);
    assert_own_schema::<p::PlatformRevenueTotals>(&doc);
    assert_own_schema::<p::PlatformDayRevenue>(&doc);
    assert_own_schema::<p::PlatformOfferTotals>(&doc);
    assert_own_schema::<p::PlatformDealTotals>(&doc);
    assert_own_schema::<p::PlatformSparksFlow>(&doc);
    assert_own_schema::<p::PlatformApiHealth>(&doc);
    assert_own_schema::<p::PlatformMoney>(&doc);
    assert_own_schema::<p::PlatformRevenueSlice>(&doc);
    assert_own_schema::<p::PlatformOrderOutcomes>(&doc);
    assert_own_schema::<p::PlatformPaidOrder>(&doc);
    assert_own_schema::<p::PlatformActivePasses>(&doc);
    assert_own_schema::<p::PlatformUsers>(&doc);
    assert_own_schema::<p::PlatformDaySignups>(&doc);
    assert_own_schema::<p::PlatformSignupTotals>(&doc);
    assert_own_schema::<p::PlatformSignup>(&doc);
    assert_own_schema::<p::PlatformTraffic>(&doc);
    assert_own_schema::<p::PlatformTrafficPoint>(&doc);
    assert_own_schema::<p::PlatformPageViews>(&doc);
    assert_own_schema::<p::PlatformApiPoint>(&doc);
    assert_own_schema::<p::PlatformApiTotals>(&doc);
    assert_own_schema::<p::PlatformEndpointStats>(&doc);
    assert_own_schema::<p::PlatformActivity>(&doc);
    assert_own_schema::<p::PlatformActivityItem>(&doc);
    assert_own_schema::<p::PlatformLogs>(&doc);
    assert_own_schema::<p::PlatformLogItem>(&doc);
    assert_own_schema::<p::PlatformSystem>(&doc);
    assert_own_schema::<p::PlatformDependencyHealth>(&doc);
    assert_own_schema::<p::PlatformJobStatus>(&doc);
    assert_own_schema::<p::PlatformProviderModes>(&doc);
    assert_own_schema::<p::PlatformAnalyticsStatus>(&doc);
    assert_own_schema::<p::PlatformBeaconCounts>(&doc);
    assert_own_schema::<p::PlatformLogCapture>(&doc);
    {
        use server::platform::people as pp;
        use server::routes::{platform_admins as ra, platform_people as rp};
        assert_own_schema::<pp::PlatformPerson>(&doc);
        assert_own_schema::<pp::PlatformPersonDetail>(&doc);
        assert_own_schema::<pp::PlatformReceivedReview>(&doc);
        assert_own_schema::<pp::PlatformPersonRating>(&doc);
        assert_own_schema::<pp::PlatformPersonDeal>(&doc);
        assert_own_schema::<pp::PlatformPersonDeals>(&doc);
        assert_own_schema::<pp::PlatformPersonOrder>(&doc);
        assert_own_schema::<pp::PlatformPersonOrders>(&doc);
        assert_own_schema::<pp::PlatformPersonReports>(&doc);
        assert_own_schema::<pp::PlatformOwnerMessage>(&doc);
        assert_own_schema::<pp::PlatformPersonMessages>(&doc);
        assert_own_schema::<pp::PlatformPersonActions>(&doc);
        assert_own_schema::<pp::PlatformPersonEvent>(&doc);
        assert_own_schema::<pp::PlatformPersonActivity>(&doc);
        assert_own_schema::<pp::PlatformAdmin>(&doc);
        assert_own_schema::<pp::PlatformAdmins>(&doc);
        assert_own_schema::<domain::owner::OwnerMessageKind>(&doc);
        assert_own_schema::<rp::PlatformSuspendRequest>(&doc);
        assert_own_schema::<rp::PlatformDeleteUserRequest>(&doc);
        assert_own_schema::<rp::PlatformMessageRequest>(&doc);
        assert_own_schema::<ra::PlatformCreateAdminRequest>(&doc);
        assert_own_schema::<ra::PlatformAdminPasswordRequest>(&doc);
        for schema in [
            "Page_PlatformPerson",
            "Page_PlatformPersonDeal",
            "Page_PlatformOwnerMessage",
        ] {
            assert!(
                doc["components"]["schemas"].get(schema).is_some(),
                "missing {schema}"
            );
        }
    }
    assert_own_schema::<server::routes::platform::PlatformSignInRequest>(&doc);
    assert_own_schema::<server::routes::analytics::PlatformPageViewRequest>(&doc);
    assert_own_schema::<server::deals::view::DealSummary>(&doc);
    assert_own_schema::<server::moderation::view::DealStatusCounts>(&doc);
    assert_own_schema::<server::jobs::JobReport>(&doc);

    // The overview's deal totals are `{total, by_status}`, not the deal list item.
    let schemas = &doc["components"]["schemas"];
    let deals_ref = schemas["PlatformOverview"]["properties"]["deals"]["$ref"]
        .as_str()
        .unwrap();
    let deals = &schemas[deals_ref.trim_start_matches("#/components/schemas/")];
    let mut keys: Vec<&String> = deals["properties"].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["by_status", "total"]);
    // Log fields are a string-keyed map of any JSON value.
    let fields = &schemas["PlatformLogItem"]["properties"]["fields"];
    assert_eq!(fields["type"], "object", "{fields}");
    assert!(fields.get("additionalProperties").is_some(), "{fields}");
    // The owner console cookie scheme.
    let owner = &doc["components"]["securitySchemes"]["owner"];
    assert_eq!(owner["in"], "cookie");
    assert_eq!(owner["name"], "dp_owner");
}

// ---------------------------------------------------------------- request handling

#[sqlx::test(migrations = "../../migrations")]
async fn malformed_json_is_problem_json(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .call(ApiRequest::post("/api/v1/auth/signin").raw("application/json", "{\"email\": "))
        .await;
    res.assert_problem(StatusCode::BAD_REQUEST, "invalid_json");

    let res = app
        .call(ApiRequest::post("/api/v1/auth/signin").raw("application/json", "[1, 2, 3]"))
        .await;
    res.assert_problem(StatusCode::UNPROCESSABLE_ENTITY, "invalid_body");
}

#[sqlx::test(migrations = "../../migrations")]
async fn requests_need_a_json_content_type(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app
        .call(
            ApiRequest::post("/api/v1/auth/signin")
                .raw("text/plain", r#"{"email":"a@b.co","password":"x"}"#),
        )
        .await;
    res.assert_problem(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported_media_type");
}

#[sqlx::test(migrations = "../../migrations")]
async fn oversized_bodies_are_rejected(db: PgPool) {
    let app = spawn_app(db).await;
    let body = json!({"email": unique_email("big"), "password": PASSWORD, "brand_name": "x".repeat(70 * 1024)})
        .to_string();

    // Streaming body: rejected while the JSON extractor buffers it.
    let res = app
        .call(ApiRequest::post("/api/v1/auth/brand/signup").raw("application/json", body.clone()))
        .await;
    res.assert_problem(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");

    // Declared Content-Length: rejected up front by the body-limit layer.
    let res = app
        .call(
            ApiRequest::post("/api/v1/auth/brand/signup")
                .raw("application/json", body.clone())
                .header("content-length", &body.len().to_string()),
        )
        .await;
    res.assert_problem(StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
    assert_eq!(app.count("SELECT count(*) FROM users").await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn unknown_routes_and_methods_are_problem_json(db: PgPool) {
    let app = spawn_app(db).await;

    let res = app.get("/api/v1/nope").await;
    res.assert_problem(StatusCode::NOT_FOUND, "not_found");

    let res = app.get("/api/v1/auth/signin").await;
    res.assert_problem(StatusCode::METHOD_NOT_ALLOWED, "method_not_allowed");
    assert!(res.header("allow").unwrap().contains("POST"));

    // The waitlist is gone.
    let res = app
        .post_json(
            "/api/v1/waitlist",
            &json!({"email": "a@b.co", "role": "brand"}),
        )
        .await;
    res.assert_problem(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = "../../migrations")]
async fn responses_carry_request_id_and_security_headers(db: PgPool) {
    let app = spawn_app(db).await;

    let res = app.get("/api/v1/meta").await;
    let request_id = res.header("x-request-id").expect("generated request id");
    assert_eq!(Uuid::parse_str(request_id).unwrap().get_version_num(), 7);
    assert_eq!(res.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(res.header("x-frame-options"), Some("DENY"));
    assert_eq!(res.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(res.header("cache-control"), Some("no-store"));

    // A well-formed upstream id is propagated…
    let res = app
        .send(
            Request::get("/health/live")
                .header("x-request-id", "lb-1234.abcd")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(res.header("x-request-id"), Some("lb-1234.abcd"));

    // …but a suspicious one is replaced.
    let res = app
        .send(
            Request::get("/health/live")
                .header("x-request-id", "x".repeat(200))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_ne!(res.header("x-request-id"), Some("x".repeat(200).as_str()));
}

/// Audit L4: deployed, the request id is always ours.
#[sqlx::test(migrations = "../../migrations")]
async fn deployed_apps_ignore_client_request_ids(db: PgPool) {
    let app = common::spawn_app_with_config(
        db,
        common::deployed_config("production", &[("ALLOW_MOCK_PROVIDERS", "true")]),
    )
    .await;
    let res = app
        .send(
            Request::get("/health/live")
                .header("x-request-id", "lb-1234.abcd")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    let id = res.header("x-request-id").expect("a request id");
    assert_ne!(id, "lb-1234.abcd");
    assert_eq!(Uuid::parse_str(id).unwrap().get_version_num(), 7);
}

#[sqlx::test(migrations = "../../migrations")]
async fn cors_allows_only_the_app_origin(db: PgPool) {
    let app = spawn_app(db).await;
    let preflight = |origin: &str| {
        Request::builder()
            .method(Method::OPTIONS)
            .uri("/api/v1/auth/signin")
            .header(header::ORIGIN, origin)
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
            .body(Body::empty())
            .unwrap()
    };

    let res = app.send(preflight(APP_ORIGIN)).await;
    assert!(res.status.is_success());
    assert_eq!(res.header("access-control-allow-origin"), Some(APP_ORIGIN));
    assert_eq!(res.header("access-control-allow-credentials"), Some("true"));

    let res = app.send(preflight("https://evil.example")).await;
    assert_eq!(res.header("access-control-allow-origin"), None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn problem_responses_use_problem_json(db: PgPool) {
    let app = spawn_app(db).await;
    let res = app.get("/api/v1/me").await;
    res.assert_problem(StatusCode::UNAUTHORIZED, "unauthenticated");
    let body = res.json();
    assert_eq!(body["type"], "about:blank");
    assert_eq!(body["status"], 401);
    assert_eq!(body["title"], "Unauthorized");
    assert!(body["detail"].is_string());
    assert_eq!(res.header("content-type"), Some(PROBLEM_JSON));
}

// ---------------------------------------------------------------- schema invariants

#[sqlx::test(migrations = "../../migrations")]
async fn every_table_has_timestamps_and_an_updated_at_trigger(db: PgPool) {
    let missing: Vec<String> = sqlx::query_scalar(
        r"
        SELECT t.tablename::text
        FROM pg_tables t
        WHERE t.schemaname = 'public'
          AND t.tablename <> '_sqlx_migrations'
          AND (
            NOT EXISTS (
              SELECT 1 FROM information_schema.columns c
              WHERE c.table_schema = 'public' AND c.table_name = t.tablename
                AND c.column_name = 'created_at' AND c.data_type = 'timestamp with time zone'
            )
            OR NOT EXISTS (
              SELECT 1 FROM information_schema.columns c
              WHERE c.table_schema = 'public' AND c.table_name = t.tablename
                AND c.column_name = 'updated_at' AND c.data_type = 'timestamp with time zone'
            )
            OR NOT EXISTS (
              SELECT 1 FROM pg_trigger g
              WHERE g.tgrelid = format('public.%I', t.tablename)::regclass
                AND g.tgfoid = 'set_updated_at'::regproc
            )
          )
        ",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(missing, Vec::<String>::new());

    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_tables WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(tables, 25, "every v1 table exists and the waitlist is gone");
}

#[sqlx::test(migrations = "../../migrations")]
async fn every_foreign_key_is_indexed(db: PgPool) {
    let unindexed: Vec<String> = sqlx::query_scalar(
        r"
        SELECT format('%s.%s', c.conrelid::regclass, a.attname)
        FROM pg_constraint c
        JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
        WHERE c.contype = 'f'
          AND NOT EXISTS (
            SELECT 1 FROM pg_index i
            WHERE i.indrelid = c.conrelid AND i.indkey[0] = c.conkey[1] AND i.indpred IS NULL
          )
        ",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(unindexed, Vec::<String>::new());
}

async fn insert_user(
    db: &PgPool,
    role: &str,
    password_hash: Option<&str>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    let email = (role != "creator").then(|| unique_email(role));
    sqlx::query("INSERT INTO users (id, role, email, password_hash) VALUES ($1, $2, $3, $4)")
        .bind(id)
        .bind(role)
        .bind(email)
        .bind(password_hash)
        .execute(db)
        .await?;
    Ok(id)
}

#[sqlx::test(migrations = "../../migrations")]
async fn credential_rules_depend_on_role(db: PgPool) {
    assert!(insert_user(&db, "creator", None).await.is_ok());
    assert!(insert_user(&db, "brand", Some("$argon2id$x")).await.is_ok());
    assert!(insert_user(&db, "admin", Some("$argon2id$x")).await.is_ok());
    // Creators never have a password; brands and admins always do.
    assert!(
        insert_user(&db, "creator", Some("$argon2id$x"))
            .await
            .is_err()
    );
    assert!(insert_user(&db, "brand", None).await.is_err());
    assert!(insert_user(&db, "admin", None).await.is_err());
    assert!(
        insert_user(&db, "staff", Some("$argon2id$x"))
            .await
            .is_err()
    );

    // Emails are unique case-insensitively.
    let email = unique_email("dup");
    let insert = |email: String| {
        sqlx::query(
            "INSERT INTO users (id, role, email, password_hash) VALUES ($1, 'brand', $2, 'h')",
        )
        .bind(Uuid::now_v7())
        .bind(email)
        .execute(&db)
    };
    assert!(insert(email.clone()).await.is_ok());
    assert!(insert(email.to_uppercase()).await.is_err());
}

#[sqlx::test(migrations = "../../migrations")]
async fn deal_constraints_are_enforced(db: PgPool) {
    let brand = insert_user(&db, "brand", Some("h")).await.unwrap();
    let creator = insert_user(&db, "creator", None).await.unwrap();
    let insert = |compensation: &'static str,
                  amount: Option<i64>,
                  product: Option<&'static str>,
                  deadline: &'static str,
                  payment_due: &'static str| {
        let db = db.clone();
        async move {
            sqlx::query(
                r#"
                INSERT INTO deals (id, brand_id, creator_id, title, brief, deliverables,
                                   compensation, amount_paisa, product_details, deadline,
                                   payment_due, expires_at)
                VALUES ($1, $2, $3, 'Eid reel', 'One reel about our chai', '[{"kind":"reel","count":1}]',
                        $4, $5, $6, $7::date, $8::date, now() + interval '72 hours')
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(brand)
            .bind(creator)
            .bind(compensation)
            .bind(amount)
            .bind(product)
            .bind(deadline)
            .bind(payment_due)
            .execute(&db)
            .await
        }
    };

    // Money rules.
    assert!(
        insert("paid", None, None, "2027-01-10", "2027-01-20")
            .await
            .is_err()
    );
    assert!(
        insert("paid", Some(0), None, "2027-01-10", "2027-01-20")
            .await
            .is_err()
    );
    assert!(
        insert(
            "barter",
            Some(500_000),
            Some("Gift box"),
            "2027-01-10",
            "2027-01-20"
        )
        .await
        .is_err()
    );
    // Product details for barter and paid_plus_product.
    assert!(
        insert("barter", None, None, "2027-01-10", "2027-01-20")
            .await
            .is_err()
    );
    assert!(
        insert(
            "paid_plus_product",
            Some(500_000),
            Some("  "),
            "2027-01-10",
            "2027-01-20"
        )
        .await
        .is_err()
    );
    // Payment is due on or after the deadline.
    assert!(
        insert("paid", Some(500_000), None, "2027-01-10", "2027-01-09")
            .await
            .is_err()
    );

    // One open offer per brand -> creator pair.
    assert!(
        insert("paid", Some(500_000), None, "2027-01-10", "2027-01-10")
            .await
            .is_ok()
    );
    assert!(
        insert("barter", None, Some("Gift box"), "2027-01-10", "2027-01-20")
            .await
            .is_err()
    );
    sqlx::query("UPDATE deals SET status = 'accepted'")
        .execute(&db)
        .await
        .unwrap();
    assert!(
        insert("barter", None, Some("Gift box"), "2027-01-10", "2027-01-20")
            .await
            .is_ok()
    );
    assert!(
        insert(
            "paid_plus_product",
            Some(1),
            Some("Kurta"),
            "2027-01-10",
            "2027-01-20"
        )
        .await
        .is_err()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn ledger_wallet_and_review_constraints(db: PgPool) {
    let brand = insert_user(&db, "brand", Some("h")).await.unwrap();
    sqlx::query("INSERT INTO wallets (user_id) VALUES ($1)")
        .bind(brand)
        .execute(&db)
        .await
        .unwrap();
    // Balances never go negative.
    assert!(
        sqlx::query("UPDATE wallets SET sparks = -1 WHERE user_id = $1")
            .bind(brand)
            .execute(&db)
            .await
            .is_err()
    );
    // Holds are debits, purchases credits.
    let ledger = |delta: i32, reason: &'static str| {
        sqlx::query("INSERT INTO spark_ledger (id, user_id, delta, reason) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::now_v7())
            .bind(brand)
            .bind(delta)
            .bind(reason)
            .execute(&db)
    };
    assert!(ledger(5, "purchase").await.is_ok());
    assert!(ledger(-1, "offer_hold").await.is_ok());
    assert!(ledger(1, "offer_hold").await.is_err());
    assert!(ledger(-5, "purchase").await.is_err());
    assert!(ledger(-2, "admin_adjust").await.is_ok());
    assert!(ledger(0, "admin_adjust").await.is_err());
    assert!(ledger(1, "gift").await.is_err());

    // The updated_at trigger moves the timestamp on UPDATE.
    sqlx::query("UPDATE wallets SET sparks = 3 WHERE user_id = $1")
        .bind(brand)
        .execute(&db)
        .await
        .unwrap();
    let (created, updated): (time::OffsetDateTime, time::OffsetDateTime) =
        sqlx::query_as("SELECT created_at, updated_at FROM wallets WHERE user_id = $1")
            .bind(brand)
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(updated > created);

    // Ratings are 1-5.
    let creator = insert_user(&db, "creator", None).await.unwrap();
    let deal = Uuid::now_v7();
    sqlx::query(
        r"
        INSERT INTO deals (id, brand_id, creator_id, title, brief, deliverables, compensation,
                           amount_paisa, deadline, payment_due, status, expires_at)
        VALUES ($1, $2, $3, 'Eid reel', 'Brief', '[{}]', 'paid', 100, '2027-01-01', '2027-01-01',
                'completed', now())
        ",
    )
    .bind(deal)
    .bind(brand)
    .bind(creator)
    .execute(&db)
    .await
    .unwrap();
    let review = |rating: i16| {
        sqlx::query(
            "INSERT INTO reviews (id, deal_id, reviewer_id, reviewee_id, rating) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::now_v7())
        .bind(deal)
        .bind(brand)
        .bind(creator)
        .bind(rating)
        .execute(&db)
    };
    assert!(review(0).await.is_err());
    assert!(review(6).await.is_err());
    assert!(review(5).await.is_ok());
    assert!(review(4).await.is_err(), "one review per side per deal");
}

fn collect_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(target) if key == "$ref" => out.push(target.clone()),
                    _ => collect_refs(value, out),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_refs(item, out)),
        _ => {}
    }
}
