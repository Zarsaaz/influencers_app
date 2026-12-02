//! `/api/v1/platform/*`: the platform owner console API (SPEC §17).
//!
//! - Disabled (404 for every route) unless `PLATFORM_ADMIN_EMAIL_HASH` and
//!   `PLATFORM_ADMIN_PASSWORD_HASH` are set.
//! - `POST signin` checks the email hash in constant time and the password with argon2
//!   (a dummy verify when the email is wrong), answers the same 401
//!   `invalid_credentials` for any mismatch, is rate limited 5 / 15 min per IP and
//!   50 *failed* attempts / hour overall (fail closed; successful sign-ins don't use
//!   the shared budget), and writes `platform.signin` /
//!   `platform.signin_failed` to `audit_log` (no email in it).
//! - Every other route except `signout` needs the `dp_owner` session ([`OwnerSession`]);
//!   a user's `dp_session` never counts. Responses are `Cache-Control: no-store` (the
//!   global default) and CSRF-checked like the rest of the API.
//! - Dashboard reads are cached in Redis for 60 s (`logs`: 10 s), keyed by route and
//!   parameters; the `x-cache` header says `hit` or `miss`.

use std::time::{Duration, Instant};

use axum::extract::{Request, State};
use axum::http::header::SET_COOKIE;
use axum::http::{Extensions, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use domain::ValidationErrors;
use domain::calendar::{karachi_date, karachi_midnight};
use domain::text::{has_control_chars, like_contains_pattern};
use domain::{Paisa, Role};
use secrecy::ExposeSecret as _;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest as _, Sha256};
use subtle::ConstantTimeEq as _;
use time::format_description::well_known::Rfc3339;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::client_ip;
use crate::config::platform_email_hash;
use crate::error::{AppError, Problem};
use crate::extract::{Json, Query};
use crate::jobs::Job;
use crate::moderation::view::DealStatusCounts;
use crate::platform::cache::{self, CachedJson};
use crate::platform::session::{
    OWNER_IDLE_TTL, OwnerCookie, OwnerSession, OwnerSessionData, clear_owner_cookie, owner_cookie,
};
use crate::platform::traffic::{self, Granularity, TrafficRange};
use crate::platform::view::{
    PlatformActivePasses, PlatformActivity, PlatformActivityItem, PlatformAnalyticsStatus,
    PlatformBeaconCounts, PlatformDayCount, PlatformDayRevenue, PlatformDaySignups,
    PlatformDealTotals, PlatformDependencyHealth, PlatformJobStatus, PlatformLogCapture,
    PlatformLogItem, PlatformLogs, PlatformMoney, PlatformOfferTotals, PlatformOrderOutcomes,
    PlatformOverview, PlatformPaidOrder, PlatformProviderModes, PlatformRevenueSlice,
    PlatformRevenueTotals, PlatformSignedIn, PlatformSignup, PlatformSignupTotals,
    PlatformSparksFlow, PlatformSystem, PlatformTraffic, PlatformUserTotals, PlatformUsers, rate,
};
use crate::rate_limit;
use crate::repo;
use crate::repo::platform::ActivityRow;
use crate::routes::auth::per_ip;
use crate::state::AppState;

/// Entries in the "latest" lists.
const LATEST: i64 = 20;
const ACTIVITY_KINDS: [&str; 5] = ["audit", "signup", "offer", "deal", "payment"];

pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(per_ip(
            state,
            &rate_limit::PLATFORM_SIGNIN_IP,
            OpenApiRouter::new().routes(routes!(signin)),
        ))
        .routes(routes!(signout))
        .routes(routes!(me))
        .routes(routes!(overview))
        .routes(routes!(money))
        .routes(routes!(users))
        .routes(routes!(traffic_report))
        .routes(routes!(activity))
        .routes(routes!(logs))
        .routes(routes!(system))
        .merge(super::platform_people::router())
        .merge(super::platform_admins::router())
        // Outermost: a disabled console has no routes at all (404), before rate limits.
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            console_enabled,
        ))
}

async fn console_enabled(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if state.config.platform_admin.is_none() {
        return AppError::NotFound.into_response();
    }
    next.run(request).await
}

fn finish(errors: ValidationErrors) -> Result<(), AppError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into())
    }
}

fn signed_in(data: OwnerSessionData) -> PlatformSignedIn {
    PlatformSignedIn {
        signed_in: true,
        expires_at: data.expires_at(),
        idle_timeout_secs: OWNER_IDLE_TTL.as_secs(),
    }
}

// ---------------------------------------------------------------- sign-in

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformSignInRequest {
    /// Compared as its SHA-256 after trimming and lowercasing.
    #[serde(default)]
    #[schema(
        required = true,
        format = "email",
        max_length = 254,
        example = "owner@gmail.com"
    )]
    pub email: String,
    #[serde(default)]
    #[schema(required = true, format = Password, max_length = 128)]
    pub password: String,
}

/// Sign the platform owner in.
///
/// Sets the `dp_owner` cookie (12 h at most, 30 min idle). Any wrong email or password
/// gets the same 401 `invalid_credentials`.
#[utoipa::path(
    post,
    path = "/api/v1/platform/signin",
    operation_id = "platform_signin",
    tag = "platform",
    request_body = PlatformSignInRequest,
    responses(
        (status = 200, description = "Signed in", body = PlatformSignedIn,
            headers(("Set-Cookie" = String, description = "`dp_owner` session cookie"))),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`invalid_credentials`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`invalid_body`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts (5 / 15 min per IP, 50 failed / hour overall)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (`Retry-After: 1`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn signin(
    State(state): State<AppState>,
    OwnerCookie(previous): OwnerCookie,
    headers: HeaderMap,
    extensions: Extensions,
    Json(body): Json<PlatformSignInRequest>,
) -> Result<
    (
        StatusCode,
        [(HeaderName, HeaderValue); 1],
        Json<PlatformSignedIn>,
    ),
    AppError,
> {
    let owner = state
        .config
        .platform_admin
        .clone()
        .ok_or(AppError::NotFound)?;
    // One budget of *failures* for the whole console (per-IP limits are applied before
    // this): checked here, counted below only when the attempt fails.
    let budget = state.config.console_key_prefix.as_str();
    state
        .rate_limiter
        .ensure_within(&rate_limit::PLATFORM_SIGNIN_FAILURES, budget)
        .await?;

    let email_ok = bool::from(platform_email_hash(&body.email).ct_eq(&owner.email_hash));
    let stored = (email_ok && body.password.len() <= 1024)
        .then(|| owner.password_hash.expose_secret().to_owned());
    // Wrong email: a dummy verify, so timing doesn't tell which part was wrong.
    let password_ok = state.passwords.verify(body.password, stored).await?;
    let ok = email_ok && password_ok;
    if !ok {
        state
            .rate_limiter
            .record(&rate_limit::PLATFORM_SIGNIN_FAILURES, budget)
            .await;
    }

    let ip = client_ip::resolve(&headers, &extensions, state.config.trust_proxy)
        .map(client_ip::rate_limit_subject);
    let action = if ok {
        "platform.signin"
    } else {
        "platform.signin_failed"
    };
    repo::audit::record(&state.db, None, action, None, &json!({"ip": ip})).await?;
    if !ok {
        tracing::warn!("owner console sign-in failed");
        return Err(AppError::InvalidCredentials);
    }

    if let Some(previous) = previous {
        state.owner_sessions.destroy_token(&previous).await?;
    }
    let (token, data) = state.owner_sessions.create().await?;
    tracing::info!("owner signed in to the console");
    let cookie = owner_cookie(&token, state.config.app_env.secure_cookies());
    Ok((
        StatusCode::OK,
        [(SET_COOKIE, cookie)],
        Json(signed_in(data)),
    ))
}

/// Sign the owner out.
///
/// Ends the session behind the `dp_owner` cookie (if any) and expires the cookie.
#[utoipa::path(
    post,
    path = "/api/v1/platform/signout",
    operation_id = "platform_signout",
    tag = "platform",
    responses(
        (status = 204, description = "Signed out",
            headers(("Set-Cookie" = String, description = "Expires the `dp_owner` cookie"))),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable; the session may still be active", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn signout(
    State(state): State<AppState>,
    OwnerCookie(token): OwnerCookie,
) -> Result<(StatusCode, [(HeaderName, HeaderValue); 1]), AppError> {
    if let Some(token) = token {
        state.owner_sessions.destroy_token(&token).await?;
    }
    let cookie = clear_owner_cookie(state.config.app_env.secure_cookies());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]))
}

/// The owner's session.
#[utoipa::path(
    get,
    path = "/api/v1/platform/me",
    operation_id = "platform_me",
    tag = "platform",
    security(("owner" = [])),
    responses(
        (status = 200, description = "Signed in", body = PlatformSignedIn),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn me(OwnerSession(data): OwnerSession) -> Json<PlatformSignedIn> {
    Json(signed_in(data))
}

// ---------------------------------------------------------------- overview

/// Platform overview: users, daily active users, revenue, offers, deals, Sparks and
/// API health.
#[utoipa::path(
    get,
    path = "/api/v1/platform/overview",
    operation_id = "platform_overview",
    tag = "platform",
    security(("owner" = [])),
    responses(
        (status = 200, description = "Overview (cached 60 s)", body = PlatformOverview,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn overview(
    State(state): State<AppState>,
    _owner: OwnerSession,
) -> Result<CachedJson, AppError> {
    cache::cached(&state, "overview", cache::TTL, compute_overview(&state)).await
}

async fn compute_overview(state: &AppState) -> Result<PlatformOverview, AppError> {
    let now = OffsetDateTime::now_utc();
    let today = karachi_midnight(karachi_date(now));
    // The same 7 days as `active_users.series`.
    let (week, week_start) = range_days(7);
    let (users, revenue, offers, deals, sparks, active_users, signups, daily_revenue) = tokio::try_join!(
        async { Ok::<_, AppError>(repo::platform::user_totals(&state.db, today).await?) },
        async { Ok(repo::platform::revenue_totals(&state.db, today).await?) },
        async { Ok(repo::platform::offer_totals(&state.db, today).await?) },
        async { Ok(repo::admin::deals_by_status(&state.db).await?) },
        async { Ok(repo::platform::sparks_flow(&state.db, now - time::Duration::days(30)).await?) },
        traffic::active_users(state),
        async { Ok(repo::platform::daily_signups(&state.db, week_start).await?) },
        async { Ok(repo::platform::daily_revenue(&state.db, week_start).await?) },
    )?;
    let api_health = traffic::api_health(state).await;
    let by_status = DealStatusCounts::from_rows(&deals);
    let signup_series: Vec<PlatformDayCount> = week
        .iter()
        .map(|day| PlatformDayCount {
            day: day.to_string(),
            count: signups
                .iter()
                .filter(|(d, _, _)| d == day)
                .map(|(_, _, n)| *n)
                .sum(),
        })
        .collect();
    let revenue_series: Vec<PlatformDayRevenue> = week
        .iter()
        .map(|day| {
            let (revenue_paisa, orders) = daily_revenue
                .iter()
                .find(|(d, _, _)| d == day)
                .map_or((0, 0), |(_, revenue, orders)| (*revenue, *orders));
            PlatformDayRevenue {
                day: day.to_string(),
                revenue_paisa,
                orders,
            }
        })
        .collect();
    Ok(PlatformOverview {
        users: PlatformUserTotals {
            total: users.total,
            creators: users.creators,
            brands: users.brands,
            admins: users.admins,
            new_today: users.new_today,
            new_7d: users.new_7d,
            new_30d: users.new_30d,
            verified_brands: users.verified_brands,
            suspended: users.suspended,
            deleted: users.deleted,
            series: signup_series,
        },
        active_users,
        revenue: PlatformRevenueTotals {
            today_paisa: revenue.today,
            last_7d_paisa: revenue.last_7d,
            last_30d_paisa: revenue.last_30d,
            all_time_paisa: revenue.all_time,
            paid_orders: revenue.paid_orders,
            series: revenue_series,
        },
        offers: PlatformOfferTotals {
            sent_today: offers.sent_today,
            sent_7d: offers.sent_7d,
            sent_30d: offers.sent_30d,
            accepted_30d: offers.accepted_30d,
            decided_30d: offers.decided_30d,
            accept_rate_30d: rate(offers.accepted_30d, offers.decided_30d),
        },
        deals: PlatformDealTotals {
            total: by_status.total(),
            by_status,
        },
        sparks: PlatformSparksFlow {
            issued_30d: sparks.issued,
            spent_30d: sparks.spent,
        },
        api_health,
        generated_at: now,
    })
}

// ---------------------------------------------------------------- money and users

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RangeQuery {
    /// `7d`, `30d` (default), `90d` or `365d`: Asia/Karachi days ending today.
    #[param(value_type = Option<String>, example = "30d")]
    pub range: Option<String>,
}

/// `(label, days)` of a money/users range.
fn day_range(raw: Option<&str>) -> Result<(&'static str, i64), AppError> {
    let mut errors = ValidationErrors::new();
    let range = match raw.map(str::trim).filter(|r| !r.is_empty()) {
        None | Some("30d") => ("30d", 30),
        Some("7d") => ("7d", 7),
        Some("90d") => ("90d", 90),
        Some("365d") => ("365d", 365),
        Some(_) => {
            errors.push("range", "Use 7d, 30d, 90d or 365d.");
            ("30d", 30)
        }
    };
    finish(errors)?;
    Ok(range)
}

/// The days of a range ending today (oldest first) and the instant the first starts.
fn range_days(days: i64) -> (Vec<Date>, OffsetDateTime) {
    let today = karachi_date(OffsetDateTime::now_utc());
    let list: Vec<Date> = (0..days)
        .rev()
        .filter_map(|back| today.checked_sub(time::Duration::days(back)))
        .collect();
    let since = karachi_midnight(list.first().copied().unwrap_or(today));
    (list, since)
}

/// Money: daily revenue, revenue by product and method, order outcomes, the latest
/// paid orders and active passes.
#[utoipa::path(
    get,
    path = "/api/v1/platform/money",
    operation_id = "platform_money",
    tag = "platform",
    security(("owner" = [])),
    params(RangeQuery),
    responses(
        (status = 200, description = "Money (cached 60 s)", body = PlatformMoney,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: unknown `range`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn money(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<RangeQuery>,
) -> Result<CachedJson, AppError> {
    let (label, days) = day_range(query.range.as_deref())?;
    cache::cached(
        &state,
        &format!("money:{label}"),
        cache::TTL,
        compute_money(&state, label, days),
    )
    .await
}

async fn compute_money(
    state: &AppState,
    label: &str,
    days: i64,
) -> Result<PlatformMoney, AppError> {
    let now = OffsetDateTime::now_utc();
    let (list, since) = range_days(days);
    let db = &state.db;
    let (daily, by_product, by_method, statuses, latest, passes) = tokio::try_join!(
        repo::platform::daily_revenue(db, since),
        repo::platform::revenue_breakdown(db, since, false),
        repo::platform::revenue_breakdown(db, since, true),
        repo::platform::order_statuses(db, since),
        repo::platform::latest_paid_orders(db, LATEST),
        repo::platform::active_passes(db),
    )?;
    let daily: std::collections::HashMap<Date, (i64, i64)> = daily
        .into_iter()
        .map(|(day, revenue, orders)| (day, (revenue, orders)))
        .collect();
    let daily: Vec<PlatformDayRevenue> = list
        .iter()
        .map(|day| {
            let (revenue_paisa, orders) = daily.get(day).copied().unwrap_or((0, 0));
            PlatformDayRevenue {
                day: day.to_string(),
                revenue_paisa,
                orders,
            }
        })
        .collect();
    let status = |name: &str| {
        statuses
            .iter()
            .find(|(status, _)| status == name)
            .map_or(0, |(_, count)| *count)
    };
    let (paid, failed) = (status("paid"), status("failed"));
    let pass = |kind: &str| {
        passes
            .iter()
            .find(|(k, _)| k == kind)
            .map_or(0, |(_, count)| *count)
    };
    let slices = |rows: Vec<(String, i64, i64)>| -> Vec<PlatformRevenueSlice> {
        rows.into_iter()
            .map(|(key, revenue_paisa, orders)| PlatformRevenueSlice {
                key,
                revenue_paisa,
                orders,
            })
            .collect()
    };
    Ok(PlatformMoney {
        range: label.to_owned(),
        from: list.first().map(ToString::to_string).unwrap_or_default(),
        to: list.last().map(ToString::to_string).unwrap_or_default(),
        revenue_paisa: daily.iter().map(|d| d.revenue_paisa).sum(),
        paid_orders: daily.iter().map(|d| d.orders).sum(),
        daily,
        by_product: slices(by_product),
        by_method: slices(by_method),
        orders: PlatformOrderOutcomes {
            paid,
            failed,
            pending: status("pending"),
            cancelled: status("cancelled"),
            failed_rate: rate(failed, paid + failed),
        },
        latest_paid: latest
            .into_iter()
            .map(|row| PlatformPaidOrder {
                id: row.id,
                buyer_id: row.buyer_id,
                buyer: row.buyer,
                buyer_role: row.buyer_role,
                product: row.product,
                amount_paisa: row.amount_paisa,
                method: row.method,
                provider: row.provider,
                paid_at: row.paid_at,
            })
            .collect(),
        active_passes: PlatformActivePasses {
            brand_pass: pass("brand_pass"),
            creator_pass: pass("creator_pass"),
        },
        generated_at: now,
    })
}

/// Users: sign-ups per day by role, totals and the latest sign-ups.
#[utoipa::path(
    get,
    path = "/api/v1/platform/users",
    operation_id = "platform_users",
    tag = "platform",
    security(("owner" = [])),
    params(RangeQuery),
    responses(
        (status = 200, description = "Users (cached 60 s)", body = PlatformUsers,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: unknown `range`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn users(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<RangeQuery>,
) -> Result<CachedJson, AppError> {
    let (label, days) = day_range(query.range.as_deref())?;
    cache::cached(
        &state,
        &format!("users:{label}"),
        cache::TTL,
        compute_users(&state, label, days),
    )
    .await
}

async fn compute_users(
    state: &AppState,
    label: &str,
    days: i64,
) -> Result<PlatformUsers, AppError> {
    let now = OffsetDateTime::now_utc();
    let (list, since) = range_days(days);
    let db = &state.db;
    let (rows, latest, totals) = tokio::try_join!(
        repo::platform::daily_signups(db, since),
        repo::platform::latest_signups(db, LATEST),
        repo::platform::user_totals(db, karachi_midnight(karachi_date(now))),
    )?;
    let daily: Vec<PlatformDaySignups> = list
        .iter()
        .map(|day| {
            let count = |role: Role| {
                rows.iter()
                    .filter(|(d, r, _)| d == day && r == role.as_str())
                    .map(|(_, _, n)| *n)
                    .sum::<i64>()
            };
            let (creators, brands, admins) =
                (count(Role::Creator), count(Role::Brand), count(Role::Admin));
            PlatformDaySignups {
                day: day.to_string(),
                creators,
                brands,
                admins,
                total: creators + brands + admins,
            }
        })
        .collect();
    let sum = |pick: fn(&PlatformDaySignups) -> i64| daily.iter().map(pick).sum::<i64>();
    Ok(PlatformUsers {
        range: label.to_owned(),
        from: list.first().map(ToString::to_string).unwrap_or_default(),
        to: list.last().map(ToString::to_string).unwrap_or_default(),
        totals: PlatformSignupTotals {
            creators: sum(|d| d.creators),
            brands: sum(|d| d.brands),
            admins: sum(|d| d.admins),
            total: sum(|d| d.total),
            live_accounts: totals.total,
        },
        daily,
        latest: latest
            .into_iter()
            .map(|row| PlatformSignup {
                id: row.id,
                role: row.role,
                display: row.display,
                username: row.username,
                status: row.status,
                email_verified: row.email_verified,
                deleted: row.deleted,
                created_at: row.created_at,
            })
            .collect(),
        generated_at: now,
    })
}

// ---------------------------------------------------------------- traffic

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TrafficQuery {
    /// `24h` (default), `7d` or `30d`.
    #[param(value_type = Option<String>, example = "24h")]
    pub range: Option<String>,
    /// `hour` or `day` (Asia/Karachi days). Default: `hour` for 24h and 7d, `day` for
    /// 30d.
    #[param(value_type = Option<String>, example = "hour")]
    pub granularity: Option<String>,
}

/// Traffic: page views and unique visitors, top pages, API requests, error rates, p95
/// latency, top endpoints and rate-limited requests.
///
/// Rolled-up hours come from Postgres; minutes and hours the rollup has not moved yet
/// come from the Redis counters, so the current hour is included.
#[utoipa::path(
    get,
    path = "/api/v1/platform/traffic",
    operation_id = "platform_traffic",
    tag = "platform",
    security(("owner" = [])),
    params(TrafficQuery),
    responses(
        (status = 200, description = "Traffic (cached 60 s)", body = PlatformTraffic,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: unknown `range` or `granularity`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn traffic_report(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<TrafficQuery>,
) -> Result<CachedJson, AppError> {
    let mut errors = ValidationErrors::new();
    let range = match query
        .range
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        None => Some(TrafficRange::Day),
        Some(raw) => TrafficRange::parse(raw).or_else(|| {
            errors.push("range", "Use 24h, 7d or 30d.");
            None
        }),
    };
    let granularity = match query
        .granularity
        .as_deref()
        .map(str::trim)
        .filter(|g| !g.is_empty())
    {
        None => range.map(TrafficRange::default_granularity),
        Some(raw) => Granularity::parse(raw).or_else(|| {
            errors.push("granularity", "Use hour or day.");
            None
        }),
    };
    finish(errors)?;
    let (Some(range), Some(granularity)) = (range, granularity) else {
        return Err(AppError::BadRequest("Invalid traffic query.".to_owned()));
    };
    cache::cached(
        &state,
        &format!("traffic:{}:{}", range.as_str(), granularity.as_str()),
        cache::TTL,
        traffic::traffic(&state, range, granularity),
    )
    .await
}

// ---------------------------------------------------------------- activity

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ActivityQuery {
    /// Only `audit`, `signup`, `offer`, `deal` or `payment` events.
    #[param(value_type = Option<String>, example = "offer")]
    pub kind: Option<String>,
    /// Older than this (the previous page's `next_before`, RFC 3339).
    #[param(value_type = Option<String>, format = DateTime)]
    pub before: Option<String>,
    /// Items per page (default 50, at most 100).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 100)]
    pub limit: Option<String>,
}

fn parse_limit(raw: Option<&str>, max: i64, errors: &mut ValidationErrors) -> i64 {
    match raw.map(str::trim).filter(|l| !l.is_empty()) {
        None => 50.min(max),
        Some(raw) => match raw.parse::<i64>() {
            Ok(limit) if (1..=max).contains(&limit) => limit,
            _ => {
                errors.push("limit", format!("Use a number from 1 to {max}."));
                1
            }
        },
    }
}

/// Recent activity: audit entries, sign-ups, offers, deal milestones and payments,
/// newest first.
#[utoipa::path(
    get,
    path = "/api/v1/platform/activity",
    operation_id = "platform_activity",
    tag = "platform",
    security(("owner" = [])),
    params(ActivityQuery),
    responses(
        (status = 200, description = "One page of events (cached 60 s)", body = PlatformActivity,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: bad `kind`, `before` or `limit`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn activity(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<ActivityQuery>,
) -> Result<CachedJson, AppError> {
    let mut errors = ValidationErrors::new();
    let kind = query
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .and_then(|kind| {
            let known = ACTIVITY_KINDS.iter().find(|k| **k == kind).copied();
            if known.is_none() {
                errors.push("kind", "Use audit, signup, offer, deal or payment.");
            }
            known
        });
    let before = query
        .before
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .and_then(|raw| {
            OffsetDateTime::parse(raw, &Rfc3339)
                .map_err(|_| errors.push("before", "Use an RFC 3339 time (a `next_before`)."))
                .ok()
        });
    let limit = parse_limit(query.limit.as_deref(), 100, &mut errors);
    finish(errors)?;
    let name = format!(
        "activity:{}:{}:{limit}",
        kind.unwrap_or("all"),
        before.map_or(0, OffsetDateTime::unix_timestamp_nanos)
    );
    let db = state.db.clone();
    cache::cached(&state, &name, cache::TTL, async move {
        let rows = repo::platform::activity(&db, kind, before, limit).await?;
        let next_before = (i64::try_from(rows.len()).unwrap_or(0) == limit)
            .then(|| rows.last().and_then(|row| row.at.format(&Rfc3339).ok()))
            .flatten();
        Ok::<_, AppError>(PlatformActivity {
            items: rows.into_iter().map(activity_item).collect(),
            next_before,
        })
    })
    .await
}

fn money_text(amount: Option<i64>) -> String {
    amount.map_or_else(String::new, |paisa| format!(" ({})", Paisa::new(paisa)))
}

fn handle(username: Option<&str>) -> Option<String> {
    username.map(|u| format!("@{u}"))
}

/// The feed line for a row.
fn activity_item(row: ActivityRow) -> PlatformActivityItem {
    let someone = |name: Option<&String>| name.cloned().unwrap_or_else(|| "someone".to_owned());
    let (summary, actor, target, link) = match row.kind.as_str() {
        "signup" => {
            let name = match (row.sub.as_str(), row.username.as_deref()) {
                ("creator", Some(username)) => format!("@{username}"),
                _ => someone(row.target.as_ref()),
            };
            (
                format!("New {}: {name}", row.sub),
                None,
                Some(name),
                row.username.as_ref().map(|u| format!("/c/{u}")),
            )
        }
        "offer" => {
            let creator = handle(row.username.as_deref()).unwrap_or_else(|| "a creator".to_owned());
            (
                format!(
                    "{} sent an offer to {creator}: {}{}",
                    someone(row.actor.as_ref()),
                    row.detail.as_deref().unwrap_or("untitled"),
                    money_text(row.amount_paisa)
                ),
                row.actor.clone(),
                Some(creator),
                None,
            )
        }
        "deal" => {
            let creator = handle(row.username.as_deref()).unwrap_or_else(|| "a creator".to_owned());
            (
                format!(
                    "Deal \"{}\" ({} with {creator}): {}",
                    row.detail.as_deref().unwrap_or("untitled"),
                    someone(row.actor.as_ref()),
                    row.sub
                ),
                row.actor.clone(),
                Some(creator),
                None,
            )
        }
        "payment" => (
            format!(
                "{} paid for {} via {}{}",
                someone(row.actor.as_ref()),
                row.sub,
                row.detail.as_deref().unwrap_or("?"),
                money_text(row.amount_paisa)
            ),
            row.actor.clone(),
            None,
            None,
        ),
        _ => {
            let on = row
                .target
                .as_deref()
                .map_or_else(String::new, |target| format!(" on {target}"));
            let by = row
                .actor
                .as_deref()
                .map_or_else(String::new, |actor| format!(" by {actor}"));
            (
                format!("{}{on}{by}", row.sub),
                row.actor.clone(),
                row.target.clone(),
                None,
            )
        }
    };
    PlatformActivityItem {
        at: row.at,
        kind: row.kind,
        summary,
        actor,
        target,
        link,
    }
}

// ---------------------------------------------------------------- logs

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LogsQuery {
    /// `warn` or `error` (default: both).
    #[param(value_type = Option<String>, example = "error")]
    pub level: Option<String>,
    /// Text in the message (case-insensitive, at most 100 characters).
    #[param(max_length = 100)]
    pub q: Option<String>,
    /// Older than this entry (the previous page's `next_before`).
    #[param(value_type = Option<Uuid>)]
    pub before: Option<String>,
    /// Entries per page (default 50, at most 200).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 200)]
    pub limit: Option<String>,
}

/// Recent WARN/ERROR application logs (kept 7 days), newest first.
#[utoipa::path(
    get,
    path = "/api/v1/platform/logs",
    operation_id = "platform_logs",
    tag = "platform",
    security(("owner" = [])),
    params(LogsQuery),
    responses(
        (status = 200, description = "One page of log entries (cached 10 s)", body = PlatformLogs,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: bad `level`, `q`, `before` or `limit`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn logs(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<LogsQuery>,
) -> Result<CachedJson, AppError> {
    let mut errors = ValidationErrors::new();
    let level = match query
        .level
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        None => None,
        Some("warn") => Some("warn"),
        Some("error") => Some("error"),
        Some(_) => {
            errors.push("level", "Use warn or error.");
            None
        }
    };
    let q = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .and_then(|q| {
            if q.chars().count() > 100 || has_control_chars(q) {
                errors.push("q", "Use at most 100 characters of plain text.");
                None
            } else {
                Some(q.to_owned())
            }
        });
    let before = query
        .before
        .as_deref()
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .and_then(|raw| {
            Uuid::parse_str(raw)
                .map_err(|_| errors.push("before", "Use a log entry id (a `next_before`)."))
                .ok()
        });
    let limit = parse_limit(query.limit.as_deref(), 200, &mut errors);
    finish(errors)?;
    let q_key = q
        .as_deref()
        .map_or_else(|| "-".to_owned(), |q| hex::encode(&Sha256::digest(q)[..8]));
    let name = format!(
        "logs:{}:{q_key}:{}:{limit}",
        level.unwrap_or("all"),
        before.map_or_else(|| "-".to_owned(), |id| id.simple().to_string())
    );
    let db = state.db.clone();
    cache::cached(&state, &name, cache::LOGS_TTL, async move {
        let pattern = q.as_deref().map(like_contains_pattern);
        let rows = repo::app_logs::list(&db, level, pattern.as_deref(), before, limit).await?;
        let next_before = (i64::try_from(rows.len()).unwrap_or(0) == limit)
            .then(|| rows.last().map(|row| row.id.to_string()))
            .flatten();
        Ok::<_, AppError>(PlatformLogs {
            items: rows
                .into_iter()
                .map(|row| PlatformLogItem {
                    id: row.id,
                    at: row.at,
                    level: row.level,
                    target: row.target,
                    message: row.message,
                    request_id: row.request_id,
                    fields: row.fields,
                })
                .collect(),
            next_before,
        })
    })
    .await
}

// ---------------------------------------------------------------- system

/// System: database and Redis health, the last run of every background job, version,
/// uptime, provider modes and this instance's analytics and log capture counters.
#[utoipa::path(
    get,
    path = "/api/v1/platform/system",
    operation_id = "platform_system",
    tag = "platform",
    security(("owner" = [])),
    responses(
        (status = 200, description = "System status (cached 60 s)", body = PlatformSystem,
            headers(("x-cache" = String, description = "`hit` or `miss`"))),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn system(
    State(state): State<AppState>,
    _owner: OwnerSession,
) -> Result<CachedJson, AppError> {
    cache::cached(&state, "system", cache::TTL, compute_system(&state)).await
}

async fn ping_db(state: &AppState) -> PlatformDependencyHealth {
    let started = Instant::now();
    let ping = sqlx::query_scalar!(r#"SELECT 1 AS "one!""#).fetch_one(&state.db);
    let ok = matches!(
        tokio::time::timeout(Duration::from_secs(2), ping).await,
        Ok(Ok(_))
    );
    PlatformDependencyHealth {
        ok,
        latency_ms: ok.then(|| u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
    }
}

async fn ping_redis(state: &AppState) -> PlatformDependencyHealth {
    let started = Instant::now();
    let mut conn = state.redis.clone();
    let cmd = redis::cmd("PING");
    let ok = matches!(
        tokio::time::timeout(Duration::from_secs(1), cmd.query_async::<String>(&mut conn)).await,
        Ok(Ok(_))
    );
    PlatformDependencyHealth {
        ok,
        latency_ms: ok.then(|| u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)),
    }
}

fn mode(mode: crate::config::ProviderMode) -> String {
    match mode {
        crate::config::ProviderMode::Mock => "mock",
        crate::config::ProviderMode::Live => "live",
    }
    .to_owned()
}

async fn compute_system(state: &AppState) -> Result<PlatformSystem, AppError> {
    use std::sync::atomic::Ordering::Relaxed;

    let now = OffsetDateTime::now_utc();
    let day_ago = now - time::Duration::days(1);
    let (database, redis) = tokio::join!(ping_db(state), ping_redis(state));
    let (latest, recent, (warn_24h, error_24h)) = tokio::try_join!(
        repo::job_runs::latest_per_job(&state.db),
        repo::job_runs::failures_since(&state.db, day_ago),
        repo::app_logs::counts_since(&state.db, day_ago),
    )?;
    let jobs = Job::ALL
        .iter()
        .map(|job| {
            let last = latest.iter().find(|run| run.job == job.name());
            let (runs_24h, failed_24h) = recent
                .iter()
                .find(|(name, _, _)| name == job.name())
                .map_or((0, 0), |(_, runs, failed)| (*runs, *failed));
            let note = last.and_then(|run| {
                let report = run.report.as_ref()?;
                report
                    .get("note")
                    .or_else(|| report.get("error"))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            });
            PlatformJobStatus {
                job: job.name().to_owned(),
                interval_secs: job.interval().as_secs(),
                last_started_at: last.map(|run| run.started_at),
                last_finished_at: last.and_then(|run| run.finished_at),
                last_ok: last.and_then(|run| run.ok),
                last_duration_ms: last.and_then(|run| {
                    let finished = run.finished_at?;
                    i64::try_from((finished - run.started_at).whole_milliseconds()).ok()
                }),
                last_note: note,
                runs_24h,
                failed_24h,
            }
        })
        .collect();
    let analytics = &state.analytics;
    let beacon = &analytics.beacon;
    let capture = crate::logs::global_stats();
    let uptime = state.started_at.elapsed();
    Ok(PlatformSystem {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        app_env: state.config.app_env.as_str().to_owned(),
        started_at: now - uptime,
        uptime_secs: uptime.as_secs(),
        database,
        redis,
        jobs,
        providers: PlatformProviderModes {
            instagram: mode(state.config.instagram.provider),
            payments: state.config.payments.provider.as_str().to_owned(),
        },
        analytics: PlatformAnalyticsStatus {
            last_flush_at: analytics.last_flush_ok(),
            flush_lag_secs: analytics.flush_lag_secs(),
            flush_failures: analytics.flush_failures(),
            flush_dropped: analytics.flush_dropped(),
            beacons: PlatformBeaconCounts {
                accepted: beacon.accepted.load(Relaxed),
                dropped: beacon.dropped(),
                invalid: beacon.invalid.load(Relaxed),
                bot: beacon.bot.load(Relaxed),
                prefetch: beacon.prefetch.load(Relaxed),
                rate_limited: beacon.rate_limited.load(Relaxed),
                unavailable: beacon.unavailable.load(Relaxed),
            },
        },
        logs: PlatformLogCapture {
            captured: capture.captured.load(Relaxed),
            dropped: capture.dropped.load(Relaxed),
            written: capture.written.load(Relaxed),
            write_failed: capture.write_failed.load(Relaxed),
            warn_24h,
            error_24h,
        },
        generated_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, sub: &str) -> ActivityRow {
        ActivityRow {
            at: OffsetDateTime::UNIX_EPOCH,
            kind: kind.to_owned(),
            sub: sub.to_owned(),
            actor: Some("Noor Threads".to_owned()),
            target: Some("sana.styles".to_owned()),
            detail: Some("Winter lawn launch".to_owned()),
            amount_paisa: Some(2_500_000),
            ref_id: None,
            username: Some("sana.styles".to_owned()),
        }
    }

    #[test]
    fn activity_summaries() {
        let offer = activity_item(row("offer", "sent"));
        assert_eq!(
            offer.summary,
            "Noor Threads sent an offer to @sana.styles: Winter lawn launch (Rs 25,000)"
        );
        let signup = activity_item(row("signup", "creator"));
        assert_eq!(signup.summary, "New creator: @sana.styles");
        assert_eq!(signup.link.as_deref(), Some("/c/sana.styles"));
        let deal = activity_item(row("deal", "accepted"));
        assert!(deal.summary.ends_with(": accepted"), "{}", deal.summary);
        let payment = activity_item(ActivityRow {
            detail: Some("jazzcash".into()),
            amount_paisa: Some(129_900),
            ..row("payment", "spark_5")
        });
        assert_eq!(
            payment.summary,
            "Noor Threads paid for spark_5 via jazzcash (Rs 1,299)"
        );
        let audit = activity_item(ActivityRow {
            actor: None,
            target: None,
            ..row("audit", "platform.signin_failed")
        });
        assert_eq!(audit.summary, "platform.signin_failed");
    }

    #[test]
    fn ranges() {
        assert_eq!(day_range(None).unwrap(), ("30d", 30));
        assert_eq!(day_range(Some("365d")).unwrap(), ("365d", 365));
        assert!(day_range(Some("1y")).is_err());
        let (days, since) = range_days(7);
        assert_eq!(days.len(), 7);
        assert_eq!(since, karachi_midnight(days[0]));
    }
}
