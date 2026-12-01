//! Read models behind `GET /api/v1/me`: the user, their profile, Instagram account,
//! wallet and active passes. The row types double as the API schemas.

use serde::Serialize;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// Account role (docs only; serialized from the `users.role` text).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum UserRole {
    Creator,
    Brand,
    Admin,
}

/// Account status (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum UserStatus {
    Active,
    Suspended,
}

/// Pass kind (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "snake_case")]
pub enum PassKind {
    BrandPass,
    CreatorPass,
}

/// The signed-in account.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MeUser {
    pub id: Uuid,
    #[schema(value_type = UserRole)]
    pub role: String,
    /// Always set for brands and admins; optional for creators.
    #[schema(required = true, format = "email", example = "team@chai.pk")]
    pub email: Option<String>,
    /// `null` until the email is verified.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub email_verified_at: Option<OffsetDateTime>,
    #[schema(value_type = UserStatus)]
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

pub async fn me_user<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<Option<MeUser>, sqlx::Error> {
    sqlx::query_as!(
        MeUser,
        r#"
        SELECT id, role, email::text AS "email?", email_verified_at, status, created_at
        FROM users
        WHERE id = $1 AND deleted_at IS NULL
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BrandProfile {
    #[schema(example = "Chai Co.")]
    pub brand_name: String,
    #[schema(required = true)]
    pub website: Option<String>,
    /// Without the leading `@`.
    #[schema(required = true)]
    pub instagram_handle: Option<String>,
    #[schema(required = true)]
    pub city: Option<String>,
    #[schema(required = true)]
    pub industry: Option<String>,
    #[schema(required = true)]
    pub about: Option<String>,
    /// Set when an admin has verified the brand (badge in the UI).
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub verified_at: Option<OffsetDateTime>,
}

pub async fn brand_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<BrandProfile>, sqlx::Error> {
    sqlx::query_as!(
        BrandProfile,
        r#"
        SELECT brand_name, website, instagram_handle, city, industry, about, verified_at
        FROM brand_profiles
        WHERE user_id = $1
        "#,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// The signed-in creator's own profile. Rates are integer paisa.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyCreatorProfile {
    pub display_name: String,
    #[schema(required = true)]
    pub niche: Option<String>,
    #[schema(required = true)]
    pub city: Option<String>,
    #[schema(required = true)]
    pub bio: Option<String>,
    #[schema(required = true)]
    pub rate_reel_paisa: Option<i64>,
    #[schema(required = true)]
    pub rate_story_paisa: Option<i64>,
    #[schema(required = true)]
    pub rate_post_paisa: Option<i64>,
    /// Only accepts paid offers (no pure barter).
    pub paid_only: bool,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub onboarded_at: Option<OffsetDateTime>,
    /// Real-ness estimate, 0-100.
    #[schema(required = true)]
    pub realness: Option<i16>,
    /// Percentage, e.g. `4.25`.
    #[schema(required = true)]
    pub engagement_rate: Option<f64>,
}

pub async fn creator_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<MyCreatorProfile>, sqlx::Error> {
    sqlx::query_as!(
        MyCreatorProfile,
        r#"
        SELECT display_name, niche, city, bio, rate_reel_paisa, rate_story_paisa,
               rate_post_paisa, paid_only, onboarded_at, realness,
               engagement_rate::float8 AS "engagement_rate?"
        FROM creator_profiles
        WHERE user_id = $1
        "#,
        user_id,
    )
    .fetch_optional(db)
    .await
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InstagramAccount {
    #[schema(example = "sana.styles")]
    pub username: String,
    #[schema(required = true)]
    pub name: Option<String>,
    /// `BUSINESS`, `MEDIA_CREATOR` or `PERSONAL`.
    pub account_type: String,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    pub followers_count: i32,
    pub follows_count: i32,
    pub media_count: i32,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub last_synced_at: Option<OffsetDateTime>,
    /// Why the last sync failed (e.g. access expired: sign in with Instagram again);
    /// `null` after a successful sync.
    #[schema(required = true)]
    pub sync_error: Option<String>,
}

pub async fn instagram_account<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<InstagramAccount>, sqlx::Error> {
    sqlx::query_as!(
        InstagramAccount,
        r#"
        SELECT username::text AS "username!", name, account_type, profile_picture_url,
               followers_count, follows_count, media_count, last_synced_at, sync_error
        FROM instagram_accounts
        WHERE user_id = $1
        "#,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// Current Sparks balance (`None` if the user has no wallet row).
pub async fn wallet_sparks<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<i32>, sqlx::Error> {
    sqlx::query_scalar!("SELECT sparks FROM wallets WHERE user_id = $1", user_id)
        .fetch_optional(db)
        .await
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Pass {
    pub id: Uuid,
    #[schema(value_type = PassKind)]
    pub kind: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
}

/// Passes that are active right now, soonest-ending first.
pub async fn active_passes<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Vec<Pass>, sqlx::Error> {
    sqlx::query_as!(
        Pass,
        r#"
        SELECT id, kind, starts_at, ends_at
        FROM passes
        WHERE user_id = $1 AND starts_at <= now() AND ends_at > now()
        ORDER BY ends_at
        "#,
        user_id,
    )
    .fetch_all(db)
    .await
}
