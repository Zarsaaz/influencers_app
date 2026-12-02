//! `/api/v1/admin/*` (SPEC §9 Admin): platform totals, users (suspend, unsuspend, Spark
//! adjustments), brand verification, reports, orders, deals (dispute resolution) and
//! the audit log.
//!
//! Every route takes [`AdminUser`]: anonymous callers get 401, brands and creators 403
//! `forbidden`. Every write appends an `audit_log` entry in its own transaction.

use axum::extract::{Path, State};
use domain::ValidationErrors;
use domain::billing::OrderStatus;
use domain::deal::{DealStatus, DealTab};
use domain::moderation::{
    AdminUserSearch, DisputeResolutionInput, ReportResolutionInput, ReportStatus,
    SparksAdjustmentInput, parse_audit_action, parse_search, parse_suspend_reason,
};
use domain::pagination::PageRequest;
use domain::text::like_contains_pattern;
use serde::Deserialize;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::AdminUser;
use crate::deals;
use crate::error::{AppError, Problem};
use crate::extract::{Json, Query};
use crate::moderation;
use crate::moderation::Actor;
use crate::moderation::view::{
    AdminDeal, AdminDealCounts, AdminDealDetail, AdminOrder, AdminReport, AdminStats,
    AdminUserDetail, AdminUserView, AuditEntry, BrandStats, DealStats, DealStatusCounts,
    OrderStats, ReportStats, SparksAdjusted, UserStats,
};
use crate::pagination::Page;
use crate::repo;
use crate::repo::admin::{AuditFilter, DealFilter, UserFilter};
use crate::repo::reports::ReportFilter;
use crate::routes::deals::parse_statuses;
use crate::state::AppState;

/// Entries in each "latest" list of the user detail.
const DETAIL_LIST_LEN: i64 = 10;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(stats))
        .routes(routes!(list_users))
        .routes(routes!(get_user))
        .routes(routes!(suspend_user))
        .routes(routes!(unsuspend_user))
        .routes(routes!(adjust_sparks))
        .routes(routes!(verify_brand))
        .routes(routes!(unverify_brand))
        .routes(routes!(list_reports))
        .routes(routes!(resolve_report))
        .routes(routes!(list_orders))
        .routes(routes!(list_deals))
        .routes(routes!(get_deal))
        .routes(routes!(resolve_deal))
        .routes(routes!(list_audit))
}

/// A path id that is not a UUID names nothing.
fn path_id(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|_| AppError::NotFound)
}

/// An optional id filter (blank is none); anything else must be a UUID.
fn query_id(raw: Option<&str>, field: &str, errors: &mut ValidationErrors) -> Option<Uuid> {
    let raw = raw.map(str::trim).filter(|raw| !raw.is_empty())?;
    Uuid::parse_str(raw)
        .map_err(|_| errors.push(field, "Must be a valid id."))
        .ok()
}

fn page_of(
    page: Option<&str>,
    per_page: Option<&str>,
    errors: &mut ValidationErrors,
) -> PageRequest {
    PageRequest::parse(page, per_page)
        .map_err(|page_errors| errors.merge(page_errors))
        .unwrap_or_default()
}

fn finish(errors: ValidationErrors) -> Result<(), AppError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into())
    }
}

/// The user as admins see them (after a change), or 404.
async fn load_user(state: &AppState, id: Uuid) -> Result<AdminUserView, AppError> {
    repo::admin::admin_user(&state.db, id)
        .await?
        .map(AdminUserView::from)
        .ok_or(AppError::NotFound)
}

// ---------------------------------------------------------------- stats

/// Platform totals: users by role and status, sign-ups, brand verification, deals by
/// status, open reports and disputes, paid orders and revenue, Sparks in circulation.
#[utoipa::path(
    get,
    path = "/api/v1/admin/stats",
    operation_id = "admin_stats",
    tag = "admin",
    security(("session" = [])),
    responses(
        (status = 200, description = "Platform totals", body = AdminStats),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn stats(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
) -> Result<Json<AdminStats>, AppError> {
    let row = repo::admin::stats(&state.db).await?;
    let by_status = DealStatusCounts::from_rows(&repo::admin::deals_by_status(&state.db).await?);
    Ok(Json(AdminStats {
        users: UserStats {
            total: row.users_total,
            creators: row.creators,
            brands: row.brands,
            admins: row.admins,
            active: row.active,
            suspended: row.suspended,
            deleted: row.deleted,
            new_7d: row.new_users_7d,
            new_30d: row.new_users_30d,
        },
        brands: BrandStats {
            verified: row.verified_brands,
            unverified: row.unverified_brands,
        },
        deals: DealStats {
            total: by_status.total(),
            disputed: by_status.disputed,
            by_status,
        },
        reports: ReportStats {
            open: row.open_reports,
            total: row.reports_total,
        },
        orders: OrderStats {
            paid_30d: row.orders_paid_30d,
            pending: row.orders_pending,
            revenue_paisa_30d: row.revenue_paisa_30d,
            revenue_paisa_all_time: row.revenue_paisa_all_time,
        },
        sparks_in_circulation: row.sparks_in_circulation,
        generated_at: OffsetDateTime::now_utc(),
    }))
}

// ---------------------------------------------------------------- users

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminUsersQuery {
    /// Part of the email, brand name, Instagram username or creator name (at most 100
    /// characters; a leading `@` is ignored).
    #[param(max_length = 100, example = "noor")]
    pub q: Option<String>,
    /// `creator`, `brand` or `admin`.
    #[param(value_type = Option<crate::repo::profiles::UserRole>)]
    pub role: Option<String>,
    /// `active` or `suspended`.
    #[param(value_type = Option<crate::repo::profiles::UserStatus>)]
    pub status: Option<String>,
    /// Brands with (`true`) or without (`false`) the verified badge (implies
    /// `role=brand`).
    #[param(value_type = Option<bool>)]
    pub verified: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Every account (anonymized ones too), newest first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/users",
    operation_id = "admin_list_users",
    tag = "admin",
    security(("session" = [])),
    params(AdminUsersQuery),
    responses(
        (status = 200, description = "One page of users", body = Page<AdminUserView>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_users(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Query(query): Query<AdminUsersQuery>,
) -> Result<Json<Page<AdminUserView>>, AppError> {
    let filter = AdminUserSearch {
        q: query.q,
        role: query.role,
        status: query.status,
        verified: query.verified,
        page: query.page,
        per_page: query.per_page,
    }
    .validate()?;
    let pattern = filter.q.as_deref().map(like_contains_pattern);
    let users = UserFilter {
        id: None,
        role: filter.role.map(domain::Role::as_str),
        status: filter.status.map(domain::AccountStatus::as_str),
        verified: filter.verified,
        pattern: pattern.as_deref(),
    };
    let page = filter.page;
    let total = repo::admin::count_users(&state.db, &users).await?;
    let items = if total > page.offset() {
        repo::admin::list_users(&state.db, &users, page.limit(), page.offset())
            .await?
            .into_iter()
            .map(AdminUserView::from)
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

/// One account in full: profile, Instagram, wallet, active passes, deal counts, reports
/// about and by them, and the latest audit entries about them.
#[utoipa::path(
    get,
    path = "/api/v1/admin/users/{id}",
    operation_id = "admin_get_user",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "User id")),
    responses(
        (status = 200, description = "The user", body = AdminUserDetail),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such user", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_user(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<AdminUserDetail>, AppError> {
    let id = path_id(&id)?;
    let user = load_user(&state, id).await?;
    let db = &state.db;
    let brand_profile = repo::profiles::brand_profile(db, id).await?;
    let creator_profile = repo::profiles::creator_profile(db, id).await?;
    let instagram = repo::profiles::instagram_account(db, id).await?;
    let passes = repo::profiles::active_passes(db, id).await?;
    let counts = repo::admin::user_deal_counts(
        db,
        id,
        &statuses_of(DealTab::Active),
        &statuses_of(DealTab::Closed),
    )
    .await?;
    let against = ReportFilter {
        target_user_id: Some(id),
        ..ReportFilter::default()
    };
    let open_reports_against = repo::reports::count(
        db,
        &ReportFilter {
            status: Some(ReportStatus::Open.as_str()),
            ..against
        },
    )
    .await?;
    let reports_against = AdminReport::build_many(
        db,
        repo::reports::list(db, &against, DETAIL_LIST_LEN, 0).await?,
    )
    .await?;
    let by = ReportFilter {
        reporter_id: Some(id),
        ..ReportFilter::default()
    };
    let reports_by =
        AdminReport::build_many(db, repo::reports::list(db, &by, DETAIL_LIST_LEN, 0).await?)
            .await?;
    let audit = AuditFilter {
        target_type: Some("user"),
        target_id: Some(id),
        ..AuditFilter::default()
    };
    let recent_audit = AuditEntry::build_many(
        db,
        repo::admin::list_audit(db, &audit, DETAIL_LIST_LEN, 0).await?,
    )
    .await?;
    Ok(Json(AdminUserDetail {
        user,
        brand_profile,
        creator_profile,
        instagram,
        passes,
        deal_counts: AdminDealCounts {
            total: counts.total,
            offers: counts.offers,
            active: counts.active,
            closed: counts.closed,
            disputed: counts.disputed,
            completed: counts.completed,
        },
        open_reports_against,
        reports_against,
        reports_by,
        recent_audit,
    }))
}

fn statuses_of(tab: DealTab) -> Vec<String> {
    tab.statuses().into_iter().map(str::to_owned).collect()
}

/// `{reason}` (suspend).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SuspendRequest {
    /// Why, 3-500 characters (single line; admins only).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 500, example = "Bought followers; see report 0193…")]
    pub reason: Option<String>,
}

/// Suspend an account.
///
/// Its open sessions stop working at once: their next request answers 403
/// `account_suspended` (and ends that session), as does sign-in. The account is hidden
/// from discovery, public profiles and campaign lists. Deals stay as they are. Admins
/// can't be suspended (nor can the caller).
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{id}/suspend",
    operation_id = "admin_suspend_user",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "User id")),
    request_body = SuspendRequest,
    responses(
        (status = 200, description = "The suspended user", body = AdminUserView),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such user (or anonymized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: already suspended, an admin, or the caller", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` missing, too short or too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn suspend_user(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
    Json(body): Json<SuspendRequest>,
) -> Result<Json<AdminUserView>, AppError> {
    let id = path_id(&id)?;
    let reason = parse_suspend_reason(body.reason.as_deref())?;
    moderation::suspend(&state, Actor::Admin(admin.id), id, &reason).await?;
    Ok(Json(load_user(&state, id).await?))
}

/// Make a suspended account active again (it can sign in again).
///
/// Every session from before the unsuspension is revoked, so the user signs in afresh.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{id}/unsuspend",
    operation_id = "admin_unsuspend_user",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "User id")),
    responses(
        (status = 200, description = "The active user", body = AdminUserView),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such user (or anonymized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not suspended", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unsuspend_user(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<AdminUserView>, AppError> {
    let id = path_id(&id)?;
    moderation::unsuspend(&state, Actor::Admin(admin.id), id).await?;
    Ok(Json(load_user(&state, id).await?))
}

/// `{delta, note}` (Spark adjustment).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SparksAdjustmentRequest {
    /// Sparks to add (positive) or remove (negative); not zero, at most 1000 either way.
    #[serde(default)]
    #[schema(required = true, value_type = i64, minimum = -1000, maximum = 1000, example = 5)]
    pub delta: Option<i64>,
    /// Why, 3-200 characters (single line). The brand sees it on their ledger.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 200, example = "Refund for a failed offer")]
    pub note: Option<String>,
}

/// Add or remove a brand's Sparks.
///
/// Writes an `admin_adjust` ledger row and updates the wallet in one transaction.
#[utoipa::path(
    post,
    path = "/api/v1/admin/users/{id}/sparks",
    operation_id = "admin_adjust_sparks",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Brand user id")),
    request_body = SparksAdjustmentRequest,
    responses(
        (status = 200, description = "The new balance", body = SparksAdjusted),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such user (or anonymized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`insufficient_sparks`: the balance would go below zero", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (bad `delta` / `note`, or the account is not a brand) or `invalid_body`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn adjust_sparks(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
    Json(body): Json<SparksAdjustmentRequest>,
) -> Result<Json<SparksAdjusted>, AppError> {
    let id = path_id(&id)?;
    let adjustment = SparksAdjustmentInput {
        delta: body.delta,
        note: body.note,
    }
    .validate()?;
    let sparks = moderation::adjust_sparks(&state, &admin, id, &adjustment).await?;
    Ok(Json(SparksAdjusted {
        user_id: id,
        delta: adjustment.delta,
        sparks,
    }))
}

/// Give a brand the verified badge (the brand is notified). Verifying a verified brand
/// changes nothing.
#[utoipa::path(
    post,
    path = "/api/v1/admin/brands/{id}/verify",
    operation_id = "admin_verify_brand",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Brand user id")),
    responses(
        (status = 200, description = "The brand (`verified_brand: true`)", body = AdminUserView),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand (or anonymized)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn verify_brand(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<AdminUserView>, AppError> {
    let id = path_id(&id)?;
    moderation::set_brand_verified(&state, Actor::Admin(admin.id), id, true).await?;
    Ok(Json(load_user(&state, id).await?))
}

/// Remove a brand's verified badge. Unverifying an unverified brand changes nothing.
#[utoipa::path(
    post,
    path = "/api/v1/admin/brands/{id}/unverify",
    operation_id = "admin_unverify_brand",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Brand user id")),
    responses(
        (status = 200, description = "The brand (`verified_brand: false`)", body = AdminUserView),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand (or anonymized)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unverify_brand(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<AdminUserView>, AppError> {
    let id = path_id(&id)?;
    moderation::set_brand_verified(&state, Actor::Admin(admin.id), id, false).await?;
    Ok(Json(load_user(&state, id).await?))
}

// ---------------------------------------------------------------- reports

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminReportsQuery {
    /// `open`, `resolved` or `dismissed` (default: all).
    #[param(value_type = Option<ReportStatus>)]
    pub status: Option<String>,
    /// Reports filed by this user.
    #[param(value_type = Option<Uuid>)]
    pub reporter_id: Option<String>,
    /// Reports about this user.
    #[param(value_type = Option<Uuid>)]
    pub target_user_id: Option<String>,
    /// Reports about this deal.
    #[param(value_type = Option<Uuid>)]
    pub deal_id: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Reports, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/reports",
    operation_id = "admin_list_reports",
    tag = "admin",
    security(("session" = [])),
    params(AdminReportsQuery),
    responses(
        (status = 200, description = "One page of reports", body = Page<AdminReport>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_reports(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Query(query): Query<AdminReportsQuery>,
) -> Result<Json<Page<AdminReport>>, AppError> {
    let mut errors = ValidationErrors::new();
    let status = match query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => ReportStatus::parse(raw).or_else(|| {
            errors.push("status", "Use open, resolved or dismissed.");
            None
        }),
    };
    let reporter_id = query_id(query.reporter_id.as_deref(), "reporter_id", &mut errors);
    let target_user_id = query_id(
        query.target_user_id.as_deref(),
        "target_user_id",
        &mut errors,
    );
    let deal_id = query_id(query.deal_id.as_deref(), "deal_id", &mut errors);
    let page = page_of(
        query.page.as_deref(),
        query.per_page.as_deref(),
        &mut errors,
    );
    finish(errors)?;
    let filter = ReportFilter {
        status: status.map(ReportStatus::as_str),
        reporter_id,
        target_user_id,
        deal_id,
        id: None,
    };
    let total = repo::reports::count(&state.db, &filter).await?;
    let items = if total > page.offset() {
        let rows = repo::reports::list(&state.db, &filter, page.limit(), page.offset()).await?;
        AdminReport::build_many(&state.db, rows).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

/// `{status, note}` (close a report).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ResolveReportRequest {
    /// `resolved` (action taken) or `dismissed` (nothing to act on).
    #[serde(default)]
    #[schema(required = true, value_type = String, example = "resolved")]
    pub status: Option<String>,
    /// For admins only, 3-1000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 1000, example = "Suspended the account: bought followers.")]
    pub note: Option<String>,
}

/// Close an open report.
///
/// Records the admin and the note; the reporter is told their report was reviewed (the
/// note is not shared with them).
#[utoipa::path(
    post,
    path = "/api/v1/admin/reports/{id}/resolve",
    operation_id = "admin_resolve_report",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Report id")),
    request_body = ResolveReportRequest,
    responses(
        (status = 200, description = "The closed report", body = AdminReport),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such report", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the report is already closed", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `status` or `note`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn resolve_report(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
    Json(body): Json<ResolveReportRequest>,
) -> Result<Json<AdminReport>, AppError> {
    let id = path_id(&id)?;
    let resolution = ReportResolutionInput {
        status: body.status,
        note: body.note,
    }
    .validate()?;
    moderation::resolve_report(&state, &admin, id, &resolution).await?;
    let filter = ReportFilter {
        id: Some(id),
        ..ReportFilter::default()
    };
    let rows = repo::reports::list(&state.db, &filter, 1, 0).await?;
    AdminReport::build_many(&state.db, rows)
        .await?
        .into_iter()
        .next()
        .map(Json)
        .ok_or(AppError::NotFound)
}

// ---------------------------------------------------------------- orders

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminOrdersQuery {
    /// `pending`, `paid`, `failed` or `cancelled` (default: all).
    #[param(value_type = Option<crate::repo::orders::OrderStatusSchema>)]
    pub status: Option<String>,
    /// Orders of this buyer.
    #[param(value_type = Option<Uuid>)]
    pub user_id: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Every order, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/orders",
    operation_id = "admin_list_orders",
    tag = "admin",
    security(("session" = [])),
    params(AdminOrdersQuery),
    responses(
        (status = 200, description = "One page of orders", body = Page<AdminOrder>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Query(query): Query<AdminOrdersQuery>,
) -> Result<Json<Page<AdminOrder>>, AppError> {
    let mut errors = ValidationErrors::new();
    let status = match query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => OrderStatus::parse(raw).or_else(|| {
            errors.push("status", "Use pending, paid, failed or cancelled.");
            None
        }),
    };
    let user_id = query_id(query.user_id.as_deref(), "user_id", &mut errors);
    let page = page_of(
        query.page.as_deref(),
        query.per_page.as_deref(),
        &mut errors,
    );
    finish(errors)?;
    let status = status.map(OrderStatus::as_str);
    let total = repo::admin::count_orders(&state.db, status, user_id).await?;
    let items = if total > page.offset() {
        let rows =
            repo::admin::list_orders(&state.db, status, user_id, page.limit(), page.offset())
                .await?;
        AdminOrder::build_many(&state.db, rows).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

// ---------------------------------------------------------------- deals

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminDealsQuery {
    /// Only these statuses, comma-separated (e.g. `disputed`). Default: all.
    #[param(example = "disputed")]
    pub status: Option<String>,
    /// Part of the title, brand name or creator username (at most 100 characters).
    #[param(max_length = 100)]
    pub q: Option<String>,
    /// Deals where this user is the brand or the creator.
    #[param(value_type = Option<Uuid>)]
    pub user_id: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Every deal, most recently changed first.
#[utoipa::path(
    get,
    path = "/api/v1/admin/deals",
    operation_id = "admin_list_deals",
    tag = "admin",
    security(("session" = [])),
    params(AdminDealsQuery),
    responses(
        (status = 200, description = "One page of deals", body = Page<AdminDeal>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_deals(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Query(query): Query<AdminDealsQuery>,
) -> Result<Json<Page<AdminDeal>>, AppError> {
    let mut errors = ValidationErrors::new();
    let statuses = parse_statuses(query.status.as_deref())
        .map_err(|message| errors.push("status", message))
        .unwrap_or_default();
    let q = parse_search(query.q.as_deref())
        .map_err(|message| errors.push("q", message))
        .ok()
        .flatten();
    let user_id = query_id(query.user_id.as_deref(), "user_id", &mut errors);
    let page = page_of(
        query.page.as_deref(),
        query.per_page.as_deref(),
        &mut errors,
    );
    finish(errors)?;
    let pattern = q.as_deref().map(like_contains_pattern);
    let filter = DealFilter {
        statuses: &statuses,
        pattern: pattern.as_deref(),
        user_id,
    };
    let total = repo::admin::count_deals(&state.db, &filter).await?;
    let items = if total > page.offset() {
        let rows = repo::admin::list_deals(&state.db, &filter, page.limit(), page.offset()).await?;
        AdminDeal::build_many(&state.db, rows).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

/// The deal, its message count, reports about it and whether it can be resolved.
async fn deal_detail(state: &AppState, id: Uuid) -> Result<AdminDealDetail, AppError> {
    let deal = deals::load_admin_view(&state.db, id).await?;
    let messages_count = repo::messages::count_for_deal(&state.db, id).await?;
    let filter = ReportFilter {
        deal_id: Some(id),
        ..ReportFilter::default()
    };
    let rows = repo::reports::list(
        &state.db,
        &filter,
        i64::from(domain::pagination::MAX_PER_PAGE),
        0,
    )
    .await?;
    let reports = AdminReport::build_many(&state.db, rows).await?;
    Ok(AdminDealDetail {
        can_resolve: deal.status == DealStatus::Disputed,
        deal,
        messages_count,
        reports,
    })
}

/// One deal in full (any deal; admins are not participants).
#[utoipa::path(
    get,
    path = "/api/v1/admin/deals/{id}",
    operation_id = "admin_get_deal",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The deal", body = AdminDealDetail),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such deal", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_deal(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Path(id): Path<String>,
) -> Result<Json<AdminDealDetail>, AppError> {
    let id = path_id(&id)?;
    Ok(Json(deal_detail(&state, id).await?))
}

/// `{status, note}` (close a dispute).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ResolveDealRequest {
    /// `completed` (the work counts as done; reviews open) or `cancelled`.
    #[serde(default)]
    #[schema(required = true, value_type = String, example = "completed")]
    pub status: Option<String>,
    /// The decision, 3-1000 characters; line breaks are kept. Both parties see it (in
    /// their notification and email; a cancelled deal also shows it as its cancel reason,
    /// cut to 500 characters).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 1000, example = "The reel is back up, so the deal counts as completed.")]
    pub note: Option<String>,
}

/// Close a disputed deal as `completed` or `cancelled`.
///
/// Both parties are notified (and emailed when their email is verified). No Sparks
/// move.
#[utoipa::path(
    post,
    path = "/api/v1/admin/deals/{id}/resolve",
    operation_id = "admin_resolve_deal",
    tag = "admin",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = ResolveDealRequest,
    responses(
        (status = 200, description = "The closed deal", body = AdminDealDetail),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such deal", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `disputed`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `status` or `note`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn resolve_deal(
    State(state): State<AppState>,
    AdminUser(admin): AdminUser,
    Path(id): Path<String>,
    Json(body): Json<ResolveDealRequest>,
) -> Result<Json<AdminDealDetail>, AppError> {
    let id = path_id(&id)?;
    let resolution = DisputeResolutionInput {
        status: body.status,
        note: body.note,
    }
    .validate()?;
    deals::resolve_dispute(&state, &admin, id, &resolution).await?;
    Ok(Json(deal_detail(&state, id).await?))
}

// ---------------------------------------------------------------- audit

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AdminAuditQuery {
    /// Entries by this user.
    #[param(value_type = Option<Uuid>)]
    pub actor: Option<String>,
    /// An action (`report.create`) or a prefix of whole segments (`report` matches
    /// `report.create` and `report.resolve`).
    #[param(example = "user")]
    pub action: Option<String>,
    /// `user`, `report`, `deal`, ….
    pub target_type: Option<String>,
    #[param(value_type = Option<Uuid>)]
    pub target_id: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// The audit log, newest first: every admin action, reports filed, admin CLI runs and
/// demo seeding.
#[utoipa::path(
    get,
    path = "/api/v1/admin/audit",
    operation_id = "admin_list_audit",
    tag = "admin",
    security(("session" = [])),
    params(AdminAuditQuery),
    responses(
        (status = 200, description = "One page of audit entries", body = Page<AuditEntry>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not an admin) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_audit(
    State(state): State<AppState>,
    AdminUser(_admin): AdminUser,
    Query(query): Query<AdminAuditQuery>,
) -> Result<Json<Page<AuditEntry>>, AppError> {
    let mut errors = ValidationErrors::new();
    let actor_id = query_id(query.actor.as_deref(), "actor", &mut errors);
    let action = parse_audit_action(query.action.as_deref())
        .map_err(|message| errors.push("action", message))
        .ok()
        .flatten();
    let target_type = parse_audit_action(query.target_type.as_deref())
        .map_err(|_| errors.push("target_type", "Use a type like user, report or deal."))
        .ok()
        .flatten();
    let target_id = query_id(query.target_id.as_deref(), "target_id", &mut errors);
    let page = page_of(
        query.page.as_deref(),
        query.per_page.as_deref(),
        &mut errors,
    );
    finish(errors)?;
    let filter = AuditFilter {
        actor_id,
        action: action.as_deref(),
        target_type: target_type.as_deref(),
        target_id,
    };
    let total = repo::admin::count_audit(&state.db, &filter).await?;
    let items = if total > page.offset() {
        let rows = repo::admin::list_audit(&state.db, &filter, page.limit(), page.offset()).await?;
        AuditEntry::build_many(&state.db, rows).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}
