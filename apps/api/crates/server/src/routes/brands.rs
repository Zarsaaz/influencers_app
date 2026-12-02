//! Brands (SPEC §4 "Pays-on-time", reviews): `GET /api/v1/brands/{id}`, the brand
//! profile signed-in creators and brands see, so a creator can judge an offer by the
//! brand's track record.

use axum::extract::{Path, State};
use domain::deal::PaysOnTime;
use domain::review::Rating;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::DealParty;
use crate::deals;
use crate::error::{AppError, Problem};
use crate::extract::Json;
use crate::repo;
use crate::repo::reviews::ReceivedReview;
use crate::state::AppState;

/// Reviews shown on a brand profile.
pub const RECENT_REVIEWS: i64 = 5;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_brand))
}

/// A review a brand received (the reviewer is not shown).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BrandReview {
    /// 1-5 stars.
    #[schema(minimum = 1, maximum = 5, example = 5)]
    pub rating: i16,
    #[schema(required = true)]
    pub comment: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

impl From<ReceivedReview> for BrandReview {
    fn from(row: ReceivedReview) -> Self {
        Self {
            rating: row.rating,
            comment: row.comment,
            created_at: row.created_at,
        }
    }
}

/// A brand as signed-in creators and brands see it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PublicBrandProfile {
    pub id: Uuid,
    #[schema(example = "Noor Threads")]
    pub brand_name: String,
    /// Admin-verified badge.
    pub verified: bool,
    /// City key from `GET /options`.
    #[schema(required = true, example = "lahore")]
    pub city: Option<String>,
    /// Industry key from `GET /options`.
    #[schema(required = true, example = "fashion")]
    pub industry: Option<String>,
    #[schema(required = true, example = "https://noorthreads.pk")]
    pub website: Option<String>,
    /// Without the leading `@`.
    #[schema(required = true)]
    pub instagram_handle: Option<String>,
    #[schema(required = true)]
    pub about: Option<String>,
    pub pays_on_time: PaysOnTime,
    /// Stars from the creators it worked with.
    pub rating: Rating,
    /// Deals that reached `completed`.
    pub completed_deals: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub member_since: OffsetDateTime,
    /// Up to 5 newest reviews from creators.
    pub recent_reviews: Vec<BrandReview>,
}

/// A brand's profile and track record (signed-in creators and brands).
///
/// Pays-on-time score, rating, completed deals and the latest reviews. Suspended or
/// deleted brands, and ids that are not brands, are 404.
#[utoipa::path(
    get,
    path = "/api/v1/brands/{id}",
    tag = "brands",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Brand user id (`Deal.brand.id`)")),
    responses(
        (status = 200, description = "The brand", body = PublicBrandProfile),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No active brand with this id", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_brand(
    State(state): State<AppState>,
    DealParty(_viewer): DealParty,
    Path(id): Path<String>,
) -> Result<Json<PublicBrandProfile>, AppError> {
    let id = Uuid::parse_str(&id).map_err(|_| AppError::NotFound)?;
    let row = repo::brands::public_brand(&state.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let pays_on_time = deals::pays_on_time(&state.db, row.id).await?;
    let recent_reviews = repo::reviews::recent_received(&state.db, row.id, RECENT_REVIEWS)
        .await?
        .into_iter()
        .map(BrandReview::from)
        .collect();
    Ok(Json(PublicBrandProfile {
        id: row.id,
        brand_name: row.brand_name,
        verified: row.verified_at.is_some(),
        city: row.city,
        industry: row.industry,
        website: row.website,
        instagram_handle: row.instagram_handle,
        about: row.about,
        pays_on_time,
        rating: Rating::from_totals(row.rating_count, row.rating_sum),
        completed_deals: row.completed_deals,
        member_since: row.member_since,
        recent_reviews,
    }))
}
