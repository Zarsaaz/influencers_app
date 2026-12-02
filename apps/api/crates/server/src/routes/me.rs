//! `/api/v1/me*`: the signed-in account (SPEC §9): `GET /me`, password change, account
//! deletion, brand profile editing, and for creators profile editing, email, Instagram
//! refresh and dashboard stats.

use std::time::Duration;

use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use domain::account::{AccountDeletion, DeletionProof, PasswordChange, parse_email};
use domain::brand::BrandProfilePatch;
use domain::calendar::{karachi_date, karachi_midnight, month_key, recent_month_starts};
use domain::creator::CreatorProfilePatch;
use domain::patch::Patch;
use domain::realness::Realness;
use domain::{EmailTokenPurpose, Role, ValidationErrors};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use tracing::Instrument as _;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::accounts;
use crate::auth::session::{clear_session_cookie, revocation_instant, session_cookie};
use crate::auth::token::OpaqueToken;
use crate::auth::{AuthUser, BrandUser, CreatorUser};
use crate::emails::{self, EmailContext};
use crate::error::{AppError, Conflict, Forbidden, Problem};
use crate::extract::Json;
use crate::instagram;
use crate::rate_limit;
use crate::repo;
use crate::repo::profiles::{BrandProfile, InstagramAccount, MeUser, MyCreatorProfile, Pass};
use crate::routes::auth::issue_email_token;
use crate::routes::creators::{CreatorMedia, RECENT_MEDIA_LIMIT, parse_breakdown};
use crate::state::AppState;

/// A background refresh never runs longer than this.
const REFRESH_TIMEOUT: Duration = Duration::from_mins(1);

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_me, delete_account))
        .routes(routes!(change_password))
        .routes(routes!(update_creator_profile))
        .routes(routes!(update_brand_profile))
        .routes(routes!(add_email))
        .routes(routes!(refresh_instagram))
        .routes(routes!(creator_stats))
        .routes(routes!(earnings))
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct Wallet {
    /// Current Sparks balance (1 Spark = 1 offer).
    #[schema(example = 0)]
    pub sparks: i32,
}

/// Everything the web app needs about the signed-in account.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Me {
    pub user: MeUser,
    /// Set for creators (from Instagram sign-in), otherwise `null`.
    #[schema(required = true)]
    pub creator_profile: Option<MyCreatorProfile>,
    /// Set for brands, otherwise `null`.
    #[schema(required = true)]
    pub brand_profile: Option<BrandProfile>,
    /// The creator's connected Instagram account, otherwise `null`.
    #[schema(required = true)]
    pub instagram: Option<InstagramAccount>,
    pub wallet: Wallet,
    /// Passes active right now.
    pub passes: Vec<Pass>,
    /// `true` for brands and admins; for creators once onboarding is done.
    pub onboarding_complete: bool,
}

/// Loads [`Me`] for `user_id`.
pub async fn load_me(db: &PgPool, user_id: Uuid) -> Result<Me, AppError> {
    let user = repo::profiles::me_user(db, user_id)
        .await?
        .ok_or(AppError::Unauthenticated)?;
    let role: Role = user.role.parse().map_err(anyhow::Error::new)?;
    let (brand_profile, creator_profile, instagram) = match role {
        Role::Brand => (
            repo::profiles::brand_profile(db, user_id).await?,
            None,
            None,
        ),
        Role::Creator => (
            None,
            repo::profiles::creator_profile(db, user_id).await?,
            repo::profiles::instagram_account(db, user_id).await?,
        ),
        Role::Admin => (None, None, None),
    };
    let onboarding_complete = match role {
        Role::Creator => creator_profile
            .as_ref()
            .is_some_and(|profile| profile.onboarded_at.is_some()),
        Role::Brand | Role::Admin => true,
    };
    let sparks = repo::profiles::wallet_sparks(db, user_id)
        .await?
        .unwrap_or(0);
    let passes = repo::profiles::active_passes(db, user_id).await?;
    Ok(Me {
        user,
        creator_profile,
        brand_profile,
        instagram,
        wallet: Wallet { sparks },
        passes,
        onboarding_complete,
    })
}

/// The signed-in account.
#[utoipa::path(
    get,
    path = "/api/v1/me",
    tag = "me",
    security(("session" = [])),
    responses(
        (status = 200, description = "The signed-in account", body = Me),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Me>, AppError> {
    Ok(Json(load_me(&state.db, user.id).await?))
}

// ---------------------------------------------------------------- DELETE /me

/// Proof that the account owner wants it gone: brands send their `password`, creators
/// send `confirm: "DELETE"`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct DeleteAccountRequest {
    /// Brands: the current password.
    #[serde(default)]
    #[schema(format = Password)]
    pub password: Option<String>,
    /// Creators: the word `DELETE`.
    #[serde(default)]
    #[schema(example = "DELETE")]
    pub confirm: Option<String>,
}

/// Delete the account (brands and creators).
///
/// Anonymizes it for good: the email, password and the profile's personal details are
/// removed, and so is all Instagram data (the connected account and its token, recent
/// posts and daily stats). The brand's open campaigns close. Deals, messages, reviews,
/// orders and the Sparks ledger stay for the other party, who sees "Deleted account"
/// (or "Deleted brand"). Every session ends and the cookie is cleared. A later
/// Instagram login with the same account starts a fresh creator account.
///
/// Brands confirm with their `password` (wrong → 422 with a `password` field error,
/// like a password change); creators with `confirm: "DELETE"`. Open deals (offered,
/// accepted, submitted, approved, paid or disputed) → 409 `active_deals`.
#[utoipa::path(
    delete,
    path = "/api/v1/me",
    tag = "me",
    security(("session" = [])),
    request_body = DeleteAccountRequest,
    responses(
        (status = 204, description = "Deleted; signed out everywhere",
            headers(("Set-Cookie" = String, description = "Expires the `dp_session` cookie"))),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`active_deals`: finish or close the open deals first", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Missing or wrong `password` (brands) or `confirm` (creators); see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts (5/hour per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (nothing changed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_account(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DeleteAccountRequest>,
) -> Result<(StatusCode, [(HeaderName, HeaderValue); 1]), AppError> {
    // Admins are removed by another admin, not by themselves.
    if user.role == Role::Admin {
        return Err(AppError::Forbidden(Forbidden::NotAllowed));
    }
    state
        .rate_limiter
        .enforce(&rate_limit::ACCOUNT_DELETE_USER, &user.id.to_string())
        .await?;
    let proof = AccountDeletion {
        password: body.password,
        confirm: body.confirm,
    }
    .validate(user.role)?;
    if let DeletionProof::Password(password) = proof {
        let stored = repo::users::password_hash(&state.db, user.id).await?;
        if !state.passwords.verify(password, stored).await? {
            let mut errors = ValidationErrors::new();
            errors.push("password", "Your password is incorrect.");
            return Err(errors.into());
        }
    }
    accounts::delete_account(&state, &user).await?;
    let cookie = clear_session_cookie(state.config.app_env.secure_cookies());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]))
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    #[serde(default)]
    #[schema(required = true, format = Password)]
    pub current_password: String,
    /// 10-128 characters, not a common password, different from the current one.
    #[serde(default)]
    #[schema(required = true, format = Password, min_length = 10, max_length = 128)]
    pub new_password: String,
}

/// Change the password (brands and admins).
///
/// Ends every session of the account, including this one, and issues a fresh
/// session cookie for this browser. A wrong current password is a 422 with a
/// `current_password` field error.
#[utoipa::path(
    post,
    path = "/api/v1/me/password",
    tag = "me",
    security(("session" = [])),
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed; other sessions ended",
            headers(("Set-Cookie" = String, description = "New `dp_session` session cookie"))),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (creators have no password), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Wrong current password or invalid new password; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts (5/15 min per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (nothing changed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<ChangePasswordRequest>,
) -> Result<(StatusCode, [(HeaderName, HeaderValue); 1]), AppError> {
    if !user.role.uses_password() {
        return Err(AppError::Forbidden(Forbidden::NotAllowed));
    }
    state
        .rate_limiter
        .enforce(&rate_limit::PASSWORD_CHANGE_USER, &user.id.to_string())
        .await?;
    let change = PasswordChange {
        current_password: body.current_password,
        new_password: body.new_password,
    }
    .validate()?;

    let stored = repo::users::password_hash(&state.db, user.id).await?;
    if !state
        .passwords
        .verify(change.current_password, stored)
        .await?
    {
        let mut errors = ValidationErrors::new();
        errors.push("current_password", "Your current password is incorrect.");
        return Err(errors.into());
    }
    let password_hash = state.passwords.hash(change.new_password).await?;

    let mut tx = state.db.begin().await?;
    repo::users::set_password(&mut *tx, user.id, &password_hash, false).await?;
    // Every session from before this instant is refused, also if Redis lost the user's
    // session set; the new session below is created after it, so it stays valid.
    repo::users::revoke_sessions(&mut *tx, user.id, revocation_instant()).await?;
    // Before the commit: if Redis is down, the password stays unchanged (503).
    state.sessions.revoke_all(user.id).await?;
    let session = state.sessions.create(user.id, user.role).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "password changed");

    let cookie = session_cookie(&session, user.role, state.config.app_env.secure_cookies());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]))
}

// ---------------------------------------------------------------- creator profile

/// Fields to change; omitted fields stay as they are. `null` clears `bio` and the
/// rates; `niche` and `city` can't be cleared.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CreatorProfileUpdate {
    /// 1-60 characters; whitespace is collapsed.
    #[serde(default)]
    #[schema(min_length = 1, max_length = 60, example = "Sana Khan")]
    pub display_name: Option<String>,
    /// A niche key from `GET /options`.
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "fashion")]
    pub niche: Patch<String>,
    /// A city key from `GET /options`.
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "lahore")]
    pub city: Patch<String>,
    /// Up to 1000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 1000)]
    pub bio: Patch<String>,
    /// Integer paisa, 1 to 10,000,000 (Rs 100,000).
    #[serde(default)]
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 10_000_000, example = 1_500_000)]
    pub rate_reel_paisa: Patch<i64>,
    #[serde(default)]
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 10_000_000)]
    pub rate_story_paisa: Patch<i64>,
    #[serde(default)]
    #[schema(value_type = Option<i64>, minimum = 1, maximum = 10_000_000)]
    pub rate_post_paisa: Patch<i64>,
    /// Only accept paid offers (no barter).
    #[serde(default)]
    pub paid_only: Option<bool>,
}

/// Edit the creator profile (onboarding uses this too).
///
/// Onboarding completes the first time the profile has a niche, a city and either a
/// rate or `paid_only = false`; after that it must stay complete.
#[utoipa::path(
    patch,
    path = "/api/v1/me/creator-profile",
    tag = "me",
    security(("session" = [])),
    request_body = CreatorProfileUpdate,
    responses(
        (status = 200, description = "Updated account", body = Me),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_creator_profile(
    State(state): State<AppState>,
    CreatorUser(user): CreatorUser,
    Json(body): Json<CreatorProfileUpdate>,
) -> Result<Json<Me>, AppError> {
    let patch = CreatorProfilePatch {
        display_name: body.display_name,
        niche: body.niche,
        city: body.city,
        bio: body.bio,
        rate_reel_paisa: body.rate_reel_paisa,
        rate_story_paisa: body.rate_story_paisa,
        rate_post_paisa: body.rate_post_paisa,
        paid_only: body.paid_only,
    };
    let mut tx = state.db.begin().await?;
    let (current, onboarded_at) = repo::creators::editable_profile_for_update(&mut *tx, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let next = patch.apply(&current, onboarded_at.is_some())?;
    let newly_onboarded = onboarded_at.is_none() && next.is_complete();
    let onboarded_at = onboarded_at.or_else(|| newly_onboarded.then(OffsetDateTime::now_utc));
    repo::creators::update_profile(&mut *tx, user.id, &next, onboarded_at).await?;
    tx.commit().await?;
    if newly_onboarded {
        tracing::info!(user_id = %user.id, "creator onboarded");
    }
    Ok(Json(load_me(&state.db, user.id).await?))
}

// ---------------------------------------------------------------- brand profile

/// Fields to change; omitted fields stay as they are. `null` (or a blank string)
/// clears an optional field; `brand_name` can't be cleared.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct BrandProfileUpdate {
    /// 2-80 characters; whitespace is collapsed.
    #[serde(default)]
    #[schema(value_type = Option<String>, min_length = 2, max_length = 80, example = "Noor Threads")]
    pub brand_name: Patch<String>,
    /// An `http(s)` address, at most 200 characters. A bare domain (`chai.pk`) gets
    /// `https://`.
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 200, example = "https://noorthreads.example")]
    pub website: Patch<String>,
    /// `@` optional; 1-30 letters, digits, dots or underscores. Stored lowercase
    /// without the `@`.
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 31, example = "@noor.threads")]
    pub instagram_handle: Patch<String>,
    /// A city key from `GET /options`.
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "lahore")]
    pub city: Patch<String>,
    /// An industry key from `GET /options`.
    #[serde(default)]
    #[schema(value_type = Option<String>, example = "fashion")]
    pub industry: Patch<String>,
    /// Up to 1000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(value_type = Option<String>, max_length = 1000)]
    pub about: Patch<String>,
}

/// Edit the brand profile.
#[utoipa::path(
    patch,
    path = "/api/v1/me/brand-profile",
    tag = "me",
    security(("session" = [])),
    request_body = BrandProfileUpdate,
    responses(
        (status = 200, description = "Updated account", body = Me),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a brand), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_brand_profile(
    State(state): State<AppState>,
    BrandUser(user): BrandUser,
    Json(body): Json<BrandProfileUpdate>,
) -> Result<Json<Me>, AppError> {
    let patch = BrandProfilePatch {
        brand_name: body.brand_name,
        website: body.website,
        instagram_handle: body.instagram_handle,
        city: body.city,
        industry: body.industry,
        about: body.about,
    };
    let mut tx = state.db.begin().await?;
    let current = repo::brands::editable_profile_for_update(&mut *tx, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let next = patch.apply(&current)?;
    if next != current {
        repo::brands::update_profile(&mut *tx, user.id, &next).await?;
    }
    tx.commit().await?;
    Ok(Json(load_me(&state.db, user.id).await?))
}

// ---------------------------------------------------------------- creator email

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct AddEmailRequest {
    #[serde(default)]
    #[schema(required = true, format = "email", example = "sana@example.com")]
    pub email: String,
}

/// Add or change the creator's email (for notifications).
///
/// Stores it unverified and emails a confirmation link (valid 24h); confirm with
/// `POST /auth/verify-email`. Re-sending the current, already verified email is a no-op.
#[utoipa::path(
    post,
    path = "/api/v1/me/email",
    tag = "me",
    security(("session" = [])),
    request_body = AddEmailRequest,
    responses(
        (status = 202, description = "Saved; a confirmation link is on its way"),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`email_taken`: another account uses this email", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Not a valid email address", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many changes (5/hour per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn add_email(
    State(state): State<AppState>,
    CreatorUser(user): CreatorUser,
    Json(body): Json<AddEmailRequest>,
) -> Result<StatusCode, AppError> {
    let email = parse_email("email", &body.email)?;
    state
        .rate_limiter
        .enforce(&rate_limit::EMAIL_CHANGE_USER, &user.id.to_string())
        .await?;
    let contact = repo::users::contact(&state.db, user.id)
        .await?
        .ok_or(AppError::Unauthenticated)?;
    let unchanged = contact
        .email
        .as_deref()
        .is_some_and(|current| current.eq_ignore_ascii_case(email.as_str()));
    if unchanged && contact.email_verified_at.is_some() {
        return Ok(StatusCode::ACCEPTED);
    }

    let verify = OpaqueToken::generate()?;
    let mut tx = state.db.begin().await?;
    if !repo::users::set_creator_email(&mut *tx, user.id, email.as_str()).await? {
        return Err(AppError::Conflict(Conflict::EmailInUse));
    }
    issue_email_token(&mut tx, user.id, EmailTokenPurpose::Verify, &verify).await?;
    tx.commit().await?;

    let product = emails::product_name(&state.config);
    let site = state.config.app_url("");
    let ctx = EmailContext {
        to: &email,
        name: contact.name.as_deref(),
        product: &product,
        site: site.trim_end_matches('/'),
    };
    let link = state
        .config
        .app_url(&format!("/verify-email?token={}", verify.token));
    emails::send_in_background(
        &state,
        emails::verify_creator_email(&ctx, &link),
        "verify_creator_email",
    );
    tracing::info!(user_id = %user.id, "creator email saved; verification sent");
    Ok(StatusCode::ACCEPTED)
}

// ---------------------------------------------------------------- instagram refresh

/// Re-sync Instagram now (profile, recent posts, today's snapshot, Real-ness).
///
/// Runs in the background; refetch `GET /me` (or `/me/creator-stats`) after a few
/// seconds. Failures show up as `instagram.sync_error`.
#[utoipa::path(
    post,
    path = "/api/v1/me/instagram/refresh",
    tag = "me",
    security(("session" = [])),
    responses(
        (status = 202, description = "Sync started"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "`not_found`: no Instagram account connected", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Already refreshed recently (1 per 10 min)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn refresh_instagram(
    State(state): State<AppState>,
    CreatorUser(user): CreatorUser,
) -> Result<StatusCode, AppError> {
    state
        .rate_limiter
        .enforce(&rate_limit::INSTAGRAM_REFRESH_USER, &user.id.to_string())
        .await?;
    if repo::instagram::stored_token(&state.db, user.id)
        .await?
        .is_none()
    {
        return Err(AppError::NotFound);
    }
    let task_state = state.clone();
    let user_id = user.id;
    state.background.spawn(
        async move {
            match tokio::time::timeout(REFRESH_TIMEOUT, instagram::sync_user(&task_state, user_id))
                .await
            {
                Ok(Ok(_)) => {}
                Ok(Err(error)) => tracing::warn!(%error, "instagram refresh failed"),
                Err(_) => tracing::warn!(user_id = %user_id, "instagram refresh timed out"),
            }
        }
        .in_current_span(),
    );
    Ok(StatusCode::ACCEPTED)
}

// ---------------------------------------------------------------- creator stats

/// One day on the stats chart.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StatsSnapshot {
    /// Asia/Karachi date.
    #[schema(format = Date, example = "2026-12-02")]
    pub taken_on: String,
    pub followers_count: i32,
    /// Percentage.
    #[schema(required = true)]
    pub engagement_rate: Option<f64>,
    #[schema(required = true)]
    pub realness: Option<i16>,
}

/// Data for the creator dashboard.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CreatorStats {
    /// Daily snapshots of the last 90 days, oldest first.
    pub snapshots: Vec<StatsSnapshot>,
    /// The latest Real-ness estimate; `null` before the first sync.
    #[schema(required = true)]
    pub realness_breakdown: Option<Realness>,
    /// Up to 12 newest posts.
    pub recent_media: Vec<CreatorMedia>,
}

/// The creator's stats trend, Real-ness breakdown and recent posts.
#[utoipa::path(
    get,
    path = "/api/v1/me/creator-stats",
    tag = "me",
    security(("session" = [])),
    responses(
        (status = 200, description = "Stats", body = CreatorStats),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn creator_stats(
    State(state): State<AppState>,
    CreatorUser(user): CreatorUser,
) -> Result<Json<CreatorStats>, AppError> {
    let since = instagram::history_start(karachi_date(OffsetDateTime::now_utc()));
    let snapshots = repo::creators::snapshots_since(&state.db, user.id, since)
        .await?
        .into_iter()
        .map(|row| StatsSnapshot {
            taken_on: row.taken_on.to_string(),
            followers_count: row.followers_count,
            engagement_rate: row.engagement_rate,
            realness: row.realness,
        })
        .collect();
    let breakdown = repo::creators::realness_breakdown(&state.db, user.id).await?;
    let recent_media = repo::creators::recent_media(&state.db, user.id, RECENT_MEDIA_LIMIT)
        .await?
        .into_iter()
        .map(CreatorMedia::from)
        .collect();
    Ok(Json(CreatorStats {
        snapshots,
        realness_breakdown: parse_breakdown(user.id, breakdown),
        recent_media,
    }))
}

// ---------------------------------------------------------------- GET /me/earnings

/// Months in the earnings chart (including the current one).
pub const EARNINGS_MONTHS: u8 = 6;

/// Cash earned in one Asia/Karachi month.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MonthlyEarnings {
    #[schema(example = "2026-12")]
    pub month: String,
    /// Integer paisa.
    #[schema(example = 2_000_000)]
    pub earned_paisa: i64,
}

/// The creator's earnings for the dashboard. Money is integer paisa; barter products
/// are counted, not valued.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Earnings {
    /// Deals that reached `completed` (paid and barter).
    pub completed_deals: i64,
    /// Cash from completed `paid` and `paid_plus_product` deals.
    #[schema(example = 4_500_000)]
    pub earned_paisa: i64,
    /// Cash of `approved` and `paid` deals not confirmed yet.
    #[schema(example = 900_000)]
    pub pending_paisa: i64,
    /// Completed barter deals.
    pub barter_completed: i64,
    /// The last 6 months (Asia/Karachi, by completion date), oldest first; every month
    /// is present (0 when nothing was earned).
    pub by_month: Vec<MonthlyEarnings>,
}

/// The creator's earnings: totals, pending payments and the last 6 months.
#[utoipa::path(
    get,
    path = "/api/v1/me/earnings",
    tag = "me",
    security(("session" = [])),
    responses(
        (status = 200, description = "Earnings", body = Earnings),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (not a creator) or `account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn earnings(
    State(state): State<AppState>,
    CreatorUser(user): CreatorUser,
) -> Result<Json<Earnings>, AppError> {
    let months = recent_month_starts(karachi_date(OffsetDateTime::now_utc()), EARNINGS_MONTHS);
    let since = months
        .first()
        .copied()
        .map_or_else(OffsetDateTime::now_utc, karachi_midnight);
    let totals = repo::deals::earnings_totals(&state.db, user.id).await?;
    let earned = repo::deals::earnings_by_month(&state.db, user.id, since).await?;
    let by_month = months
        .into_iter()
        .map(|start| {
            let month = month_key(start);
            let earned_paisa = earned
                .iter()
                .find(|(key, _)| *key == month)
                .map_or(0, |(_, paisa)| *paisa);
            MonthlyEarnings {
                month,
                earned_paisa,
            }
        })
        .collect();
    Ok(Json(Earnings {
        completed_deals: totals.completed_deals,
        earned_paisa: totals.earned_paisa,
        pending_paisa: totals.pending_paisa,
        barter_completed: totals.barter_completed,
        by_month,
    }))
}
