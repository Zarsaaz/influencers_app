//! `/api/v1/platform/admins`: the owner manages the moderation admins (C11), so the
//! `create-admin` CLI is no longer the only way in.
//!
//! - Owner session only (401 otherwise); writes are CSRF-checked, rate limited 30 /
//!   hour per owner (fail closed) and audited with no actor and `meta.by = "owner"`.
//! - Create: a verified-email admin with the usual password rules; an email that
//!   belongs to a brand or creator is 409 `email_taken`, an existing admin's 409
//!   `already_admin`.
//! - Delete: every session ends (`sessions_valid_after`, then Redis) and the account is
//!   anonymized (no email, no password, `deleted_at`, suspended); audit rows stay.
//! - Password reset: a new password and every session ends.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain::account::parse_new_password;
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::admin::{self, AdminSource, CreateAdminError, IfAdminExists};
use crate::auth::session::revocation_instant;
use crate::error::{AppError, Conflict, Problem};
use crate::extract::Json;
use crate::moderation::Actor;
use crate::platform::people::{PlatformAdmin, PlatformAdmins};
use crate::platform::session::OwnerSession;
use crate::rate_limit;
use crate::repo;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_admins, create_admin))
        .routes(routes!(delete_admin))
        .routes(routes!(reset_admin_password))
}

fn path_id(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|_| AppError::NotFound)
}

async fn limit(state: &AppState) -> Result<(), AppError> {
    state
        .rate_limiter
        .enforce(
            &rate_limit::PLATFORM_ADMIN_WRITES,
            &state.config.console_key_prefix,
        )
        .await
}

/// Ends every Redis session of `id` (the database already refuses them).
async fn revoke_redis_sessions(state: &AppState, id: Uuid) {
    if let Err(error) = state.sessions.revoke_all(id).await {
        tracing::warn!(user_id = %id, %error, "could not revoke an admin's sessions in Redis");
    }
}

/// The moderation admins, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/platform/admins",
    operation_id = "platform_admins",
    tag = "platform",
    security(("owner" = [])),
    responses(
        (status = 200, description = "Every admin", body = PlatformAdmins),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_admins(
    State(state): State<AppState>,
    _owner: OwnerSession,
) -> Result<Json<PlatformAdmins>, AppError> {
    let items = repo::people::admins(&state.db)
        .await?
        .into_iter()
        .map(PlatformAdmin::from)
        .collect();
    Ok(Json(PlatformAdmins { items }))
}

/// `{email, password}` (new admin).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformCreateAdminRequest {
    #[serde(default)]
    #[schema(
        required = true,
        format = "email",
        max_length = 254,
        example = "moderator@collabseal.com"
    )]
    pub email: String,
    /// 10-128 characters, not a common password.
    #[serde(default)]
    #[schema(required = true, format = Password, min_length = 10, max_length = 128)]
    pub password: String,
}

/// Create a moderation admin (verified email; signs in at `/signin` like brands).
#[utoipa::path(
    post,
    path = "/api/v1/platform/admins",
    operation_id = "platform_create_admin",
    tag = "platform",
    security(("owner" = [])),
    request_body = PlatformCreateAdminRequest,
    responses(
        (status = 201, description = "Created", body = PlatformAdmin),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`email_taken` (a brand's or creator's email) or `already_admin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `email` or `password`; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many admin changes (30 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_admin(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Json(body): Json<PlatformCreateAdminRequest>,
) -> Result<(StatusCode, Json<PlatformAdmin>), AppError> {
    limit(&state).await?;
    let (email, password) = admin::parse_credentials(&body.email, &body.password)?;
    let hash = state.passwords.hash(password).await?;
    let outcome = admin::store_admin(
        &state.db,
        &email,
        &hash,
        IfAdminExists::Refuse,
        AdminSource::Owner,
    )
    .await
    .map_err(|error| match error {
        CreateAdminError::Invalid(errors) => AppError::Validation(errors),
        CreateAdminError::EmailInUse(_) => AppError::Conflict(Conflict::AdminEmailTaken),
        CreateAdminError::AlreadyAdmin(_) => AppError::Conflict(Conflict::AlreadyAdmin),
        CreateAdminError::Database(error) => AppError::Database(error),
        other => AppError::Internal(anyhow::Error::new(other)),
    })?;
    let id = outcome.user_id();
    tracing::info!(user_id = %id, "owner created an admin");
    let row = repo::people::admin(&state.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// Remove a moderation admin.
///
/// Every session ends at once, and the account is anonymized: no email, no password,
/// marked deleted, so it can never sign in again. Its audit entries stay.
#[utoipa::path(
    delete,
    path = "/api/v1/platform/admins/{id}",
    operation_id = "platform_delete_admin",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id of an admin")),
    responses(
        (status = 204, description = "Removed"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such admin (brands and creators are 404 too), or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many admin changes (30 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_admin(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    let id = path_id(&id)?;
    limit(&state).await?;
    let mut tx = state.db.begin().await?;
    let locked = repo::admin::lock_user(&mut tx, id).await?;
    let Some(locked) = locked.filter(|user| user.deleted_at.is_none() && user.role == "admin")
    else {
        return Err(AppError::NotFound);
    };
    if !repo::people::remove_admin(&mut *tx, locked.id, revocation_instant()).await? {
        return Err(AppError::NotFound);
    }
    repo::audit::record(
        &mut *tx,
        Actor::Owner.id(),
        "admin.delete",
        Some(("user", locked.id)),
        &Actor::Owner.meta(json!({"source": "owner"})),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %locked.id, "owner removed an admin");
    revoke_redis_sessions(&state, locked.id).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `{password}` (admin password reset).
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PlatformAdminPasswordRequest {
    /// 10-128 characters, not a common password.
    #[serde(default)]
    #[schema(required = true, format = Password, min_length = 10, max_length = 128)]
    pub password: String,
}

/// Give an admin a new password; every session of theirs ends.
#[utoipa::path(
    post,
    path = "/api/v1/platform/admins/{id}/password",
    operation_id = "platform_reset_admin_password",
    tag = "platform",
    security(("owner" = [])),
    params(("id" = Uuid, Path, description = "User id of an admin")),
    request_body = PlatformAdminPasswordRequest,
    responses(
        (status = 204, description = "Password replaced; signed out everywhere"),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`: no owner session", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such admin, or the console is not enabled", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad `password`; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many admin changes (30 / hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reset_admin_password(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<String>,
    Json(body): Json<PlatformAdminPasswordRequest>,
) -> Result<StatusCode, AppError> {
    let id = path_id(&id)?;
    limit(&state).await?;
    let password = parse_new_password("password", &body.password)?;
    if repo::people::admin(&state.db, id).await?.is_none() {
        return Err(AppError::NotFound);
    }
    let hash = state.passwords.hash(password).await?;
    let mut tx = state.db.begin().await?;
    let locked = repo::admin::lock_user(&mut tx, id).await?;
    if !locked.is_some_and(|user| user.deleted_at.is_none() && user.role == "admin") {
        return Err(AppError::NotFound);
    }
    repo::users::reset_admin(&mut *tx, id, &hash).await?;
    repo::users::revoke_sessions(&mut *tx, id, revocation_instant()).await?;
    repo::audit::record(
        &mut *tx,
        Actor::Owner.id(),
        "admin.reset_password",
        Some(("user", id)),
        &Actor::Owner.meta(json!({"source": "owner"})),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %id, "owner reset an admin's password");
    revoke_redis_sessions(&state, id).await;
    Ok(StatusCode::NO_CONTENT)
}
