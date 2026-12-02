//! `/api/v1/deals/*` (SPEC §4, §9): sending offers, the caller's deals, the participant
//! actions (offer replies, delivery, payment, disputes), reviews and the deal chat.
//!
//! Authorization: brands and creators only (`DealParty`, 403 `forbidden` for admins);
//! every deal query filters by the caller as the deal's brand or creator, so anyone
//! else gets 404.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain::ValidationErrors;
use domain::deal::{self, DealAction, DealStatus, DealTab, PaysOnTime};
use domain::offer::{Compensation, DeliverableInput, DeliverableKind, OfferInput};
use domain::pagination::{PageRequest, parse_bounded};
use domain::review::ReviewInput;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{DealParty, VerifiedBrand};
use crate::deals::view::{Deal, DealSummary, Message, Review};
use crate::deals::{self, ActionInput};
use crate::error::{AppError, Problem};
use crate::extract::{Json, Query};
use crate::pagination::Page;
use crate::rate_limit;
use crate::repo;
use crate::repo::messages::After;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_offer, list_deals))
        .routes(routes!(deal_counts))
        .routes(routes!(get_deal))
        .routes(routes!(accept))
        .routes(routes!(decline))
        .routes(routes!(withdraw))
        .routes(routes!(cancel))
        .routes(routes!(submit))
        .routes(routes!(request_revision))
        .routes(routes!(approve))
        .routes(routes!(mark_paid))
        .routes(routes!(confirm_payment))
        .routes(routes!(dispute))
        .routes(routes!(create_review))
        .routes(routes!(list_messages, post_message))
}

/// A path id that is not a UUID can't name one of the caller's deals.
fn deal_id(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|_| AppError::NotFound)
}

// ---------------------------------------------------------------- POST /deals

/// One deliverable of an offer.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DeliverableRequest {
    #[serde(default)]
    #[schema(required = true, value_type = DeliverableKind)]
    pub kind: Option<String>,
    /// 1-10.
    #[serde(default)]
    #[schema(required = true, value_type = i64, minimum = 1, maximum = 10, example = 1)]
    pub count: Option<i64>,
    /// Up to 200 characters.
    #[serde(default)]
    #[schema(max_length = 200)]
    pub notes: Option<String>,
}

/// An offer to a creator. Every field is validated together (422 lists all problems,
/// with names like `deliverables[0].count`).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = OfferInput)]
pub struct OfferRequest {
    /// The creator's Instagram username (a leading `@` is fine).
    #[serde(default)]
    #[schema(required = true, value_type = String, example = "ayesha.threads")]
    pub creator_username: Option<String>,
    /// 3-120 characters.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 120, example = "Winter lawn launch")]
    pub title: Option<String>,
    /// 1-4000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 4000)]
    pub brief: Option<String>,
    /// 1-10 items.
    #[serde(default)]
    #[schema(required = true, value_type = Vec<DeliverableRequest>, min_items = 1, max_items = 10)]
    pub deliverables: Option<Vec<DeliverableRequest>>,
    #[serde(default)]
    #[schema(required = true, value_type = Compensation)]
    pub compensation: Option<String>,
    /// Integer paisa, 1 to 10,000,000 (Rs 100,000): required for `paid` and
    /// `paid_plus_product`, must be absent/`null` for `barter`.
    #[serde(default)]
    #[schema(minimum = 1, maximum = 10_000_000, example = 2_500_000)]
    pub amount_paisa: Option<i64>,
    /// Up to 500 characters: required for `barter` and `paid_plus_product`, not allowed
    /// for `paid`.
    #[serde(default)]
    #[schema(max_length = 500)]
    pub product_details: Option<String>,
    /// `YYYY-MM-DD`, from tomorrow (Asia/Karachi) up to 180 days ahead.
    #[serde(default)]
    #[schema(required = true, value_type = String, format = Date, example = "2026-12-20")]
    pub deadline: Option<String>,
    /// `YYYY-MM-DD`, on or after `deadline` and at most 90 days after it.
    #[serde(default)]
    #[schema(required = true, value_type = String, format = Date, example = "2026-12-30")]
    pub payment_due: Option<String>,
}

impl From<OfferRequest> for OfferInput {
    fn from(body: OfferRequest) -> Self {
        Self {
            creator_username: body.creator_username,
            title: body.title,
            brief: body.brief,
            deliverables: body.deliverables.map(|items| {
                items
                    .into_iter()
                    .map(|item| DeliverableInput {
                        kind: item.kind,
                        count: item.count,
                        notes: item.notes,
                    })
                    .collect()
            }),
            compensation: body.compensation,
            amount_paisa: body.amount_paisa,
            product_details: body.product_details,
            deadline: body.deadline,
            payment_due: body.payment_due,
        }
    }
}

/// Send an offer to a creator (verified brands).
///
/// Takes 1 Spark (refunded if the offer is declined, withdrawn or expires; kept once
/// accepted). The offer expires 72 hours after it is sent. The creator gets a
/// notification, and an email if their email is verified. Only one open offer per
/// creator at a time.
#[utoipa::path(
    post,
    path = "/api/v1/deals",
    tag = "deals",
    security(("session" = [])),
    request_body = OfferRequest,
    responses(
        (status = 201, description = "Offer sent", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 402, description = "`insufficient_sparks`: the wallet is empty (nothing was created)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `email_unverified`, `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No active, onboarded creator with that username", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`duplicate_open_offer`: an offer to this creator is still open", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (see `errors`), `invalid_body`, or `creator_paid_only` (barter to a paid-only creator)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many offers (20/hour per brand)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_offer(
    State(state): State<AppState>,
    VerifiedBrand(brand): VerifiedBrand,
    Json(body): Json<OfferRequest>,
) -> Result<(StatusCode, Json<Deal>), AppError> {
    let offer = OfferInput::from(body).validate(deals::karachi_today())?;
    state
        .rate_limiter
        .enforce(&rate_limit::OFFER_BRAND, &brand.id.to_string())
        .await?;
    let id = deals::create_offer(&state, &brand, &offer).await?;
    let deal = deals::load_view(&state.db, id, &brand).await?;
    Ok((StatusCode::CREATED, Json(deal)))
}

// ---------------------------------------------------------------- GET /deals

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DealsQuery {
    /// Only these statuses, comma-separated (e.g. `accepted,submitted`). Default: all.
    #[param(example = "offered")]
    pub status: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Parses `a,b,c` into status names (all known).
pub(crate) fn parse_statuses(raw: Option<&str>) -> Result<Vec<String>, String> {
    let mut statuses = Vec::new();
    for part in raw.unwrap_or_default().split(',') {
        let part = part.trim().to_ascii_lowercase();
        if part.is_empty() {
            continue;
        }
        let status = DealStatus::parse(&part).ok_or_else(|| {
            format!(
                "Unknown status `{part}`. Use: {}.",
                DealStatus::ALL.map(DealStatus::as_str).join(", ")
            )
        })?;
        if !statuses.iter().any(|s| s == status.as_str()) {
            statuses.push(status.as_str().to_owned());
        }
    }
    Ok(statuses)
}

/// The caller's deals.
///
/// Brands see the deals they sent, creators the deals sent to them, newest activity
/// (status change or chat message) first.
#[utoipa::path(
    get,
    path = "/api/v1/deals",
    tag = "deals",
    security(("session" = [])),
    params(DealsQuery),
    responses(
        (status = 200, description = "One page of deals", body = Page<DealSummary>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Unknown `status`, or invalid `page` / `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_deals(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Query(query): Query<DealsQuery>,
) -> Result<Json<Page<DealSummary>>, AppError> {
    let mut errors = ValidationErrors::new();
    let statuses = parse_statuses(query.status.as_deref())
        .map_err(|message| errors.push("status", message))
        .unwrap_or_default();
    let page = PageRequest::parse(query.page.as_deref(), query.per_page.as_deref())
        .map_err(|e| errors.merge(e))
        .unwrap_or_default();
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let total = repo::deals::count_for_party(&state.db, user.id, &statuses).await?;
    let rows = if total > page.offset() {
        repo::deals::list_for_party(&state.db, user.id, &statuses, page.limit(), page.offset())
            .await?
    } else {
        Vec::new()
    };
    let brand_ids: Vec<Uuid> = rows.iter().map(|row| row.brand_id).collect();
    let pays_on_time = deals::pays_on_time_for(&state.db, &brand_ids).await?;
    let new = PaysOnTime::from_counts(0, 0);
    let now = OffsetDateTime::now_utc();
    let items = rows
        .into_iter()
        .map(|row| {
            let score = pays_on_time.get(&row.brand_id).copied().unwrap_or(new);
            DealSummary::build(row, user.id, score, now)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Page::new(items, page, total)))
}

// ---------------------------------------------------------------- GET /deals/counts

/// How many of the caller's deals each list tab holds.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct DealCounts {
    /// `offered`.
    pub offers: i64,
    /// `accepted`, `submitted`, `approved`, `paid` and `disputed`.
    pub active: i64,
    /// `completed`, `declined`, `withdrawn`, `expired` and `cancelled`.
    pub closed: i64,
}

/// Deal counts per list tab (offers, active, closed) for the caller.
///
/// Use the same groups with `GET /deals?status=…` to list each tab.
#[utoipa::path(
    get,
    path = "/api/v1/deals/counts",
    tag = "deals",
    security(("session" = [])),
    responses(
        (status = 200, description = "Counts per tab", body = DealCounts),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn deal_counts(
    State(state): State<AppState>,
    DealParty(user): DealParty,
) -> Result<Json<DealCounts>, AppError> {
    let counts = repo::deals::tab_counts(
        &state.db,
        user.id,
        &DealTab::Offers.statuses(),
        &DealTab::Active.statuses(),
        &DealTab::Closed.statuses(),
    )
    .await?;
    Ok(Json(DealCounts {
        offers: counts.offers,
        active: counts.active,
        closed: counts.closed,
    }))
}

// ---------------------------------------------------------------- GET /deals/{id}

/// One of the caller's deals, with what they can do next.
#[utoipa::path(
    get,
    path = "/api/v1/deals/{id}",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The deal", body = Deal),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such deal, or the caller is not its brand or creator", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_deal(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Deal>, AppError> {
    let id = deal_id(&id)?;
    Ok(Json(deals::load_view(&state.db, id, &user).await?))
}

// ---------------------------------------------------------------- actions

/// Runs `action` for the caller and returns the updated deal.
async fn act(
    state: &AppState,
    user: &crate::auth::AuthUser,
    id: &str,
    action: DealAction,
    input: ActionInput,
) -> Result<Json<Deal>, AppError> {
    let id = deal_id(id)?;
    deals::perform(state, user, id, action, input).await?;
    Ok(Json(deals::load_view(&state.db, id, user).await?))
}

/// `{reason?}` (decline).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DeclineRequest {
    /// Optional note to the brand, up to 500 characters.
    #[serde(default)]
    #[schema(max_length = 500, example = "Fully booked this month, sorry!")]
    pub reason: Option<String>,
}

/// `{reason}` (cancel).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CancelRequest {
    /// Why the brand cancels, 1-500 characters (shown to the creator).
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 500, example = "The campaign was postponed.")]
    pub reason: Option<String>,
}

/// Accept an offer (creator). The deal room and its chat open; the brand's Spark stays
/// spent; the brand is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/accept",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The accepted deal", body = Deal),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not an open offer (or past its expiry), or the caller is the brand", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn accept(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Deal>, AppError> {
    act(
        &state,
        &user,
        &id,
        DealAction::Accept,
        ActionInput::default(),
    )
    .await
}

/// Decline an offer (creator), with an optional note. The brand's Spark is refunded;
/// the brand is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/decline",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = DeclineRequest,
    responses(
        (status = 200, description = "The declined deal", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not an open offer (or past its expiry), or the caller is the brand", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn decline(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<DeclineRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        reason: body.reason,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::Decline, input).await
}

/// Withdraw an open offer (brand). The Spark is refunded; the creator is notified.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/withdraw",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The withdrawn deal", body = Deal),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not an open offer (or past its expiry), or the caller is the creator", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn withdraw(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Deal>, AppError> {
    act(
        &state,
        &user,
        &id,
        DealAction::Withdraw,
        ActionInput::default(),
    )
    .await
}

/// Cancel an accepted deal (brand), with a reason. No refund: the Spark was spent when
/// the offer was accepted. The chat becomes read-only; the creator is notified.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/cancel",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = CancelRequest,
    responses(
        (status = 200, description = "The cancelled deal", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `accepted`, or the caller is the creator", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` missing or too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn cancel(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<CancelRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        reason: body.reason,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::Cancel, input).await
}

// ---------------------------------------------------------------- delivery and payment

/// `{post_url}` (submit).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SubmitRequest {
    /// The Instagram post or reel permalink (`https://www.instagram.com/p/…` or
    /// `/reel/…`; tracking parameters are dropped). Up to 500 characters.
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 500, example = "https://www.instagram.com/reel/C0deAbc123x/")]
    pub post_url: Option<String>,
}

/// `{note}` (request-revision).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct RevisionRequest {
    /// What to change, 1-1000 characters; line breaks are kept (shown to the creator).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 1, max_length = 1000, example = "Please show the fabric label in the first 3 seconds.")]
    pub note: Option<String>,
}

/// `{reference?}` (mark-paid).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct MarkPaidRequest {
    /// Optional transfer reference (bank, JazzCash or Easypaisa transaction id; a
    /// courier tracking number for barter), up to 200 characters on one line.
    #[serde(default)]
    #[schema(max_length = 200, example = "JazzCash TXN 0123456789")]
    pub reference: Option<String>,
}

/// `{reason}` (dispute).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DisputeRequest {
    /// What went wrong, 1-1000 characters; line breaks are kept (shown to the other side
    /// and to the admins).
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 1, max_length = 1000, example = "The post was deleted two days after it went up.")]
    pub reason: Option<String>,
}

/// Submit the deliverable (creator): the link to the Instagram post or reel.
///
/// The post is verified on the creator's connected Instagram account (it must be one of
/// their recent posts) and its metrics are recorded. A new submission after a revision
/// request clears `revision_note`. The brand is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/submit",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = SubmitRequest,
    responses(
        (status = 200, description = "The submitted deal (with `post_url`, `post_verified` and `post_metrics`)", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `accepted`, or the caller is the brand", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (`post_url` missing or not an Instagram post/reel link) or `post_not_verified` (not one of the creator's recent public posts)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many submissions (10 per 10 minutes per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "`provider_unavailable` (Instagram did not answer; nothing changed) or session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn submit(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<SubmitRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        post_url: body.post_url,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::Submit, input).await
}

/// Ask for changes to the submitted post (brand), with a note.
///
/// The deal goes back to `accepted` with `revision_note` set until the creator submits
/// again. The creator is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/request-revision",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = RevisionRequest,
    responses(
        (status = 200, description = "The deal, back to `accepted` with `revision_note`", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `submitted`, or the caller is the creator", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`note` missing or too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn request_revision(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<RevisionRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        note: body.note,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::RequestRevision, input).await
}

/// Approve the submitted post (brand). Payment (or the product, for barter) is now due
/// by `payment_due`; the creator is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/approve",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The approved deal", body = Deal),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `submitted`, or the caller is the creator", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn approve(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Deal>, AppError> {
    act(
        &state,
        &user,
        &id,
        DealAction::Approve,
        ActionInput::default(),
    )
    .await
}

/// Mark the deal as paid (brand), with an optional reference. For barter deals this
/// means "product delivered". The creator is notified and emailed, and confirms.
///
/// Counts towards the brand's pays-on-time score (on time when marked by
/// `payment_due`, Asia/Karachi).
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/mark-paid",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = MarkPaidRequest,
    responses(
        (status = 200, description = "The paid deal", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `approved`, or the caller is the creator", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json` (send `{}` without a reference)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reference` too long or not one line", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn mark_paid(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<MarkPaidRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        reference: body.reference,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::MarkPaid, input).await
}

/// Confirm the payment (or product) arrived (creator). The deal is completed: the chat
/// becomes read-only, both sides are notified and emailed, and reviews open.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/confirm-payment",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 200, description = "The completed deal", body = Deal),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not `paid`, or the caller is the brand", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn confirm_payment(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Deal>, AppError> {
    act(
        &state,
        &user,
        &id,
        DealAction::ConfirmPayment,
        ActionInput::default(),
    )
    .await
}

/// Open a dispute (either side, from `accepted`, `submitted`, `approved` or `paid`),
/// with a reason. The chat becomes read-only and an admin resolves the deal; the other
/// side is notified.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/dispute",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = DisputeRequest,
    responses(
        (status = 200, description = "The disputed deal (with `dispute_reason` and `disputed_at`)", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not in progress (`accepted` to `paid`)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`reason` missing or too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn dispute(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<DisputeRequest>,
) -> Result<Json<Deal>, AppError> {
    let input = ActionInput {
        reason: body.reason,
        ..ActionInput::default()
    };
    act(&state, &user, &id, DealAction::Dispute, input).await
}

// ---------------------------------------------------------------- reviews

/// `{rating, comment?}`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ReviewRequest {
    /// 1-5 stars.
    #[serde(default)]
    #[schema(required = true, value_type = i64, minimum = 1, maximum = 5, example = 5)]
    pub rating: Option<i64>,
    /// Optional, up to 500 characters; line breaks are kept.
    #[serde(default)]
    #[schema(
        max_length = 500,
        example = "Clear brief and paid on time. Would work with them again!"
    )]
    pub comment: Option<String>,
}

/// Review the other side of a completed deal (once per side).
///
/// The review shows on the deal and on the reviewee's profile and rating. The reviewee
/// is notified and emailed.
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/review",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = ReviewRequest,
    responses(
        (status = 201, description = "Review saved", body = Review),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state` (the deal is not `completed`) or `already_reviewed`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`rating` missing or not 1-5, or `comment` too long", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_review(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<ReviewRequest>,
) -> Result<(StatusCode, Json<Review>), AppError> {
    let id = deal_id(&id)?;
    let review = ReviewInput {
        rating: body.rating,
        comment: body.comment,
    }
    .validate()?;
    let review = deals::review(&state, &user, id, &review).await?;
    Ok((StatusCode::CREATED, Json(review)))
}

// ---------------------------------------------------------------- chat

/// Default and largest page of messages.
pub const DEFAULT_MESSAGES: u32 = 50;
pub const MAX_MESSAGES: u32 = 100;

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MessagesQuery {
    /// Only messages after this one: a message id, or an RFC 3339 time. Default: from
    /// the first message. Poll with the last id you have.
    #[param(example = "019ad3c2-7b1e-7c4d-9f00-5b2f0c1d2e3f")]
    pub after: Option<String>,
    /// At most this many (default 50, at most 100).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 100)]
    pub limit: Option<String>,
}

/// Messages in order, oldest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MessagePage {
    pub items: Vec<Message>,
    /// More messages exist after the last item: ask again with `after` = its id.
    pub has_more: bool,
}

fn parse_after(raw: Option<&str>) -> Result<After, String> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(After::Start);
    };
    if let Ok(id) = Uuid::parse_str(raw) {
        return Ok(After::Id(id));
    }
    OffsetDateTime::parse(raw, &Rfc3339)
        .map(After::Time)
        .map_err(|_| "Use a message id or an RFC 3339 time.".to_owned())
}

/// The deal's chat messages (participants).
///
/// Oldest first, after the `after` cursor. The deal room polls this with the last
/// message id it has.
#[utoipa::path(
    get,
    path = "/api/v1/deals/{id}/messages",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id"), MessagesQuery),
    responses(
        (status = 200, description = "Messages after the cursor", body = MessagePage),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid `after` or `limit`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_messages(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Query(query): Query<MessagesQuery>,
) -> Result<Json<MessagePage>, AppError> {
    let id = deal_id(&id)?;
    let mut errors = ValidationErrors::new();
    let after = parse_after(query.after.as_deref())
        .map_err(|message| errors.push("after", message))
        .unwrap_or(After::Start);
    let limit = parse_bounded(query.limit.as_deref(), 1, MAX_MESSAGES)
        .map_err(|message| errors.push("limit", message))
        .ok()
        .flatten()
        .unwrap_or(DEFAULT_MESSAGES);
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let deal = repo::deals::find_for_party(&state.db, id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let mut rows = repo::messages::list(&state.db, deal.id, after, i64::from(limit) + 1).await?;
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let has_more = rows.len() > limit;
    rows.truncate(limit);
    Ok(Json(MessagePage {
        items: rows
            .into_iter()
            .map(|row| Message::build(row, deal.brand_id))
            .collect(),
        has_more,
    }))
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct MessageRequest {
    /// 1-2000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 1, max_length = 2000, example = "Salam! Kab tak post ho jaye gi?")]
    pub body: Option<String>,
}

/// Post a chat message (participants).
///
/// The chat is open from `accepted` onwards and read-only once the deal is completed,
/// cancelled or disputed. The other side gets a `new_message` notification (one unread
/// per deal, updated by later messages).
#[utoipa::path(
    post,
    path = "/api/v1/deals/{id}/messages",
    tag = "deals",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    request_body = MessageRequest,
    responses(
        (status = 201, description = "Message posted", body = Message),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the chat is not open yet, or read-only", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Empty or too long `body`, or control characters", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many messages (30/minute per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn post_message(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
    Json(body): Json<MessageRequest>,
) -> Result<(StatusCode, Json<Message>), AppError> {
    let id = deal_id(&id)?;
    let text =
        deal::parse_message_body(body.body.as_deref().unwrap_or_default()).map_err(|message| {
            let mut errors = ValidationErrors::new();
            errors.push("body", message);
            AppError::from(errors)
        })?;
    state
        .rate_limiter
        .enforce(&rate_limit::CHAT_USER, &user.id.to_string())
        .await?;
    let message = deals::post_message(&state, &user, id, &text).await?;
    Ok((StatusCode::CREATED, Json(message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_filters() {
        assert_eq!(parse_statuses(None), Ok(vec![]));
        assert_eq!(parse_statuses(Some(" ")), Ok(vec![]));
        assert_eq!(
            parse_statuses(Some("Accepted, submitted,,accepted")),
            Ok(vec!["accepted".to_owned(), "submitted".to_owned()])
        );
        assert!(parse_statuses(Some("offered,nope")).is_err());
    }

    #[test]
    fn message_cursors() {
        assert_eq!(parse_after(None), Ok(After::Start));
        assert_eq!(parse_after(Some("")), Ok(After::Start));
        let id = Uuid::now_v7();
        assert_eq!(parse_after(Some(&id.to_string())), Ok(After::Id(id)));
        assert!(matches!(
            parse_after(Some("2026-12-02T10:00:00Z")),
            Ok(After::Time(_))
        ));
        assert!(parse_after(Some("yesterday")).is_err());
    }
}
