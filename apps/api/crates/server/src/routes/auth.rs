//! `/api/v1/auth/*`: brand signup, password sign-in/out, email verification and
//! password reset (SPEC §2, §9). Creator sign-in with Instagram is in `instagram.rs`.

use axum::extract::State;
use axum::http::header::SET_COOKIE;
use axum::http::{Extensions, HeaderMap, HeaderValue, StatusCode};
use domain::account::{BrandSignup, SignIn, parse_email, parse_new_password};
use domain::{AccountStatus, EmailTokenPurpose, Role};
use serde::Deserialize;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::session::{clear_session_cookie, revocation_instant, session_cookie};
use crate::auth::token::{OpaqueToken, hash_presented};
use crate::auth::{AuthUser, SessionCookie};
use crate::client_ip;
use crate::emails::{self, EmailContext};
use crate::error::{AppError, Conflict, Forbidden, Problem};
use crate::extract::Json;
use crate::rate_limit::{self, Guard, RateLimitPolicy};
use crate::repo;
use crate::routes::me::{Me, load_me};
use crate::state::AppState;

pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(per_ip(
            state,
            &rate_limit::SIGNUP_IP,
            OpenApiRouter::new().routes(routes!(brand_signup)),
        ))
        .merge(per_ip(
            state,
            &rate_limit::SIGNIN_IP,
            OpenApiRouter::new().routes(routes!(signin)),
        ))
        .routes(routes!(signout))
        .merge(per_ip(
            state,
            &rate_limit::VERIFY_EMAIL_IP,
            OpenApiRouter::new().routes(routes!(verify_email)),
        ))
        .routes(routes!(resend_verification))
        .merge(per_ip(
            state,
            &rate_limit::FORGOT_PASSWORD_IP,
            OpenApiRouter::new().routes(routes!(forgot_password)),
        ))
        .merge(per_ip(
            state,
            &rate_limit::RESET_PASSWORD_IP,
            OpenApiRouter::new().routes(routes!(reset_password)),
        ))
}

/// The client's rate-limit bucket (its IP, IPv6 per /64), as the per-IP guard sees it.
pub(crate) fn client_subject(
    state: &AppState,
    headers: &HeaderMap,
    extensions: &Extensions,
) -> String {
    client_ip::resolve(headers, extensions, state.config.trust_proxy)
        .map_or_else(|| "unknown".to_owned(), client_ip::rate_limit_subject)
}

/// Applies a per-client-IP limit to every route in `router`.
pub(crate) fn per_ip(
    state: &AppState,
    policy: &'static RateLimitPolicy,
    router: OpenApiRouter<AppState>,
) -> OpenApiRouter<AppState> {
    router.route_layer(axum::middleware::from_fn_with_state(
        Guard::new(state, policy),
        rate_limit::guard,
    ))
}

type WithCookie<T> = (StatusCode, [(axum::http::HeaderName, HeaderValue); 1], T);

fn with_session_cookie<T>(
    state: &AppState,
    status: StatusCode,
    token: &str,
    role: Role,
    body: T,
) -> WithCookie<T> {
    let cookie = session_cookie(token, role, state.config.app_env.secure_cookies());
    (status, [(SET_COOKIE, cookie)], body)
}

// ---------------------------------------------------------------- signup

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct BrandSignupRequest {
    /// Normalized to trimmed lowercase.
    #[serde(default)]
    #[schema(
        required = true,
        format = "email",
        max_length = 254,
        example = "team@chai.pk"
    )]
    pub email: String,
    /// 10-128 characters, not a common password.
    #[serde(default)]
    #[schema(required = true, format = Password, min_length = 10, max_length = 128)]
    pub password: String,
    /// 2-80 characters; whitespace is collapsed.
    #[serde(default)]
    #[schema(required = true, min_length = 2, max_length = 80, example = "Chai Co.")]
    pub brand_name: String,
}

/// Create a brand account.
///
/// Signs the brand in (sets the `dp_session` cookie), creates its profile and an empty
/// Sparks wallet, and emails a verification link (valid 24h).
#[utoipa::path(
    post,
    path = "/api/v1/auth/brand/signup",
    tag = "auth",
    request_body = BrandSignupRequest,
    responses(
        (status = 201, description = "Signed up and signed in", body = Me,
            headers(("Set-Cookie" = String, description = "`dp_session` session cookie"))),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`email_taken`: an account with this email exists", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many signups from this IP (5/hour)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (`Retry-After: 1`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn brand_signup(
    State(state): State<AppState>,
    Json(body): Json<BrandSignupRequest>,
) -> Result<WithCookie<Json<Me>>, AppError> {
    let brand = BrandSignup {
        email: body.email,
        password: body.password,
        brand_name: body.brand_name,
    }
    .validate()?;
    let password_hash = state.passwords.hash(brand.password).await?;
    let user_id = Uuid::now_v7();
    let verify = OpaqueToken::generate()?;

    let mut tx = state.db.begin().await?;
    if !repo::users::insert_brand(&mut *tx, user_id, brand.email.as_str(), &password_hash).await? {
        return Err(AppError::Conflict(Conflict::EmailTaken));
    }
    repo::users::insert_brand_profile(&mut *tx, user_id, &brand.brand_name).await?;
    repo::users::insert_wallet(&mut *tx, user_id).await?;
    issue_email_token(&mut tx, user_id, EmailTokenPurpose::Verify, &verify).await?;
    // Created before the commit: if Redis is down, nothing is persisted (503).
    let session = state.sessions.create(user_id, Role::Brand).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user_id, "brand signed up");

    send_token_email(
        &state,
        &brand.email,
        Some(&brand.brand_name),
        EmailTokenPurpose::Verify,
        &verify.token,
    );
    let me = load_me(&state.db, user_id).await?;
    Ok(with_session_cookie(
        &state,
        StatusCode::CREATED,
        &session,
        Role::Brand,
        Json(me),
    ))
}

// ---------------------------------------------------------------- sign-in / out

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SignInRequest {
    #[serde(default)]
    #[schema(required = true, format = "email", example = "team@chai.pk")]
    pub email: String,
    #[serde(default)]
    #[schema(required = true, format = Password)]
    pub password: String,
}

/// Sign in with email and password (brands and admins).
///
/// Wrong passwords and unknown emails get the same 401 `invalid_credentials`. Any
/// session cookie sent with the request is ended and a fresh one is issued.
#[utoipa::path(
    post,
    path = "/api/v1/auth/signin",
    tag = "auth",
    request_body = SignInRequest,
    responses(
        (status = 200, description = "Signed in", body = Me,
            headers(("Set-Cookie" = String, description = "`dp_session` session cookie"))),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`invalid_credentials`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Email or password missing", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts (10/15 min per IP, 5/15 min per email and IP, 30/15 min per email)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (`Retry-After: 1`)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn signin(
    State(state): State<AppState>,
    SessionCookie(previous): SessionCookie,
    headers: HeaderMap,
    extensions: Extensions,
    Json(body): Json<SignInRequest>,
) -> Result<WithCookie<Json<Me>>, AppError> {
    let attempt = SignIn {
        email: body.email,
        password: body.password,
    }
    .validate()?;
    // Strict per email + IP, loose per email: one attacker can't lock an account out.
    let client = client_subject(&state, &headers, &extensions);
    state
        .rate_limiter
        .enforce(
            &rate_limit::SIGNIN_EMAIL_IP,
            &rate_limit::hashed_subject(&format!("{}|{client}", attempt.email)),
        )
        .await?;
    state
        .rate_limiter
        .enforce(
            &rate_limit::SIGNIN_EMAIL,
            &rate_limit::hashed_subject(&attempt.email),
        )
        .await?;

    let account = repo::users::password_account_by_email(&state.db, &attempt.email)
        .await?
        .filter(|account| account.deleted_at.is_none())
        .and_then(|account| {
            let role = account.role.parse::<Role>().ok()?;
            role.uses_password().then_some((account, role))
        });
    let stored_hash = account
        .as_ref()
        .and_then(|(account, _)| account.password_hash.clone());
    // Runs even for unknown emails (against a dummy hash), so timing reveals nothing.
    let password_ok = state
        .passwords
        .verify(attempt.password, stored_hash)
        .await?;
    let Some((account, role)) = account.filter(|_| password_ok) else {
        tracing::info!("sign-in failed: invalid credentials");
        return Err(AppError::InvalidCredentials);
    };
    if account
        .status
        .parse::<AccountStatus>()
        .map_err(anyhow::Error::msg)?
        == AccountStatus::Suspended
    {
        tracing::info!(user_id = %account.id, "sign-in refused: account suspended");
        return Err(AppError::Forbidden(Forbidden::AccountSuspended));
    }

    // Rotate: never keep using a token that existed before authentication.
    if let Some(previous) = previous {
        state.sessions.destroy_token(&previous).await?;
    }
    let session = state.sessions.create(account.id, role).await?;
    repo::users::record_login(&state.db, account.id).await?;
    tracing::info!(user_id = %account.id, role = %role, "signed in");

    let me = load_me(&state.db, account.id).await?;
    Ok(with_session_cookie(
        &state,
        StatusCode::OK,
        &session,
        role,
        Json(me),
    ))
}

/// Sign out: ends the server-side session and clears the cookie.
///
/// Always 204, also without a (valid) session.
#[utoipa::path(
    post,
    path = "/api/v1/auth/signout",
    tag = "auth",
    responses(
        (status = 204, description = "Signed out",
            headers(("Set-Cookie" = String, description = "Expires the `dp_session` cookie"))),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable; the session may still be active", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn signout(
    State(state): State<AppState>,
    SessionCookie(token): SessionCookie,
) -> Result<(StatusCode, [(axum::http::HeaderName, HeaderValue); 1]), AppError> {
    if let Some(token) = token {
        state.sessions.destroy_token(&token).await?;
    }
    let cookie = clear_session_cookie(state.config.app_env.secure_cookies());
    Ok((StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)]))
}

// ---------------------------------------------------------------- email verification

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct VerifyEmailRequest {
    /// The `token` query parameter from the emailed link.
    #[serde(default)]
    #[schema(required = true, min_length = 43, max_length = 43)]
    pub token: String,
}

/// Confirm an email address with the token from the verification email.
///
/// Works without a session (the link may be opened on another device).
#[utoipa::path(
    post,
    path = "/api/v1/auth/verify-email",
    tag = "auth",
    request_body = VerifyEmailRequest,
    responses(
        (status = 204, description = "Email verified"),
        (status = 400, description = "`invalid_token` (expired, used or unknown) or malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts from this IP (20/15 min)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn verify_email(
    State(state): State<AppState>,
    Json(body): Json<VerifyEmailRequest>,
) -> Result<StatusCode, AppError> {
    let mut tx = state.db.begin().await?;
    let user_id = consume_email_token(&mut tx, &body.token, EmailTokenPurpose::Verify).await?;
    repo::users::mark_email_verified(&mut *tx, user_id).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user_id, "email verified");
    Ok(StatusCode::NO_CONTENT)
}

/// Send a new verification email to the signed-in user.
///
/// 202 also when the email is already verified (then nothing is sent). Earlier links
/// stop working.
#[utoipa::path(
    post,
    path = "/api/v1/auth/resend-verification",
    tag = "auth",
    security(("session" = [])),
    responses(
        (status = 202, description = "A new link is on its way (if the email is unverified)"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests (3/hour per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn resend_verification(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<StatusCode, AppError> {
    state
        .rate_limiter
        .enforce(&rate_limit::RESEND_VERIFICATION_USER, &user.id.to_string())
        .await?;
    let contact = repo::users::contact(&state.db, user.id).await?;
    let Some((contact, email)) = contact.and_then(|contact| {
        let email = contact.email.as_deref().map(domain::Email::parse)?.ok()?;
        contact
            .email_verified_at
            .is_none()
            .then_some((contact, email))
    }) else {
        return Ok(StatusCode::ACCEPTED);
    };

    let verify = OpaqueToken::generate()?;
    let mut tx = state.db.begin().await?;
    issue_email_token(&mut tx, user.id, EmailTokenPurpose::Verify, &verify).await?;
    tx.commit().await?;
    send_token_email(
        &state,
        &email,
        contact.name.as_deref(),
        EmailTokenPurpose::Verify,
        &verify.token,
    );
    tracing::info!(user_id = %user.id, "verification email re-sent");
    Ok(StatusCode::ACCEPTED)
}

// ---------------------------------------------------------------- password reset

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ForgotPasswordRequest {
    #[serde(default)]
    #[schema(required = true, format = "email", example = "team@chai.pk")]
    pub email: String,
}

/// Request a password reset link (valid 1h).
///
/// Always 202 for a well-formed email, whether or not an account exists, so the
/// endpoint can't be used to discover who has an account.
#[utoipa::path(
    post,
    path = "/api/v1/auth/forgot-password",
    tag = "auth",
    request_body = ForgotPasswordRequest,
    responses(
        (status = 202, description = "If the account exists, a reset link is on its way"),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Not a valid email address", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests (3/hour per email, 10/hour per IP)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn forgot_password(
    State(state): State<AppState>,
    Json(body): Json<ForgotPasswordRequest>,
) -> Result<StatusCode, AppError> {
    let email = parse_email("email", &body.email)?;
    state
        .rate_limiter
        .enforce(
            &rate_limit::FORGOT_PASSWORD_EMAIL,
            &rate_limit::hashed_subject(email.as_str()),
        )
        .await?;

    let account = repo::users::password_account_by_email(&state.db, email.as_str())
        .await?
        .filter(|account| {
            account.deleted_at.is_none()
                && account.password_hash.is_some()
                && account.role.parse::<Role>().is_ok_and(Role::uses_password)
                && account.status.parse::<AccountStatus>() == Ok(AccountStatus::Active)
        });
    let Some(account) = account else {
        tracing::info!("password reset requested for an unknown or ineligible email");
        return Ok(StatusCode::ACCEPTED);
    };

    let reset = OpaqueToken::generate()?;
    let mut tx = state.db.begin().await?;
    issue_email_token(&mut tx, account.id, EmailTokenPurpose::Reset, &reset).await?;
    tx.commit().await?;
    let name = repo::users::contact(&state.db, account.id)
        .await?
        .and_then(|contact| contact.name);
    send_token_email(
        &state,
        &email,
        name.as_deref(),
        EmailTokenPurpose::Reset,
        &reset.token,
    );
    tracing::info!(user_id = %account.id, "password reset link sent");
    Ok(StatusCode::ACCEPTED)
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct ResetPasswordRequest {
    /// The `token` query parameter from the emailed link.
    #[serde(default)]
    #[schema(required = true, min_length = 43, max_length = 43)]
    pub token: String,
    /// The new password: 10-128 characters, not a common password.
    #[serde(default)]
    #[schema(required = true, format = Password, min_length = 10, max_length = 128)]
    pub password: String,
}

/// Choose a new password with the token from the reset email.
///
/// The link works once. Every session of the account is ended; sign in again with
/// the new password. Also confirms the email address.
#[utoipa::path(
    post,
    path = "/api/v1/auth/reset-password",
    tag = "auth",
    request_body = ResetPasswordRequest,
    responses(
        (status = 204, description = "Password changed; all sessions ended"),
        (status = 400, description = "`invalid_token` (expired, used or unknown) or malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The new password breaks the rules; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many attempts from this IP (10/15 min)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable, or password hashing busy (nothing changed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<ResetPasswordRequest>,
) -> Result<StatusCode, AppError> {
    // Cheap checks first: a weak password must not burn the token, and nobody gets
    // argon2 work (19 MiB each) without a live token.
    let Some(token_hash) = hash_presented(&body.token) else {
        return Err(AppError::InvalidToken);
    };
    let new_password = parse_new_password("password", &body.password)?;
    let stored = repo::email_tokens::find(&state.db, &token_hash, EmailTokenPurpose::Reset)
        .await?
        .ok_or(AppError::InvalidToken)?;
    check_token_usable(&stored, EmailTokenPurpose::Reset)?;
    // No transaction (and no pooled connection) is held while hashing.
    let password_hash = state.passwords.hash(new_password).await?;

    let mut tx = state.db.begin().await?;
    // Checked again under the row lock: a concurrent reset may have used it meanwhile.
    let user_id = consume_email_token(&mut tx, &body.token, EmailTokenPurpose::Reset).await?;
    repo::users::set_password(&mut *tx, user_id, &password_hash, true).await?;
    repo::users::revoke_sessions(&mut *tx, user_id, revocation_instant()).await?;
    repo::email_tokens::discard_unused(&mut *tx, user_id, EmailTokenPurpose::Reset).await?;
    // Before the commit: if Redis is down, the password stays unchanged (503).
    state.sessions.revoke_all(user_id).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user_id, "password reset");
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------- helpers

/// Replaces the user's unused tokens for `purpose` with `token`.
pub(crate) async fn issue_email_token(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: EmailTokenPurpose,
    token: &OpaqueToken,
) -> Result<(), AppError> {
    repo::email_tokens::discard_unused(&mut *conn, user_id, purpose).await?;
    let expires_at = purpose.expires_at(OffsetDateTime::now_utc());
    repo::email_tokens::insert(&mut *conn, user_id, purpose, &token.hash, expires_at).await?;
    Ok(())
}

/// Checks and uses up an email token, returning its user. Any problem (malformed,
/// unknown, wrong purpose, used, expired) is the same 400 `invalid_token`.
async fn consume_email_token(
    conn: &mut PgConnection,
    raw: &str,
    purpose: EmailTokenPurpose,
) -> Result<Uuid, AppError> {
    let hash = hash_presented(raw).ok_or(AppError::InvalidToken)?;
    let stored = repo::email_tokens::find_for_update(&mut *conn, &hash, purpose)
        .await?
        .ok_or(AppError::InvalidToken)?;
    check_token_usable(&stored, purpose)?;
    repo::email_tokens::mark_used(&mut *conn, stored.id).await?;
    Ok(stored.user_id)
}

/// 400 `invalid_token` for a used or expired token.
fn check_token_usable(
    stored: &repo::email_tokens::StoredToken,
    purpose: EmailTokenPurpose,
) -> Result<(), AppError> {
    domain::token::check_usable(stored.expires_at, stored.used_at, OffsetDateTime::now_utc())
        .map_err(|reason| {
            tracing::info!(user_id = %stored.user_id, purpose = %purpose, %reason, "email token rejected");
            AppError::InvalidToken
        })
}

fn send_token_email(
    state: &AppState,
    to: &domain::Email,
    name: Option<&str>,
    purpose: EmailTokenPurpose,
    token: &str,
) {
    let product = emails::product_name(&state.config);
    let site = state.config.app_url("");
    let ctx = EmailContext {
        to,
        name,
        product: &product,
        site: site.trim_end_matches('/'),
    };
    let (email, kind) = match purpose {
        EmailTokenPurpose::Verify => (
            emails::verify_email(
                &ctx,
                &state
                    .config
                    .app_url(&format!("/verify-email?token={token}")),
            ),
            "verify_email",
        ),
        EmailTokenPurpose::Reset => (
            emails::password_reset(
                &ctx,
                &state
                    .config
                    .app_url(&format!("/reset-password?token={token}")),
            ),
            "password_reset",
        ),
    };
    emails::send_in_background(state, email, kind);
}
