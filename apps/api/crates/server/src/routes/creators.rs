//! Creators (SPEC §9): `GET /api/v1/creators` (discovery for brands) and
//! `GET /api/v1/creators/{username}` (the public profile / media kit).

use axum::extract::{Path, State};
use domain::Role;
use domain::discovery::{CreatorSearch, CreatorSort};
use domain::realness::{Band, Realness, ReasonKey, Tone};
use domain::review::Rating;
use integrations::instagram::is_valid_username;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::{BrandUser, MaybeAuthUser};
use crate::error::{AppError, Forbidden, Problem};
use crate::extract::{Json, Query};
use crate::pagination::Page;
use crate::repo;
use crate::repo::creators::{CreatorCardRow, MediaRow};
use crate::repo::passes::PassKind;
use crate::state::AppState;

/// Posts shown on profiles and the dashboard.
pub const RECENT_MEDIA_LIMIT: i64 = 12;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_creators))
        .routes(routes!(get_creator))
}

// ---------------------------------------------------------------- GET /creators

/// Discovery sort order (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum CreatorSortParam {
    /// Real-ness, highest first (default). An active Creator Pass adds 10 to the sort
    /// key only, never to the shown score.
    Realness,
    /// Followers, most first.
    Followers,
    /// Engagement rate, highest first.
    Er,
    /// Most recently onboarded first.
    Newest,
}

/// Discovery filters. Every value is validated (422 `validation_failed` with field
/// errors); blank values count as missing.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DiscoverQuery {
    /// Niche key from `GET /options`.
    #[param(example = "fashion")]
    pub niche: Option<String>,
    /// City key from `GET /options`.
    #[param(example = "lahore")]
    pub city: Option<String>,
    #[param(value_type = Option<i32>, minimum = 0, example = 5000)]
    pub min_followers: Option<String>,
    /// At least `min_followers`.
    #[param(value_type = Option<i32>, minimum = 0, example = 50000)]
    pub max_followers: Option<String>,
    /// Minimum engagement rate in percent. Needs an active Brand Pass (else 403
    /// `pass_required`).
    #[param(value_type = Option<f64>, minimum = 0, maximum = 100, example = 3.5)]
    pub min_er: Option<String>,
    /// Minimum Real-ness score. Needs an active Brand Pass (else 403 `pass_required`).
    #[param(value_type = Option<i32>, minimum = 0, maximum = 100, example = 70)]
    pub min_realness: Option<String>,
    /// `true`: only creators who take paid offers only; `false`: only creators open to
    /// barter.
    #[param(value_type = Option<bool>)]
    pub paid_only: Option<String>,
    /// Part of the username or display name (case-insensitive; a leading `@` is
    /// ignored).
    #[param(max_length = 100, example = "sana")]
    pub q: Option<String>,
    /// Defaults to `realness`. Ties are broken by account, so paging is stable.
    #[param(value_type = Option<CreatorSortParam>, inline)]
    pub sort: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

/// A post thumbnail on a card.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CardThumbnail {
    /// Instagram's media id (stable; use it as a key).
    #[schema(example = "17841400000000001")]
    pub id: String,
    pub thumbnail_url: String,
}

/// One Real-ness reason on a card.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CardReason {
    pub key: ReasonKey,
    /// English sentence; translate by `key`.
    pub text: String,
    pub tone: Tone,
    /// The number the reason is about (as in the full Real-ness breakdown), for
    /// translated templates; `null` when there is none.
    #[schema(required = true)]
    pub value: Option<f64>,
}

/// A creator in discovery results.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorCard {
    /// The creator's user id (e.g. `POST /reports {target_user_id}`).
    pub id: Uuid,
    #[schema(example = "sana.styles")]
    pub username: String,
    #[schema(example = "Sana Khan")]
    pub display_name: String,
    /// Niche key from `GET /options`.
    #[schema(example = "fashion")]
    pub niche: String,
    /// City key from `GET /options`.
    #[schema(example = "lahore")]
    pub city: String,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    pub followers_count: i32,
    /// Percentage, e.g. `4.25`.
    #[schema(required = true)]
    pub engagement_rate: Option<f64>,
    /// Real-ness estimate 0-100 (never includes the Creator Pass boost).
    #[schema(required = true)]
    pub realness: Option<i16>,
    #[schema(required = true)]
    pub band: Option<Band>,
    /// Only accepts paid offers.
    pub paid_only: bool,
    pub rates: CreatorRates,
    /// Up to 2 Real-ness reasons, most serious first.
    pub top_reasons: Vec<CardReason>,
    /// Up to 3 newest posts with a thumbnail, newest first.
    pub recent_thumbnails: Vec<CardThumbnail>,
    /// Ranked higher by an active Creator Pass (only with `sort=realness`).
    pub boosted: bool,
    /// Stars from the brands they worked with.
    pub rating: Rating,
}

impl CreatorCard {
    fn from_row(row: CreatorCardRow, boost_applies: bool) -> Self {
        let top_reasons = row
            .top_reasons
            .and_then(|value| {
                serde_json::from_value::<Vec<CardReason>>(value)
                    .map_err(|error| {
                        tracing::warn!(user_id = %row.user_id, %error, "stored realness reasons are unreadable");
                    })
                    .ok()
            })
            .unwrap_or_default();
        let recent_thumbnails = serde_json::from_value::<Vec<CardThumbnail>>(row.recent_thumbnails)
            .map_err(|error| {
                tracing::warn!(user_id = %row.user_id, %error, "card thumbnails are unreadable");
            })
            .unwrap_or_default();
        Self {
            id: row.user_id,
            username: row.username,
            display_name: row.display_name,
            niche: row.niche,
            city: row.city,
            profile_picture_url: row.profile_picture_url,
            followers_count: row.followers_count,
            engagement_rate: row.engagement_rate,
            band: row
                .realness
                .and_then(|score| u8::try_from(score).ok())
                .map(Band::for_score),
            realness: row.realness,
            paid_only: row.paid_only,
            rates: CreatorRates {
                reel_paisa: row.rate_reel_paisa,
                story_paisa: row.rate_story_paisa,
                post_paisa: row.rate_post_paisa,
            },
            top_reasons: top_reasons.into_iter().take(2).collect(),
            recent_thumbnails,
            boosted: boost_applies && row.has_creator_pass,
            rating: Rating::from_totals(row.rating_count, row.rating_sum),
        }
    }
}

/// Find creators (brands only).
///
/// Lists active, onboarded creators matching every given filter. `min_er` and
/// `min_realness` need an active Brand Pass. With `sort=realness` (the default) an
/// active Creator Pass adds 10 to the sort key only (`boosted`).
#[utoipa::path(
    get,
    path = "/api/v1/creators",
    tag = "creators",
    security(("session" = [])),
    params(DiscoverQuery),
    responses(
        (status = 200, description = "One page of creators", body = Page<CreatorCard>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `pass_required` (Brand Pass filter without an active Brand Pass) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_creators(
    State(state): State<AppState>,
    BrandUser(user): BrandUser,
    Query(query): Query<DiscoverQuery>,
) -> Result<Json<Page<CreatorCard>>, AppError> {
    let filter = CreatorSearch {
        niche: query.niche,
        city: query.city,
        min_followers: query.min_followers,
        max_followers: query.max_followers,
        min_er: query.min_er,
        min_realness: query.min_realness,
        paid_only: query.paid_only,
        q: query.q,
        sort: query.sort,
        page: query.page,
        per_page: query.per_page,
    }
    .validate()?;
    if filter.uses_pass_filters()
        && !repo::passes::has_active(&state.db, user.id, PassKind::BrandPass).await?
    {
        return Err(AppError::Forbidden(Forbidden::PassRequired));
    }
    let total = repo::creators::count_discoverable(&state.db, &filter).await?;
    let rows = if total > filter.page.offset() {
        repo::creators::discover(&state.db, &filter).await?
    } else {
        Vec::new()
    };
    let boost_applies = filter.sort == CreatorSort::Realness;
    let items = rows
        .into_iter()
        .map(|row| CreatorCard::from_row(row, boost_applies))
        .collect();
    Ok(Json(Page::new(items, filter.page, total)))
}

// ---------------------------------------------------------------- GET /creators/{username}

/// Instagram media type (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IgMediaType {
    Image,
    Video,
    CarouselAlbum,
}

/// A recent Instagram post.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorMedia {
    /// Instagram's media id (stable; use it as a key).
    #[schema(example = "17841400000000001")]
    pub id: String,
    #[schema(example = "https://www.instagram.com/p/C0deAbc123x/")]
    pub permalink: String,
    /// Still image (video thumbnail or the image itself); may be `null`.
    #[schema(required = true)]
    pub thumbnail_url: Option<String>,
    /// The post caption (alt text); may be `null`.
    #[schema(required = true)]
    pub caption: Option<String>,
    #[schema(value_type = IgMediaType)]
    pub media_type: String,
    pub like_count: i32,
    pub comments_count: i32,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub posted_at: OffsetDateTime,
}

impl From<MediaRow> for CreatorMedia {
    fn from(row: MediaRow) -> Self {
        Self {
            id: row.id,
            permalink: row.permalink,
            thumbnail_url: row.thumbnail_url,
            caption: row.caption,
            media_type: row.media_type,
            like_count: row.like_count,
            comments_count: row.comments_count,
            posted_at: row.posted_at,
        }
    }
}

/// Asking rates in integer paisa (`null` = not offered).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorRates {
    #[schema(required = true, example = 1_500_000)]
    pub reel_paisa: Option<i64>,
    #[schema(required = true)]
    pub story_paisa: Option<i64>,
    #[schema(required = true)]
    pub post_paisa: Option<i64>,
}

/// Public creator profile (media kit).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorProfile {
    /// The creator's user id (e.g. `POST /reports {target_user_id}`).
    pub id: Uuid,
    #[schema(example = "sana.styles")]
    pub username: String,
    #[schema(example = "Sana Khan")]
    pub display_name: String,
    /// Niche key from `GET /options`.
    #[schema(required = true, example = "fashion")]
    pub niche: Option<String>,
    /// City key from `GET /options`.
    #[schema(required = true, example = "lahore")]
    pub city: Option<String>,
    #[schema(required = true)]
    pub bio: Option<String>,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    pub followers_count: i32,
    pub follows_count: i32,
    pub media_count: i32,
    /// Percentage, e.g. `4.25`; `null` until the first sync.
    #[schema(required = true)]
    pub engagement_rate: Option<f64>,
    /// Real-ness estimate 0-100; `null` until the first sync.
    #[schema(required = true)]
    pub realness: Option<i16>,
    /// How the Real-ness estimate was reached.
    #[schema(required = true)]
    pub realness_breakdown: Option<Realness>,
    /// Only accepts paid offers.
    pub paid_only: bool,
    /// Only for signed-in brands; `null` for everyone else.
    #[schema(required = true)]
    pub rates: Option<CreatorRates>,
    /// Up to 12 newest posts.
    pub recent_media: Vec<CreatorMedia>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub member_since: OffsetDateTime,
    /// Stars from the brands they worked with.
    pub rating: Rating,
}

/// Parses a stored breakdown; `None` (logged) if it no longer matches the shape.
pub fn parse_breakdown(user_id: Uuid, value: Option<serde_json::Value>) -> Option<Realness> {
    let value = value?;
    serde_json::from_value(value)
        .map_err(|error| {
            tracing::warn!(user_id = %user_id, %error, "stored realness breakdown is unreadable");
        })
        .ok()
}

/// A creator's public profile.
///
/// Public; `username` is case-insensitive. Suspended, deleted and not-yet-onboarded
/// creators are 404. `rates` are shown only to signed-in brands.
#[utoipa::path(
    get,
    path = "/api/v1/creators/{username}",
    tag = "creators",
    params(("username" = String, Path, description = "Instagram username (case-insensitive)", example = "sana.styles")),
    responses(
        (status = 200, description = "The creator", body = CreatorProfile),
        (status = 404, description = "`not_found`", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_creator(
    State(state): State<AppState>,
    MaybeAuthUser(viewer): MaybeAuthUser,
    Path(username): Path<String>,
) -> Result<Json<CreatorProfile>, AppError> {
    let username = username.trim().trim_start_matches('@');
    if !is_valid_username(username) {
        return Err(AppError::NotFound);
    }
    let row = repo::creators::public_creator(&state.db, username)
        .await?
        .ok_or(AppError::NotFound)?;
    let recent_media = repo::creators::recent_media(&state.db, row.user_id, RECENT_MEDIA_LIMIT)
        .await?
        .into_iter()
        .map(CreatorMedia::from)
        .collect();
    let show_rates = viewer.is_some_and(|viewer| viewer.role == Role::Brand);
    Ok(Json(CreatorProfile {
        id: row.user_id,
        username: row.username,
        display_name: row.display_name,
        niche: row.niche,
        city: row.city,
        bio: row.bio,
        profile_picture_url: row.profile_picture_url,
        followers_count: row.followers_count,
        follows_count: row.follows_count,
        media_count: row.media_count,
        engagement_rate: row.engagement_rate,
        realness: row.realness,
        realness_breakdown: parse_breakdown(row.user_id, row.realness_breakdown),
        paid_only: row.paid_only,
        rates: show_rates.then_some(CreatorRates {
            reel_paisa: row.rate_reel_paisa,
            story_paisa: row.rate_story_paisa,
            post_paisa: row.rate_post_paisa,
        }),
        recent_media,
        member_since: row.member_since,
        rating: Rating::from_totals(row.rating_count, row.rating_sum),
    }))
}
