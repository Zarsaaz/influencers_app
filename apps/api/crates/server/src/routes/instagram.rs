//! Creator sign-in with Instagram (SPEC §1, §8, §9):
//!
//! 1. `GET /api/v1/auth/instagram/start?next=` stores a single-use OAuth state and
//!    redirects to Instagram (or the mock consent page).
//! 2. `GET /api/v1/auth/instagram/callback?code&state` checks the state, exchanges the
//!    code, requires a professional account, creates or updates the creator, syncs
//!    media + Real-ness and signs the creator in.
//!
//! Every outcome is a 302 to the website: the next page, onboarding, or
//! `/signin?error=<code>` with `ig_state`, `ig_denied`, `ig_failed`,
//! `ig_personal_account` or `account_suspended`.

use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::header::{LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use domain::creator::initial_display_name;
use domain::redirect::sanitize_next;
use domain::{AccountStatus, Role};
use integrations::{InstagramMedia, InstagramProfile, InstagramToken};
use serde::Deserialize;
use time::OffsetDateTime;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::SessionCookie;
use crate::auth::oauth_state::{OAuthState, clear_state_cookie, cookie_state, state_cookie};
use crate::auth::session::session_cookie;
use crate::config::ProviderMode;
use crate::crypto::instagram_token_aad;
use crate::error::Problem;
use crate::instagram::{self as sync, SyncError, timed};
use crate::rate_limit;
use crate::repo;
use crate::routes::auth::per_ip;
use crate::state::AppState;

/// The whole provider phase of a callback (code exchange, token, profile, media) must
/// finish within this, so a slow Instagram ends in `ig_failed`, not a 503 page.
const PROVIDER_DEADLINE: Duration = Duration::from_secs(12);

pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(per_ip(
            state,
            &rate_limit::INSTAGRAM_START_IP,
            OpenApiRouter::new().routes(routes!(start)),
        ))
        .routes(routes!(callback))
}

/// `/signin?error=` codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInError {
    /// Missing, unknown, expired, reused or foreign state.
    State,
    /// The creator cancelled on Instagram.
    Denied,
    /// Instagram (or our storage) failed.
    Failed,
    /// Not a Business/Creator account.
    PersonalAccount,
    Suspended,
}

impl SignInError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::State => "ig_state",
            Self::Denied => "ig_denied",
            Self::Failed => "ig_failed",
            Self::PersonalAccount => "ig_personal_account",
            Self::Suspended => "account_suspended",
        }
    }
}

fn found(state: &AppState, path: &str, cookies: Vec<HeaderValue>) -> Response {
    let location = HeaderValue::from_str(&state.config.app_url(path))
        .unwrap_or_else(|_| HeaderValue::from_static("/"));
    let mut response = (StatusCode::FOUND, [(LOCATION, location)]).into_response();
    for cookie in cookies {
        response.headers_mut().append(SET_COOKIE, cookie);
    }
    response
}

fn signin_error(state: &AppState, error: SignInError) -> Response {
    let secure = state.config.app_env.secure_cookies();
    found(
        state,
        &format!("/signin?error={}", error.code()),
        vec![clear_state_cookie(secure)],
    )
}

// ---------------------------------------------------------------- start

#[derive(Debug, Deserialize, IntoParams)]
pub struct StartQuery {
    /// Same-site path to open after sign-in (e.g. `/creator/deals`). Anything else is
    /// ignored.
    pub next: Option<String>,
}

/// Start Instagram sign-in (creators).
///
/// Redirects to Instagram's consent screen (the mock page in development) and sets a
/// short-lived `dp_ig_state` cookie that the callback checks.
#[utoipa::path(
    get,
    path = "/api/v1/auth/instagram/start",
    tag = "instagram",
    params(StartQuery),
    responses(
        (status = 302, description = "To Instagram's consent screen (or `/signin?error=ig_failed` if the state store is down)",
            headers(
                ("Location" = String, description = "Authorize URL"),
                ("Set-Cookie" = String, description = "`dp_ig_state` browser-binding cookie (10 min)")
            )),
        (status = 429, description = "Too many sign-in attempts from this IP (30 / 10 min)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn start(State(state): State<AppState>, Query(query): Query<StartQuery>) -> Response {
    if !provider_allowed(&state) {
        return signin_error(&state, SignInError::Failed);
    }
    let next = query.next.as_deref().and_then(sanitize_next);
    match state.oauth_states.create(&OAuthState { next }).await {
        Ok(token) => {
            let location = state.instagram.authorize_url(&token);
            let mut response = (StatusCode::FOUND, [(LOCATION, location.as_str())]).into_response();
            response.headers_mut().append(
                SET_COOKIE,
                state_cookie(&token, state.config.app_env.secure_cookies()),
            );
            response
        }
        Err(error) => {
            tracing::error!(%error, "could not store the Instagram OAuth state");
            signin_error(&state, SignInError::Failed)
        }
    }
}

// ---------------------------------------------------------------- callback

#[derive(Debug, Default, Deserialize, IntoParams)]
pub struct CallbackQuery {
    /// Authorization code (on success).
    pub code: Option<String>,
    /// The state from `start`.
    pub state: Option<String>,
    /// Set by Instagram when the creator cancels (`access_denied`) or on errors.
    pub error: Option<String>,
    pub error_reason: Option<String>,
    pub error_description: Option<String>,
}

/// Instagram OAuth callback.
///
/// Signs the creator in (new creators get an account, profile and wallet) and
/// redirects to `next` when onboarded, otherwise to `/creator/onboarding` (`/creator`
/// for onboarded creators without `next`). Failures redirect to `/signin?error=` with
/// `ig_state`, `ig_denied`, `ig_failed`, `ig_personal_account` or `account_suspended`.
#[utoipa::path(
    get,
    path = "/api/v1/auth/instagram/callback",
    tag = "instagram",
    params(CallbackQuery),
    responses(
        (status = 302, description = "Signed in (cookie set) or sent back to `/signin?error=…`",
            headers(
                ("Location" = String, description = "Next page on the website"),
                ("Set-Cookie" = String, description = "`dp_session` on success; always clears `dp_ig_state`")
            )),
    )
)]
pub async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    SessionCookie(previous): SessionCookie,
    Query(query): Query<CallbackQuery>,
) -> Response {
    match complete_sign_in(&state, &headers, previous, query).await {
        Ok(SignedIn { session, path }) => {
            let secure = state.config.app_env.secure_cookies();
            found(
                &state,
                &path,
                vec![
                    session_cookie(&session, Role::Creator, secure),
                    clear_state_cookie(secure),
                ],
            )
        }
        Err(error) => signin_error(&state, error),
    }
}

struct SignedIn {
    session: String,
    path: String,
}

/// What the provider phase produced.
struct ProviderData {
    token: InstagramToken,
    profile: InstagramProfile,
    media: Result<Vec<InstagramMedia>, SyncError>,
}

/// Defense in depth: the mock provider accepts self-made codes, so it must never sign
/// anyone in on staging/production unless `ALLOW_MOCK_PROVIDERS=true` (startup refuses
/// that configuration too).
fn provider_allowed(state: &AppState) -> bool {
    let allowed = state.config.instagram.provider != ProviderMode::Mock
        || state.config.mock_providers_allowed();
    if !allowed {
        tracing::error!("mock Instagram sign-in refused in a deployed environment");
    }
    allowed
}

async fn complete_sign_in(
    state: &AppState,
    headers: &HeaderMap,
    previous: Option<String>,
    query: CallbackQuery,
) -> Result<SignedIn, SignInError> {
    if !provider_allowed(state) {
        return Err(SignInError::Failed);
    }
    // 1. The state must be ours, unused, and started in this browser.
    let presented = query.state.as_deref().unwrap_or_default();
    if presented.is_empty() || cookie_state(headers) != Some(presented) {
        tracing::info!("instagram callback rejected: state missing or not bound to this browser");
        return Err(SignInError::State);
    }
    let oauth = match state.oauth_states.take(presented).await {
        Ok(Some(oauth)) => oauth,
        Ok(None) => {
            tracing::info!("instagram callback rejected: unknown, expired or reused state");
            return Err(SignInError::State);
        }
        Err(error) => {
            tracing::error!(%error, "could not read the Instagram OAuth state");
            return Err(SignInError::Failed);
        }
    };

    // 2. Instagram reported a problem (or the creator cancelled).
    if let Some(error) = query.error.as_deref() {
        tracing::info!(
            error = %error.chars().take(64).collect::<String>(),
            reason = %query.error_reason.as_deref().unwrap_or("").chars().take(64).collect::<String>(),
            "instagram returned an error"
        );
        return Err(if error == "access_denied" {
            SignInError::Denied
        } else {
            SignInError::Failed
        });
    }
    let code = query
        .code
        .filter(|code| !code.is_empty() && code.len() <= 2048)
        .ok_or(SignInError::Failed)?;

    // 3. Talk to Instagram (before touching the database).
    let data = tokio::time::timeout(PROVIDER_DEADLINE, provider_phase(state, &code))
        .await
        .map_err(|_| {
            tracing::warn!("instagram sign-in timed out");
            SignInError::Failed
        })?
        .map_err(|error| {
            tracing::warn!(%error, "instagram sign-in failed at the provider");
            SignInError::Failed
        })?;
    if !data.profile.account_type.is_professional() {
        tracing::info!("instagram sign-in refused: personal account");
        return Err(SignInError::PersonalAccount);
    }

    // 4. Store the creator and sign in.
    let (user_id, onboarded) = store_creator(state, &data).await?;
    if let Some(previous) = previous
        && let Err(error) = state.sessions.destroy_token(&previous).await
    {
        tracing::error!(%error, "could not end the previous session");
        return Err(SignInError::Failed);
    }
    let session = state
        .sessions
        .create(user_id, Role::Creator)
        .await
        .map_err(|error| {
            tracing::error!(%error, "could not create a session");
            SignInError::Failed
        })?;
    tracing::info!(user_id = %user_id, onboarded, "creator signed in with instagram");

    let path = match (onboarded, oauth.next) {
        (true, Some(next)) => next,
        (true, None) => "/creator".to_owned(),
        (false, _) => "/creator/onboarding".to_owned(),
    };
    Ok(SignedIn { session, path })
}

async fn provider_phase(state: &AppState, code: &str) -> Result<ProviderData, SyncError> {
    let provider = state.instagram.as_ref();
    let short = timed("code exchange", provider.exchange_code(code)).await?;
    let token = timed(
        "long-lived token",
        provider.long_lived_token(&short.access_token),
    )
    .await?;
    let profile = timed("profile", provider.fetch_profile(&token.access_token)).await?;
    // Personal accounts stop here; no need to read their media.
    let media = if profile.account_type.is_professional() {
        timed("media", provider.fetch_media(&token.access_token)).await
    } else {
        Ok(Vec::new())
    };
    Ok(ProviderData {
        token,
        profile,
        media,
    })
}

/// Creates or updates the creator behind `data.profile`. Returns `(user_id, onboarded)`.
async fn store_creator(state: &AppState, data: &ProviderData) -> Result<(Uuid, bool), SignInError> {
    let result: Result<Result<(Uuid, bool), SignInError>, SyncError> = async {
        let now = OffsetDateTime::now_utc();
        let mut tx = state.db.begin().await?;
        let linked = repo::instagram::linked_account(&mut *tx, &data.profile.user_id).await?;
        let user_id = match linked {
            Some(linked) if linked.deleted_at.is_some() => {
                // An anonymized account: the Instagram account starts over.
                repo::instagram::detach_account(&mut *tx, linked.user_id).await?;
                None
            }
            Some(linked) => {
                if linked.status.parse::<AccountStatus>() != Ok(AccountStatus::Active) {
                    tracing::info!(user_id = %linked.user_id, "instagram sign-in refused: account suspended");
                    return Ok(Err(SignInError::Suspended));
                }
                if linked.role != Role::Creator.as_str() {
                    tracing::error!(user_id = %linked.user_id, "instagram account linked to a non-creator");
                    return Ok(Err(SignInError::Failed));
                }
                repo::users::record_login(&mut *tx, linked.user_id).await?;
                Some(linked.user_id)
            }
            None => None,
        };
        let user_id = if let Some(id) = user_id {
            id
        } else {
            let id = Uuid::now_v7();
            repo::instagram::insert_creator_user(&mut *tx, id).await?;
            let name = initial_display_name(data.profile.name.as_deref(), &data.profile.username);
            repo::instagram::insert_creator_profile(&mut *tx, id, &name).await?;
            repo::users::insert_wallet(&mut *tx, id).await?;
            tracing::info!(user_id = %id, "creator account created");
            id
        };

        let encrypted = state
            .token_cipher
            .encrypt(&data.token.access_token, &instagram_token_aad(user_id))?;
        let expires_at = data
            .token
            .expires_in
            .and_then(|d| time::Duration::try_from(d).ok())
            .map(|d| now + d);
        repo::instagram::release_username(&mut *tx, &data.profile.username, &data.profile.user_id)
            .await?;
        repo::instagram::upsert_account(&mut *tx, user_id, &data.profile, &encrypted, expires_at)
            .await?;
        sync::store_media_and_score(
            &mut tx,
            user_id,
            &data.profile,
            data.media.as_deref().ok(),
            now,
        )
        .await?;
        let media_error = data.media.as_ref().err().map(SyncError::user_message);
        repo::instagram::finish_sync(&mut *tx, user_id, media_error).await?;
        let onboarded = repo::creators::is_onboarded(&mut *tx, user_id).await?;
        tx.commit().await?;
        Ok(Ok((user_id, onboarded)))
    }
    .await;
    result.unwrap_or_else(|error| {
        tracing::error!(%error, "could not store the instagram sign-in");
        Err(SignInError::Failed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(SignInError::State.code(), "ig_state");
        assert_eq!(SignInError::Denied.code(), "ig_denied");
        assert_eq!(SignInError::Failed.code(), "ig_failed");
        assert_eq!(SignInError::PersonalAccount.code(), "ig_personal_account");
        assert_eq!(SignInError::Suspended.code(), "account_suspended");
    }
}
