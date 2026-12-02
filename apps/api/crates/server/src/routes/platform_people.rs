//! `/api/v1/platform/people` and `/api/v1/platform/users/{id}/*`: the owner console's
//! people pages (C11). Brands and creators only; admins have their own page
//! (`routes::platform_admins`) and are 404 here.
//!
//! - Every route needs the owner session ([`OwnerSession`]): 401 for anyone else, a
//!   user's or admin's `dp_session` included. Responses are `Cache-Control: no-store`
//!   and not cached (actions must show at once).
//! - Writes reuse the moderation and account-deletion code paths with
//!   [`Actor::Owner`], so the rules are the same as for admins and `DELETE /me`; every
//!   write is audited with no actor and `meta.by = "owner"`.
//! - Writes are rate limited per owner (fail closed): actions 60 / hour, messages 30 /
//!   hour.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain::moderation::{ReportStatus, parse_suspend_reason};
use domain::owner::{OwnerMessageInput, PeopleSearch, parse_delete_reason};
use domain::pagination::PageRequest;
use domain::text::like_contains_pattern;
use domain::{AccountStatus, Role, ValidationErrors};
use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::accounts;
use crate::error::{AppError, Problem};
use crate::extract::{Json, Query};
use crate::moderation::view::{AdminReport, DealStatusCounts, UserRefs};
use crate::moderation::{self, Actor};
use crate::pagination::Page;
use crate::platform::messages;
use crate::platform::people::{
    PlatformOwnerMessage, PlatformPerson, PlatformPersonActions, PlatformPersonActivity,
    PlatformPersonDeal, PlatformPersonDeals, PlatformPersonDetail, PlatformPersonMessages,
    PlatformPersonOrder, PlatformPersonOrders, PlatformPersonRating, PlatformPersonReports,
    PlatformReceivedReview, person_event,
};
use crate::platform::session::OwnerSession;
use crate::rate_limit::{self, RateLimitPolicy};
use crate::repo;
use crate::repo::people::{PeopleQuery, PersonRow};
use crate::repo::reports::ReportFilter;
use crate::state::AppState;

/// Entries in each "recent" list of the person page.
const RECENT: i64 = 10;
/// Default and largest activity page.
const ACTIVITY_DEFAULT: i64 = 30;
const ACTIVITY_MAX: i64 = 100;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_people))
        .routes(routes!(get_person, delete_person))
        .routes(routes!(person_activity))
        .routes(routes!(person_deals))
        .routes(routes!(suspend_person))
        .routes(routes!(unsuspend_person))
        .routes(routes!(verify_brand))
        .routes(routes!(unverify_brand))
        .routes(routes!(list_messages, send_message))
}

/// A path id that is not a UUID names nothing.
fn path_id(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|_| AppError::NotFound)
}

fn finish(errors: ValidationErrors) -> Result<(), AppError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.into())
    }
}

/// One budget per owner console (there is one owner).
async fn limit(state: &AppState, policy: &RateLimitPolicy) -> Result<(), AppError> {
    state
        .rate_limiter
        .enforce(policy, &state.config.console_key_prefix)
        .await
}

/// The brand or creator `id` (deleted ones too), or 404 (unknown id or an admin).
async fn load_person(state: &AppState, id: Uuid) -> Result<PersonRow, AppError> {
    repo::people::person(&state.db, id)
        .await?
        .ok_or(AppError::NotFound)
}

/// Like [`load_person`], but 404 for a deleted account too.
async fn load_live_person(state: &AppState, id: Uuid) -> Result<PersonRow, AppError> {
    let person = load_person(state, id).await?;
    if person.deleted_at.is_some() {
        return Err(AppError::NotFound);
    }
    Ok(person)
}

// ---------------------------------------------------------------- list

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PeopleListQuery {
    /// Part of the email, brand name, Instagram username or creator name (at most 100
    /// characters; a leading `@` is ignored).
    #[param(max_length = 100, example = "noor")]
    pub q: Option<String>,
    /// `brand` or `creator`.
    #[param(example = "creator")]
    pub role: Option<String>,
    /// `active`, `suspended` or `deleted` (default: every account that is not deleted).
    #[param(example = "suspended")]
    pub status: Option<String>,
    /// Brands with (`true`) or without (`false`) the verified badge (implies
    /// `role=brand`).
    #[param(value_type = Option<bool>)]
    pub verified: Option<String>,
    /// `newest` (default), `rating` (lowest first; unrated last), `reports` (most open
    /// reports first) or `active` (most recently active first).
    #[param(example = "rating")]
    pub sort: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Brands and creators with their rating, open reports and last activity.
#[utoipa::path(
    get,
    path = "/api/v1/platform/people",
    operation_id = "platform_people",
    tag = "platform",
    security(("owner" = [])),
    params(PeopleListQuery),
    responses(
        (status = 200, description = "One page of people", body = Page<PlatformPerson>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_people(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Query(query): Query<PeopleListQuery>,
) -> Result<Json<Page<PlatformPerson>>, AppError> {
    let filter = PeopleSearch {
        q: query.q,
        role: query.role,
        status: query.status,
        verified: query.verified,
        sort: query.sort,
        page: query.page,
        per_page: query.per_page,
    }
    .validate()?;
    let pattern = filter.q.as_deref().map(like_contains_pattern);
    let people = PeopleQuery {
        id: None,
        role: filter.role.map(Role::as_str),
        status: filter.status.map(domain::owner::PeopleStatus::as_str),
        verified: filter.verified,
        pattern: pattern.as_deref(),
        sort: filter.sort.as_str(),
    };
    let page = filter.page;
    let total = repo::people::count(&state.db, &people).await?;
    let items = if total > page.offset() {
        repo::people::list(&state.db, &people, page.limit(), page.offset())
            .await?
            .into_iter()
            .map(PlatformPerson::from)
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

// ---------------------------------------------------------------- detail

/// One brand or creator in full: account, profile and Instagram, wallet and passes,
/// rating with recent reviews, deals, orders, reports about and by them, the owner's
/// messages, and which actions are possible now.
#[utoipa::path(
    get,
    path = "/api/v1/platform/users/{id}",
    operation_id = "platform_person",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)")),
    responses(
        (status = 200, description = "The person", body = PlatformPersonDetail),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand or creator (admins are 404 too), or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_person(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
) -> Result<Json<PlatformPersonDetail>, AppError> {
    let id = path_id(&id)?;
    let row = load_person(&state, id).await?;
    Ok(Json(person_detail(&state, row).await?))
}

#[expect(
    clippy::too_many_lines,
    reason = "one page assembled from many small reads"
)]
async fn person_detail(state: &AppState, row: PersonRow) -> Result<PlatformPersonDetail, AppError> {
    let db = &state.db;
    let id = row.id;
    let against = ReportFilter {
        target_user_id: Some(id),
        ..ReportFilter::default()
    };
    let by = ReportFilter {
        reporter_id: Some(id),
        ..ReportFilter::default()
    };
    let open_against_filter = ReportFilter {
        status: Some(ReportStatus::Open.as_str()),
        ..against
    };
    let (
        brand_profile,
        creator_profile,
        instagram,
        passes,
        reviews,
        deal_counts,
        recent_deals,
        order_totals,
        recent_orders,
        open_against,
        against_total,
        by_total,
        against_rows,
        by_rows,
        message_total,
        message_rows,
    ) = tokio::try_join!(
        repo::profiles::brand_profile(db, id),
        repo::profiles::creator_profile(db, id),
        repo::profiles::instagram_account(db, id),
        repo::profiles::active_passes(db, id),
        repo::people::received_reviews(db, id, RECENT),
        repo::people::deal_counts(db, id),
        repo::people::deals(db, id, RECENT, 0),
        repo::people::order_totals(db, id),
        repo::admin::list_orders(db, None, Some(id), RECENT, 0),
        repo::reports::count(db, &open_against_filter),
        repo::reports::count(db, &against),
        repo::reports::count(db, &by),
        repo::reports::list(db, &against, RECENT, 0),
        repo::reports::list(db, &by, RECENT, 0),
        repo::owner_messages::count_for_user(db, id),
        repo::owner_messages::list_for_user(db, id, RECENT, 0),
    )?;

    let reviewers = UserRefs::load(db, reviews.iter().map(|review| review.reviewer_id)).await?;
    let recent_reviews = reviews
        .into_iter()
        .map(|review| {
            Ok(PlatformReceivedReview {
                id: review.id,
                rating: review.rating,
                comment: review.comment,
                reviewer: reviewers.get(review.reviewer_id)?,
                deal_id: review.deal_id,
                deal_title: review.deal_title,
                created_at: review.created_at,
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    let by_status = DealStatusCounts::from_rows(&deal_counts);
    let open_deals: i64 = deal_counts
        .iter()
        .filter(|(status, _)| accounts::open_deal_statuses().contains(status))
        .map(|(_, count)| count)
        .sum();
    let recent_deals = PlatformPersonDeal::build_many(db, id, recent_deals).await?;
    let against = AdminReport::build_many(db, against_rows).await?;
    let by = AdminReport::build_many(db, by_rows).await?;
    let messages = message_rows
        .into_iter()
        .map(PlatformOwnerMessage::try_from)
        .collect::<Result<Vec<_>, _>>()?;

    let person = PlatformPerson::from(row);
    let live = !person.deleted;
    let suspended = person.status == AccountStatus::Suspended.as_str();
    let brand = person.role == Role::Brand.as_str();
    let actions = PlatformPersonActions {
        suspend: live && !suspended,
        unsuspend: live && suspended,
        verify: live && brand && !person.verified_brand,
        unverify: live && brand && person.verified_brand,
        delete: live && open_deals == 0,
        message: live,
        message_by_email: live && person.email_verified && person.email.is_some(),
    };
    Ok(PlatformPersonDetail {
        rating: PlatformPersonRating {
            summary: person.rating,
            recent: recent_reviews,
        },
        person,
        brand_profile,
        creator_profile,
        instagram,
        passes,
        deals: PlatformPersonDeals {
            total: by_status.total(),
            open: open_deals,
            by_status,
            recent: recent_deals,
        },
        orders: PlatformPersonOrders {
            total: order_totals.total,
            paid: order_totals.paid,
            paid_paisa: order_totals.paid_paisa,
            failed: order_totals.failed,
            pending: order_totals.pending,
            recent: recent_orders
                .into_iter()
                .map(|order| PlatformPersonOrder {
                    id: order.id,
                    product: order.product,
                    amount_paisa: order.amount_paisa,
                    method: order.method,
                    status: order.status,
                    failure_reason: order.failure_reason,
                    created_at: order.created_at,
                    paid_at: order.paid_at,
                })
                .collect(),
        },
        reports: PlatformPersonReports {
            open_against,
            against_total,
            by_total,
            against,
            by,
        },
        messages: PlatformPersonMessages {
            total: message_total,
            recent: messages,
        },
        actions,
    })
}

// ---------------------------------------------------------------- activity

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PersonActivityQuery {
    /// Older than this (the previous page's `next_before`; opaque).
    pub before: Option<String>,
    /// Events per page (default 30, at most 100).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 100)]
    pub limit: Option<String>,
}

/// Separates the time and the tiebreak key in a timeline cursor.
const CURSOR_SEPARATOR: char = '|';

fn parse_cursor(raw: &str) -> Option<(OffsetDateTime, String)> {
    let (at, key) = raw.split_once(CURSOR_SEPARATOR)?;
    let at = OffsetDateTime::parse(at, &Rfc3339).ok()?;
    let valid_key = !key.is_empty()
        && key.len() <= 120
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'));
    valid_key.then(|| (at, key.to_owned()))
}

fn cursor(at: OffsetDateTime, key: &str) -> Option<String> {
    Some(format!(
        "{}{CURSOR_SEPARATOR}{key}",
        at.format(&Rfc3339).ok()?
    ))
}

/// One person's timeline, newest first: sign-up and last sign-in, deal steps (either
/// side), chat messages sent (a count per deal, never the text), reviews given and
/// received, paid and failed orders, reports filed and received, admin and owner
/// actions on them, and the owner's messages.
#[utoipa::path(
    get,
    path = "/api/v1/platform/users/{id}/activity",
    operation_id = "platform_person_activity",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)"), PersonActivityQuery),
    responses(
        (status = 200, description = "One page of events", body = PlatformPersonActivity),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: bad `before` or `limit`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn person_activity(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Query(query): Query<PersonActivityQuery>,
) -> Result<Json<PlatformPersonActivity>, AppError> {
    let id = path_id(&id)?;
    let mut errors = ValidationErrors::new();
    let before = query
        .before
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
        .and_then(|raw| {
            parse_cursor(raw).or_else(|| {
                errors.push("before", "Use the `next_before` of the previous page.");
                None
            })
        });
    let limit = match query
        .limit
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        None => ACTIVITY_DEFAULT,
        Some(raw) => match raw.parse::<i64>() {
            Ok(limit) if (1..=ACTIVITY_MAX).contains(&limit) => limit,
            _ => {
                errors.push("limit", format!("Use a number from 1 to {ACTIVITY_MAX}."));
                ACTIVITY_DEFAULT
            }
        },
    };
    finish(errors)?;
    load_person(&state, id).await?;

    let rows = repo::people::activity(
        &state.db,
        id,
        before.as_ref().map(|(at, key)| (*at, key.as_str())),
        limit,
    )
    .await?;
    let refs = UserRefs::load(&state.db, rows.iter().filter_map(|row| row.other_id)).await?;
    let next_before = (i64::try_from(rows.len()).unwrap_or(0) == limit)
        .then(|| rows.last().and_then(|row| cursor(row.at, &row.sort_key)))
        .flatten();
    Ok(Json(PlatformPersonActivity {
        items: rows
            .iter()
            .map(|row| person_event(id, row, &refs))
            .collect(),
        next_before,
    }))
}

// ---------------------------------------------------------------- deals

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PersonPageQuery {
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

fn page_of(query: &PersonPageQuery) -> Result<PageRequest, AppError> {
    Ok(PageRequest::parse(
        query.page.as_deref(),
        query.per_page.as_deref(),
    )?)
}

/// The person's deals (either side), most recently changed first, with chat counts.
#[utoipa::path(
    get,
    path = "/api/v1/platform/users/{id}/deals",
    operation_id = "platform_person_deals",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)"), PersonPageQuery),
    responses(
        (status = 200, description = "One page of deals", body = Page<PlatformPersonDeal>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `page` or `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn person_deals(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Query(query): Query<PersonPageQuery>,
) -> Result<Json<Page<PlatformPersonDeal>>, AppError> {
    let id = path_id(&id)?;
    let page = page_of(&query)?;
    load_person(&state, id).await?;
    let total =
        DealStatusCounts::from_rows(&repo::people::deal_counts(&state.db, id).await?).total();
    let items = if total > page.offset() {
        let rows = repo::people::deals(&state.db, id, page.limit(), page.offset()).await?;
        PlatformPersonDeal::build_many(&state.db, id, rows).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

// ---------------------------------------------------------------- actions

/// `{reason}` (suspend).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformSuspendRequest {
    /// Why, 3-500 characters (single line; shown to admins and kept in the audit log).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 500, example = "Fake followers; warned twice")]
    pub reason: Option<String>,
}

/// Suspend a brand or creator.
///
/// The same rules as the admin suspension: open sessions get 403 `account_suspended`
/// once, sign-in is refused, the account is hidden from discovery, profiles and
/// campaign lists; deals stay as they are.
#[utoipa::path(
    post,
    path = "/api/v1/platform/users/{id}/suspend",
    operation_id = "platform_suspend_user",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)")),
    request_body = PlatformSuspendRequest,
    responses(
        (status = 200, description = "The suspended person", body = PlatformPerson),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: already suspended", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` missing, too short or too long", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many owner actions (60 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn suspend_person(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Json(body): Json<PlatformSuspendRequest>,
) -> Result<Json<PlatformPerson>, AppError> {
    let id = path_id(&id)?;
    limit(&state, &rate_limit::PLATFORM_PEOPLE_ACTIONS).await?;
    let reason = parse_suspend_reason(body.reason.as_deref())?;
    load_live_person(&state, id).await?;
    moderation::suspend(&state, Actor::Owner, id, &reason).await?;
    Ok(Json(load_person(&state, id).await?.into()))
}

/// Make a suspended brand or creator active again (every older session is revoked).
#[utoipa::path(
    post,
    path = "/api/v1/platform/users/{id}/unsuspend",
    operation_id = "platform_unsuspend_user",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)")),
    responses(
        (status = 200, description = "The active person", body = PlatformPerson),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not suspended", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many owner actions (60 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unsuspend_person(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
) -> Result<Json<PlatformPerson>, AppError> {
    let id = path_id(&id)?;
    limit(&state, &rate_limit::PLATFORM_PEOPLE_ACTIONS).await?;
    load_live_person(&state, id).await?;
    moderation::unsuspend(&state, Actor::Owner, id).await?;
    Ok(Json(load_person(&state, id).await?.into()))
}

/// Give a brand the verified badge (a no-op when it already has it). The brand is
/// notified.
#[utoipa::path(
    post,
    path = "/api/v1/platform/brands/{id}/verify",
    operation_id = "platform_verify_brand",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id of a brand")),
    responses(
        (status = 200, description = "The brand", body = PlatformPerson),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many owner actions (60 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn verify_brand(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
) -> Result<Json<PlatformPerson>, AppError> {
    set_badge(&state, &id, true).await
}

/// Take a brand's verified badge away (a no-op when it has none).
#[utoipa::path(
    post,
    path = "/api/v1/platform/brands/{id}/unverify",
    operation_id = "platform_unverify_brand",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id of a brand")),
    responses(
        (status = 200, description = "The brand", body = PlatformPerson),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many owner actions (60 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unverify_brand(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
) -> Result<Json<PlatformPerson>, AppError> {
    set_badge(&state, &id, false).await
}

async fn set_badge(
    state: &AppState,
    id: &str,
    verified: bool,
) -> Result<Json<PlatformPerson>, AppError> {
    let id = path_id(id)?;
    limit(state, &rate_limit::PLATFORM_PEOPLE_ACTIONS).await?;
    moderation::set_brand_verified(state, Actor::Owner, id, verified).await?;
    Ok(Json(load_person(state, id).await?.into()))
}

/// `{reason}` (owner deletion).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformDeleteUserRequest {
    /// Why, 3-500 characters (single line; kept in the audit log).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 500, example = "Fake brand; asked creators for money")]
    pub reason: Option<String>,
}

/// Delete a brand's or creator's account.
///
/// The same anonymization as `DELETE /me` (credentials, profile, Instagram data,
/// notifications and tokens go; deals, reviews and orders stay as "Deleted account"),
/// and every session ends. Accounts with open deals can't be deleted: suspend them
/// instead, or wait until the deals are finished or closed.
#[utoipa::path(
    delete,
    path = "/api/v1/platform/users/{id}",
    operation_id = "platform_delete_user",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)")),
    request_body = PlatformDeleteUserRequest,
    responses(
        (status = 204, description = "Deleted"),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand or creator (admins are 404), or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`active_deals`: open deals; their number is in `active_deals`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` missing, too short or too long", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many owner actions (60 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_person(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Json(body): Json<PlatformDeleteUserRequest>,
) -> Result<StatusCode, AppError> {
    let id = path_id(&id)?;
    limit(&state, &rate_limit::PLATFORM_PEOPLE_ACTIONS).await?;
    let reason = parse_delete_reason(body.reason.as_deref())?;
    accounts::delete_by_owner(&state, id, &reason).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- messages

/// The owner's messages to the person, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/platform/users/{id}/messages",
    operation_id = "platform_person_messages",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)"), PersonPageQuery),
    responses(
        (status = 200, description = "One page of messages", body = Page<PlatformOwnerMessage>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `page` or `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_messages(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Query(query): Query<PersonPageQuery>,
) -> Result<Json<Page<PlatformOwnerMessage>>, AppError> {
    let id = path_id(&id)?;
    let page = page_of(&query)?;
    load_person(&state, id).await?;
    let total = repo::owner_messages::count_for_user(&state.db, id).await?;
    let items = if total > page.offset() {
        repo::owner_messages::list_for_user(&state.db, id, page.limit(), page.offset())
            .await?
            .into_iter()
            .map(PlatformOwnerMessage::try_from)
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

/// `{kind, subject, body}`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformMessageRequest {
    /// `info`, `warning` or `final_warning`.
    #[serde(default)]
    #[schema(required = true, value_type = domain::owner::OwnerMessageKind, example = "warning")]
    pub kind: Option<String>,
    /// 3-120 characters, single line.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 120, example = "About your recent reviews")]
    pub subject: Option<String>,
    /// 10-5000 characters of plain text; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 10, max_length = 5000)]
    pub body: Option<String>,
}

/// Send the person a message from the owner.
///
/// Stored first (a record for later, e.g. before a suspension), shown to them in the
/// app as a `platform_message` notification, and emailed with a short English + Roman
/// Urdu frame when they have a verified email. The response says whether the email was
/// delivered (`delivered`, or `error`).
#[utoipa::path(
    post,
    path = "/api/v1/platform/users/{id}/messages",
    operation_id = "platform_send_message",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id (a brand or creator)")),
    request_body = PlatformMessageRequest,
    responses(
        (status = 201, description = "Stored (and emailed when possible)", body = PlatformOwnerMessage),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such live brand or creator, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `kind`, `subject` or `body`; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many messages (30 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn send_message(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Json(body): Json<PlatformMessageRequest>,
) -> Result<(StatusCode, Json<PlatformOwnerMessage>), AppError> {
    let id = path_id(&id)?;
    limit(&state, &rate_limit::PLATFORM_MESSAGES).await?;
    let message = OwnerMessageInput {
        kind: body.kind,
        subject: body.subject,
        body: body.body,
    }
    .validate()?;
    let person = load_live_person(&state, id).await?;
    let row = messages::send(&state, &person, &message).await?;
    Ok((StatusCode::CREATED, Json(row.try_into()?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors_round_trip_and_reject_junk() {
        let at = OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap();
        let raw = cursor(at, "deal:0193b0c4-aaaa-7000-8000-000000000000:accepted").unwrap();
        let (back, key) = parse_cursor(&raw).unwrap();
        assert_eq!(back, at);
        assert_eq!(key, "deal:0193b0c4-aaaa-7000-8000-000000000000:accepted");
        assert!(parse_cursor("2026-12-01T00:00:00Z").is_none());
        assert!(parse_cursor("yesterday|account:signed_up").is_none());
        assert!(parse_cursor("2026-12-01T00:00:00Z|bad key'").is_none());
        assert!(parse_cursor("2026-12-01T00:00:00Z|").is_none());
    }
}
