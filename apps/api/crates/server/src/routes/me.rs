//! `/api/v1/me*`: the signed-in account (SPEC §9). This phase has `GET /me` and
//! `POST /me/password`; profile editing, email, Instagram and deletion come later.

use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::http::{HeaderName, HeaderValue, StatusCode};
use domain::account::PasswordChange;
use domain::{Role, ValidationErrors};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::session::session_cookie;
use crate::auth::{AuthUser, password};
use crate::error::{AppError, Forbidden, Problem};
use crate::extract::Json;
use crate::rate_limit;
use crate::repo;
use crate::repo::profiles::{BrandProfile, CreatorProfile, InstagramAccount, MeUser, Pass};
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_me))
        .routes(routes!(change_password))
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
    pub creator_profile: Option<CreatorProfile>,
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
        (status = 503, description = "Session store or rate limiter unavailable (nothing changed)", body = Problem, content_type = "application/problem+json"),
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
    if !password::verify(change.current_password, stored).await? {
        let mut errors = ValidationErrors::new();
        errors.push("current_password", "Your current password is incorrect.");
        return Err(errors.into());
    }
    let password_hash = password::hash(change.new_password).await?;

    let mut tx = state.db.begin().await?;
    repo::users::set_password(&mut *tx, user.id, &password_hash, false).await?;
    // Before the commit: if Redis is down, the password stays unchanged (503).
    state.sessions.revoke_all(user.id).await?;
    let session = state.sessions.create(user.id, user.role).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "password changed");

    let cookie = session_cookie(&session, state.config.app_env.secure_cookies());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]))
}
