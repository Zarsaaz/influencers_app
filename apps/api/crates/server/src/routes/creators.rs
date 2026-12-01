//! `GET /api/v1/creators/{username}`: the public creator profile / media kit (SPEC §9).

use axum::extract::{Path, State};
use domain::Role;
use domain::realness::Realness;
use integrations::instagram::is_valid_username;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::MaybeAuthUser;
use crate::error::{AppError, Problem};
use crate::extract::Json;
use crate::repo;
use crate::repo::creators::MediaRow;
use crate::state::AppState;

/// Posts shown on profiles and the dashboard.
pub const RECENT_MEDIA_LIMIT: i64 = 12;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_creator))
}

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
    #[schema(example = "https://www.instagram.com/p/C0deAbc123x/")]
    pub permalink: String,
    /// Still image (video thumbnail or the image itself); may be `null`.
    #[schema(required = true)]
    pub thumbnail_url: Option<String>,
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
            permalink: row.permalink,
            thumbnail_url: row.thumbnail_url,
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
    }))
}
