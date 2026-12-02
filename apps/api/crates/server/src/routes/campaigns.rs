//! `/api/v1/campaigns/*`, `/api/v1/applications/*` and `GET /api/v1/me/applications`
//! (SPEC §6, §9): brands post campaigns (Brand Pass), creators apply with a pitch
//! (monthly quota), brands shortlist, reject or send the applicant an offer.
//!
//! Authorization: brands and creators only (admins get 403 `forbidden`). Brands see and
//! change only their own campaigns and the applications on them; creators see open
//! campaigns and the ones they applied to. Anything else is 404.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain::Role;
use domain::campaign::{
    ApplicationAction, ApplicationInput, CampaignInput, CampaignPatch, CampaignSearch,
};
use domain::deal::PaysOnTime;
use domain::offer::{Compensation, DeliverableInput, OfferInput};
use domain::pagination::PageRequest;
use domain::patch::Patch;
use serde::Deserialize;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{AuthUser, BrandUser, CreatorUser, DealParty, VerifiedBrand};
use crate::campaigns;
use crate::campaigns::view::{Application, Campaign, MyApplication, MyApplications};
use crate::deals;
use crate::deals::view::Deal;
use crate::error::{AppError, Forbidden, Problem};
use crate::extract::{Json, Query};
use crate::pagination::Page;
use crate::rate_limit;
use crate::repo;
use crate::repo::passes::PassKind;
use crate::routes::deals::{DeliverableRequest, OfferRequest};
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_campaigns, create_campaign))
        .routes(routes!(get_campaign, update_campaign))
        .routes(routes!(list_applications, apply))
        .routes(routes!(get_application))
        .routes(routes!(shortlist))
        .routes(routes!(reject))
        .routes(routes!(offer_from_application))
        .routes(routes!(my_applications))
}

/// A path id that is not a UUID can't name anything the caller may see.
fn path_id(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|_| AppError::NotFound)
}

fn deliverable_inputs(items: Vec<DeliverableRequest>) -> Vec<DeliverableInput> {
    items
        .into_iter()
        .map(|item| DeliverableInput {
            kind: item.kind,
            count: item.count,
            notes: item.notes,
        })
        .collect()
}

// ---------------------------------------------------------------- GET /campaigns

/// Campaign list order (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum CampaignSortParam {
    /// Most recently posted first (default).
    Newest,
    /// Soonest deadline first.
    Deadline,
}

/// Campaign list filters. Every value is validated (422 with field errors); blank
/// values count as missing.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CampaignsQuery {
    /// Niche key from `GET /options`.
    #[param(example = "fashion")]
    pub niche: Option<String>,
    /// City key from `GET /options`; also matches campaigns open to any city.
    #[param(example = "lahore")]
    pub city: Option<String>,
    /// Part of the title or description (or, for creators, the brand name).
    #[param(max_length = 100, example = "shawl")]
    pub q: Option<String>,
    /// Defaults to `newest`.
    #[param(value_type = Option<CampaignSortParam>, inline)]
    pub sort: Option<String>,
    /// Brands only: `open` or `closed` (default: both). Creators always get campaigns
    /// that take applications.
    #[param(value_type = Option<String>, example = "open")]
    pub status: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Campaigns: creators get the ones they can apply to, brands their own.
///
/// **Creators:** open campaigns whose deadline has not passed (Asia/Karachi), from
/// active brands, with `has_applied` / `my_application_status`. A `city` filter also
/// matches campaigns open to any city. `status` is ignored.
///
/// **Brands:** their own campaigns in every status (or `status`), with
/// `applicant_counts`.
#[utoipa::path(
    get,
    path = "/api/v1/campaigns",
    tag = "campaigns",
    security(("session" = [])),
    params(CampaignsQuery),
    responses(
        (status = 200, description = "One page of campaigns", body = Page<Campaign>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_campaigns(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Query(query): Query<CampaignsQuery>,
) -> Result<Json<Page<Campaign>>, AppError> {
    let filter = CampaignSearch {
        niche: query.niche,
        city: query.city,
        q: query.q,
        sort: query.sort,
        status: query.status,
        page: query.page,
        per_page: query.per_page,
    }
    .validate()?;
    let today = deals::karachi_today();
    let owner = user.role == Role::Brand;
    let (total, rows) = if owner {
        let total = repo::campaigns::count_for_brand(&state.db, user.id, &filter).await?;
        let rows = if total > filter.page.offset() {
            repo::campaigns::list_for_brand(&state.db, user.id, &filter).await?
        } else {
            Vec::new()
        };
        (total, rows)
    } else {
        let total = repo::campaigns::count_open(&state.db, today, &filter).await?;
        let rows = if total > filter.page.offset() {
            repo::campaigns::list_open(&state.db, user.id, today, &filter).await?
        } else {
            Vec::new()
        };
        (total, rows)
    };
    let brand_ids: Vec<Uuid> = rows.iter().map(|row| row.brand_id).collect();
    let pays_on_time = deals::pays_on_time_for(&state.db, &brand_ids).await?;
    let new = PaysOnTime::from_counts(0, 0);
    let items = rows
        .into_iter()
        .map(|row| {
            let score = pays_on_time.get(&row.brand_id).copied().unwrap_or(new);
            Campaign::build(row, owner, score, today)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Page::new(items, filter.page, total)))
}

// ---------------------------------------------------------------- POST /campaigns

/// A campaign. Every field is validated together (422 lists all problems).
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = CampaignInput)]
pub struct CampaignRequest {
    /// 3-120 characters.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 3, max_length = 120, example = "Winter shawl styling")]
    pub title: Option<String>,
    /// 1-4000 characters; line breaks are kept. What creators should make, and for
    /// barter / paid + product, the product they get.
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 4000)]
    pub description: Option<String>,
    /// Niche key from `GET /options`.
    #[serde(default)]
    #[schema(required = true, value_type = String, example = "fashion")]
    pub niche: Option<String>,
    /// City key from `GET /options`; absent / `null` / blank = any city.
    #[serde(default)]
    #[schema(example = "lahore")]
    pub city: Option<String>,
    #[serde(default)]
    #[schema(required = true, value_type = Compensation)]
    pub compensation: Option<String>,
    /// Integer paisa per creator, 1 to 10,000,000 (Rs 100,000): required for `paid` and
    /// `paid_plus_product`, must be absent/`null` for `barter`.
    #[serde(default)]
    #[schema(minimum = 1, maximum = 10_000_000, example = 2_000_000)]
    pub budget_per_creator_paisa: Option<i64>,
    /// What creators get, up to 500 characters (line breaks kept): required for
    /// `barter` and `paid_plus_product`, must be absent/`null` for `paid`.
    #[serde(default)]
    #[schema(max_length = 500, example = "One Noor Threads shawl (worth Rs 6,000).")]
    pub product_details: Option<String>,
    /// 1-10 items, like an offer's.
    #[serde(default)]
    #[schema(required = true, value_type = Vec<DeliverableRequest>, min_items = 1, max_items = 10)]
    pub deliverables: Option<Vec<DeliverableRequest>>,
    /// Last day to apply, `YYYY-MM-DD`, from tomorrow (Asia/Karachi) up to 180 days
    /// ahead.
    #[serde(default)]
    #[schema(required = true, value_type = String, format = Date, example = "2026-12-20")]
    pub deadline: Option<String>,
}

impl From<CampaignRequest> for CampaignInput {
    fn from(body: CampaignRequest) -> Self {
        Self {
            title: body.title,
            description: body.description,
            niche: body.niche,
            city: body.city,
            compensation: body.compensation,
            budget_per_creator_paisa: body.budget_per_creator_paisa,
            product_details: body.product_details,
            deliverables: body.deliverables.map(deliverable_inputs),
            deadline: body.deadline,
        }
    }
}

/// Post a campaign (verified brands with an active Brand Pass).
///
/// It opens right away; creators can apply until the deadline (or until the brand
/// closes it). 10 campaigns per day per brand.
#[utoipa::path(
    post,
    path = "/api/v1/campaigns",
    tag = "campaigns",
    security(("session" = [])),
    request_body = CampaignRequest,
    responses(
        (status = 201, description = "Campaign posted", body = Campaign),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `email_unverified`, `pass_required` (no active Brand Pass), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (see `errors`) or `invalid_body`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many campaigns (10/day per brand)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_campaign(
    State(state): State<AppState>,
    VerifiedBrand(brand): VerifiedBrand,
    Json(body): Json<CampaignRequest>,
) -> Result<(StatusCode, Json<Campaign>), AppError> {
    if !repo::passes::has_active(&state.db, brand.id, PassKind::BrandPass).await? {
        return Err(AppError::Forbidden(Forbidden::PassRequired));
    }
    let fields = CampaignInput::from(body).validate(deals::karachi_today())?;
    state
        .rate_limiter
        .enforce(&rate_limit::CAMPAIGN_BRAND, &brand.id.to_string())
        .await?;
    let id = campaigns::create(&state.db, &brand, &fields).await?;
    let campaign = campaigns::load_view(&state.db, id, &brand).await?;
    Ok((StatusCode::CREATED, Json(campaign)))
}

// ---------------------------------------------------------------- GET /campaigns/{id}

/// One campaign.
///
/// Its brand sees it in any status (with `applicant_counts`); a creator while it takes
/// applications, or any time after applying (with `my_application`).
#[utoipa::path(
    get,
    path = "/api/v1/campaigns/{id}",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Campaign id")),
    responses(
        (status = 200, description = "The campaign", body = Campaign),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such campaign, or the caller may not see it", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_campaign(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Campaign>, AppError> {
    let id = path_id(&id)?;
    Ok(Json(campaigns::load_view(&state.db, id, &user).await?))
}

// ---------------------------------------------------------------- PATCH /campaigns/{id}

/// Changes to a campaign: send only what changes. `null` clears `city` (any city),
/// `budget_per_creator_paisa` (barter only) and `product_details` (paid only); the
/// other fields can't be cleared.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CampaignUpdate {
    #[serde(default)]
    #[schema(value_type = Option<String>, min_length = 3, max_length = 120)]
    pub title: Patch<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 4000)]
    pub description: Patch<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "fashion")]
    pub niche: Patch<String>,
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "lahore")]
    pub city: Patch<String>,
    /// Switching to `barter` drops the budget; switching to a paid kind needs one.
    #[serde(default)]
    #[schema(value_type = Option<Compensation>)]
    pub compensation: Patch<String>,
    #[serde(default)]
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 10_000_000)]
    pub budget_per_creator_paisa: Patch<i64>,
    /// Switching to `paid` drops it; `barter` and `paid_plus_product` need it (sent
    /// now or already stored). `null` clears it (paid campaigns only).
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 500)]
    pub product_details: Patch<String>,
    #[serde(default)]
    #[schema(value_type = Option<Vec<DeliverableRequest>>, min_items = 1, max_items = 10)]
    pub deliverables: Patch<Vec<DeliverableRequest>>,
    /// `YYYY-MM-DD`, from tomorrow (Asia/Karachi) up to 180 days ahead.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Date, example = "2026-12-24")]
    pub deadline: Patch<String>,
    /// `closed` stops applications; `open` reopens (needs an active Brand Pass and a
    /// deadline that has not passed).
    #[serde(default)]
    #[schema(value_type = Option<domain::campaign::CampaignStatus>)]
    pub status: Patch<String>,
}

impl From<CampaignUpdate> for CampaignPatch {
    fn from(body: CampaignUpdate) -> Self {
        Self {
            title: body.title,
            description: body.description,
            niche: body.niche,
            city: body.city,
            compensation: body.compensation,
            budget_per_creator_paisa: body.budget_per_creator_paisa,
            product_details: body.product_details,
            deliverables: body.deliverables.map(deliverable_inputs),
            deadline: body.deadline,
            status: body.status,
        }
    }
}

/// Edit, close or reopen one of the caller's campaigns.
///
/// Content can change only while the campaign is open (or in the request that reopens
/// it). Closing is always allowed; reopening needs an active Brand Pass and a deadline
/// that has not passed. Existing applications are kept either way.
#[utoipa::path(
    patch,
    path = "/api/v1/campaigns/{id}",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Campaign id")),
    request_body = CampaignUpdate,
    responses(
        (status = 200, description = "The updated campaign", body = Campaign),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `pass_required` (reopening without an active Brand Pass), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's campaigns", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the campaign is closed (reopen it to edit)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (see `errors`; reopening with a passed deadline reports `deadline`) or `invalid_body`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_campaign(
    State(state): State<AppState>,
    BrandUser(brand): BrandUser,
    Path(id): Path<String>,
    Json(body): Json<CampaignUpdate>,
) -> Result<Json<Campaign>, AppError> {
    let id = path_id(&id)?;
    campaigns::update(
        &state.db,
        &brand,
        id,
        CampaignPatch::from(body),
        deals::karachi_today(),
    )
    .await?;
    Ok(Json(campaigns::load_view(&state.db, id, &brand).await?))
}

// ---------------------------------------------------------------- applications

/// `{pitch}`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ApplicationRequest {
    /// Why the creator is a good fit, 1-500 characters; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, max_length = 500, example = "I style shawls for 12k followers in Lahore.")]
    pub pitch: Option<String>,
}

/// Apply to a campaign (onboarded creators).
///
/// Once per campaign, while it is open and before its deadline. Counts towards the
/// monthly quota: 5 applications per Asia/Karachi calendar month, 30 with an active
/// Creator Pass (see `GET /me/applications`). The brand is notified.
#[utoipa::path(
    post,
    path = "/api/v1/campaigns/{id}/applications",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Campaign id")),
    request_body = ApplicationRequest,
    responses(
        (status = 201, description = "Application sent", body = Application),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator), `onboarding_required`, `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such campaign", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state` (closed or past its deadline) or `already_applied`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (`pitch`) or `invalid_body`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "`quota_exceeded` (this month's applications are used; `detail` gives the limit and the reset date) or `rate_limited` (30/hour per creator)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn apply(
    State(state): State<AppState>,
    CreatorUser(creator): CreatorUser,
    Path(id): Path<String>,
    Json(body): Json<ApplicationRequest>,
) -> Result<(StatusCode, Json<Application>), AppError> {
    let pitch = ApplicationInput { pitch: body.pitch }.validate()?;
    let id = path_id(&id)?;
    state
        .rate_limiter
        .enforce(&rate_limit::APPLICATION_CREATOR, &creator.id.to_string())
        .await?;
    let application_id = campaigns::apply(&state.db, &creator, id, &pitch).await?;
    let application = campaigns::load_application(&state.db, application_id, false).await?;
    Ok((StatusCode::CREATED, Json(application)))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ApplicationsQuery {
    /// Only these statuses, comma-separated (e.g. `pending,shortlisted`). Default: all.
    #[param(example = "pending")]
    pub status: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// Applications to one of the caller's campaigns, newest first, with each applicant's
/// card details.
#[utoipa::path(
    get,
    path = "/api/v1/campaigns/{id}/applications",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Campaign id"), ApplicationsQuery),
    responses(
        (status = 200, description = "One page of applications", body = Page<Application>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not one of the caller's campaigns", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Unknown `status`, or invalid `page` / `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_applications(
    State(state): State<AppState>,
    BrandUser(brand): BrandUser,
    Path(id): Path<String>,
    Query(query): Query<ApplicationsQuery>,
) -> Result<Json<Page<Application>>, AppError> {
    let id = path_id(&id)?;
    let mut errors = domain::ValidationErrors::new();
    let statuses = campaigns::parse_statuses(query.status.as_deref())
        .map_err(|e| errors.merge(e))
        .unwrap_or_default();
    let page = PageRequest::parse(query.page.as_deref(), query.per_page.as_deref())
        .map_err(|e| errors.merge(e))
        .unwrap_or_default();
    if !errors.is_empty() {
        return Err(errors.into());
    }
    if !repo::campaigns::is_owner(&state.db, id, brand.id).await? {
        return Err(AppError::NotFound);
    }
    let total = repo::applications::count_for_campaign(&state.db, id, &statuses).await?;
    let rows = if total > page.offset() {
        repo::applications::list_for_campaign(&state.db, id, &statuses, page.limit(), page.offset())
            .await?
    } else {
        Vec::new()
    };
    let items = rows
        .into_iter()
        .map(|row| Application::build(row, true))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(Page::new(items, page, total)))
}

/// Shortlists or rejects, then returns the application.
async fn decide(
    state: &AppState,
    brand: &AuthUser,
    id: &str,
    action: ApplicationAction,
) -> Result<Json<Application>, AppError> {
    let id = path_id(id)?;
    campaigns::decide(&state.db, brand, id, action).await?;
    Ok(Json(
        campaigns::load_application(&state.db, id, true).await?,
    ))
}

/// One application: to the campaign's brand (with `allowed_actions`) or to the
/// applicant (without them). Anyone else gets 404.
#[utoipa::path(
    get,
    path = "/api/v1/applications/{id}",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Application id")),
    responses(
        (status = 200, description = "The application", body = Application),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such application, or neither the campaign's brand nor the applicant", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_application(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Path(id): Path<String>,
) -> Result<Json<Application>, AppError> {
    let id = path_id(&id)?;
    let owner = user.role == Role::Brand;
    if owner {
        repo::applications::find_for_owner(&state.db, id, user.id)
            .await?
            .ok_or(AppError::NotFound)?;
    }
    let row = repo::applications::find_view(&state.db, id)
        .await?
        .filter(|row| owner || row.creator_id == user.id)
        .ok_or(AppError::NotFound)?;
    Ok(Json(Application::build(row, owner)?))
}

/// Shortlist an application (the campaign's brand). Only `pending` ones; the creator
/// is notified.
#[utoipa::path(
    post,
    path = "/api/v1/applications/{id}/shortlist",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Application id")),
    responses(
        (status = 200, description = "The shortlisted application", body = Application),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not an application to one of the caller's campaigns", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: not pending", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn shortlist(
    State(state): State<AppState>,
    BrandUser(brand): BrandUser,
    Path(id): Path<String>,
) -> Result<Json<Application>, AppError> {
    decide(&state, &brand, &id, ApplicationAction::Shortlist).await
}

/// Reject an application (the campaign's brand). `pending` or `shortlisted` ones; the
/// creator is notified.
#[utoipa::path(
    post,
    path = "/api/v1/applications/{id}/reject",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Application id")),
    responses(
        (status = 200, description = "The rejected application", body = Application),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not an application to one of the caller's campaigns", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: already rejected or turned into an offer", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reject(
    State(state): State<AppState>,
    BrandUser(brand): BrandUser,
    Path(id): Path<String>,
) -> Result<Json<Application>, AppError> {
    decide(&state, &brand, &id, ApplicationAction::Reject).await
}

/// Send the applicant an offer (the campaign's verified brand).
///
/// The body is a normal `OfferInput`; `creator_username` is ignored (the applicant gets
/// the offer). Works exactly like `POST /deals` (1 Spark, the paid-only and
/// one-open-offer rules, 72h expiry, the creator's notification and email) and links
/// the deal to the campaign (`campaign_id`). The application becomes `converted` with
/// `deal_id`; if the offer is refused, nothing changes.
#[utoipa::path(
    post,
    path = "/api/v1/applications/{id}/offer",
    tag = "campaigns",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Application id")),
    request_body = OfferRequest,
    responses(
        (status = 201, description = "Offer sent", body = Deal),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 402, description = "`insufficient_sparks`: the wallet is empty (nothing changed)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `email_unverified`, `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not an application to one of the caller's campaigns, or the creator can't get offers now", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state` (already rejected or turned into an offer) or `duplicate_open_offer`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed` (see `errors`), `invalid_body`, or `creator_paid_only`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many offers (20/hour per brand, shared with `POST /deals`)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn offer_from_application(
    State(state): State<AppState>,
    VerifiedBrand(brand): VerifiedBrand,
    Path(id): Path<String>,
    Json(body): Json<OfferRequest>,
) -> Result<(StatusCode, Json<Deal>), AppError> {
    let id = path_id(&id)?;
    let application = repo::applications::find_for_owner(&state.db, id, brand.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let username = application.creator_username.ok_or(AppError::NotFound)?;
    let offer = OfferInput {
        creator_username: Some(username),
        ..OfferInput::from(body)
    }
    .validate(deals::karachi_today())?;
    state
        .rate_limiter
        .enforce(&rate_limit::OFFER_BRAND, &brand.id.to_string())
        .await?;
    let deal_id = campaigns::convert(&state, &brand, id, &offer).await?;
    let deal = deals::load_view(&state.db, deal_id, &brand).await?;
    Ok((StatusCode::CREATED, Json(deal)))
}

// ---------------------------------------------------------------- GET /me/applications

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MyApplicationsQuery {
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// The caller's campaign applications (creators), newest first, with this month's
/// quota.
///
/// `quota.used` counts applications sent this Asia/Karachi calendar month (any
/// status); `quota.limit` is 5, or 30 with an active Creator Pass; `quota.resets_on` is
/// the first day of next month.
#[utoipa::path(
    get,
    path = "/api/v1/me/applications",
    tag = "campaigns",
    security(("session" = [])),
    params(MyApplicationsQuery),
    responses(
        (status = 200, description = "One page of applications plus the quota", body = MyApplications),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid `page` / `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn my_applications(
    State(state): State<AppState>,
    CreatorUser(creator): CreatorUser,
    Query(query): Query<MyApplicationsQuery>,
) -> Result<Json<MyApplications>, AppError> {
    let page = PageRequest::parse(query.page.as_deref(), query.per_page.as_deref())?;
    let today = deals::karachi_today();
    let quota = campaigns::quota_for(&state.db, creator.id).await?;
    let total = repo::applications::count_for_creator(&state.db, creator.id).await?;
    let rows = if total > page.offset() {
        repo::applications::list_for_creator(&state.db, creator.id, page.limit(), page.offset())
            .await?
    } else {
        Vec::new()
    };
    let items = rows
        .into_iter()
        .map(|row| MyApplication::build(row, today))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(MyApplications {
        items,
        page: page.page,
        per_page: page.per_page,
        total,
        quota,
    }))
}
