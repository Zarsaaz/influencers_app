//! One error type for every handler, rendered as RFC 9457 `application/problem+json`.
//!
//! `type` is always `about:blank` (so `title` is the HTTP status phrase, as the RFC
//! recommends); clients branch on the stable machine-readable `code` extension instead.

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use domain::ValidationErrors;
use serde::Serialize;
use utoipa::ToSchema;

pub const PROBLEM_JSON: &str = "application/problem+json";

/// RFC 9457 problem details.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(example = json!({
    "type": "about:blank",
    "title": "Unprocessable Entity",
    "status": 422,
    "detail": "Some fields are invalid. Fix them and try again.",
    "code": "validation_failed",
    "errors": [{"field": "email", "message": "Enter a valid email address."}]
}))]
pub struct Problem {
    /// Problem type URI. Always `about:blank`; use `code` to distinguish problems.
    #[serde(rename = "type")]
    pub kind: &'static str,
    /// HTTP status phrase.
    pub title: String,
    pub status: u16,
    /// Human-readable explanation, safe to show to end users.
    pub detail: String,
    /// Stable machine-readable error code.
    pub code: &'static str,
    /// Per-field validation errors (only for `validation_failed`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<ProblemFieldError>>,
    /// How many open deals block the action (only on the owner console's
    /// `active_deals`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_deals: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProblemFieldError {
    pub field: String,
    pub message: String,
}

impl Problem {
    pub fn new(status: StatusCode, code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            kind: "about:blank",
            title: status.canonical_reason().unwrap_or("Error").to_owned(),
            status: status.as_u16(),
            detail: detail.into(),
            code,
            errors: None,
            active_deals: None,
        }
    }

    /// Generic problem for a bare status code (used for framework-generated errors).
    pub fn for_status(status: StatusCode) -> Self {
        let (code, detail) = match status {
            StatusCode::BAD_REQUEST => ("bad_request", "The request could not be understood."),
            StatusCode::UNAUTHORIZED => ("unauthenticated", "You need to sign in to do that."),
            StatusCode::FORBIDDEN => ("forbidden", "You are not allowed to do that."),
            StatusCode::NOT_FOUND => ("not_found", "There is nothing here."),
            StatusCode::METHOD_NOT_ALLOWED => (
                "method_not_allowed",
                "This endpoint does not support that HTTP method.",
            ),
            StatusCode::NOT_ACCEPTABLE => (
                "not_acceptable",
                "None of the requested response encodings are supported.",
            ),
            StatusCode::REQUEST_TIMEOUT => (
                "request_timeout",
                "The request took too long to arrive. Please try again.",
            ),
            StatusCode::PAYLOAD_TOO_LARGE => {
                ("payload_too_large", "The request body is too large.")
            }
            StatusCode::UNSUPPORTED_MEDIA_TYPE => (
                "unsupported_media_type",
                "Send the request body as JSON with `Content-Type: application/json`.",
            ),
            StatusCode::TOO_MANY_REQUESTS => (
                "rate_limited",
                "Too many requests. Please slow down and try again shortly.",
            ),
            StatusCode::SERVICE_UNAVAILABLE => (
                "service_unavailable",
                "The service is temporarily unavailable. Please try again shortly.",
            ),
            s if s.is_server_error() => (
                "internal_error",
                "Something went wrong on our side. Please try again.",
            ),
            _ => ("error", "The request failed."),
        };
        Self::new(status, code, detail)
    }

    pub fn status_code(&self) -> StatusCode {
        StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let mut response = (status, axum::Json(self)).into_response();
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(PROBLEM_JSON));
        response
    }
}

/// Specific reasons for a 403. Each has a stable `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forbidden {
    /// `forbidden`: the caller's role may not do this.
    NotAllowed,
    /// `email_unverified`: a brand must verify its email first.
    EmailUnverified,
    /// `account_suspended`: the account is suspended.
    AccountSuspended,
    /// `bad_origin`: a state-changing request without our `Origin` (CSRF defence).
    BadOrigin,
    /// `pass_required`: the feature needs an active pass (e.g. Brand Pass filters).
    PassRequired,
    /// `onboarding_required`: a creator must finish onboarding first (e.g. to apply to
    /// a campaign).
    OnboardingRequired,
}

impl Forbidden {
    pub const fn code(self) -> &'static str {
        match self {
            Self::NotAllowed => "forbidden",
            Self::EmailUnverified => "email_unverified",
            Self::AccountSuspended => "account_suspended",
            Self::BadOrigin => "bad_origin",
            Self::PassRequired => "pass_required",
            Self::OnboardingRequired => "onboarding_required",
        }
    }

    pub const fn detail(self) -> &'static str {
        match self {
            Self::NotAllowed => "You are not allowed to do that.",
            Self::EmailUnverified => "Verify your email address first. We sent you a link.",
            Self::AccountSuspended => {
                "This account is suspended. Contact support if you think this is a mistake."
            }
            Self::BadOrigin => "This request did not come from the CollabSeal website.",
            Self::PassRequired => "This needs an active pass. Get one on the billing page.",
            Self::OnboardingRequired => {
                "Finish setting up your profile (niche, city and rates) first."
            }
        }
    }
}

/// Specific reasons for a 409. Each has a stable `code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// `email_taken`: another account already uses this email (signup).
    EmailTaken,
    /// `email_taken`: a creator adds an email that another account owns.
    EmailInUse,
    /// `invalid_state`: the deal action is not allowed in the deal's current status (or
    /// not for the caller's side of the deal).
    InvalidState,
    /// `duplicate_open_offer`: the brand already has an open offer to this creator.
    DuplicateOpenOffer,
    /// `already_reviewed`: the caller already reviewed this deal (once per side).
    AlreadyReviewed,
    /// `already_applied`: the creator already applied to this campaign (once each).
    AlreadyApplied,
    /// `invalid_state`: the campaign is closed or past its deadline (no applications).
    CampaignNotOpen,
    /// `invalid_state`: a closed campaign's content can't change (reopen it first).
    CampaignClosed,
    /// `invalid_state`: the application's status doesn't allow this (e.g. it was
    /// already rejected or turned into an offer).
    ApplicationState,
    /// `duplicate_report`: the caller already has an open report about this account
    /// (and deal).
    DuplicateReport,
    /// `invalid_state`: the report was already resolved or dismissed.
    ReportClosed,
    /// `invalid_state`: the account is already in the requested state (e.g. suspending
    /// a suspended account).
    AccountState,
    /// `invalid_state`: admins can't suspend themselves or another admin.
    AdminTarget,
    /// `insufficient_sparks` (409): an admin adjustment would take the balance below
    /// zero.
    BalanceTooLow,
    /// `active_deals`: `DELETE /me` while the account still has open deals (offered,
    /// accepted, submitted, approved, paid or disputed).
    ActiveDeals,
    /// `already_admin`: the owner creates an admin with an email an admin already has.
    AlreadyAdmin,
    /// `email_taken`: the owner creates an admin with a brand's or creator's email.
    AdminEmailTaken,
}

impl Conflict {
    pub const fn code(self) -> &'static str {
        match self {
            Self::EmailTaken | Self::EmailInUse | Self::AdminEmailTaken => "email_taken",
            Self::InvalidState
            | Self::CampaignNotOpen
            | Self::CampaignClosed
            | Self::ApplicationState
            | Self::ReportClosed
            | Self::AccountState
            | Self::AdminTarget => "invalid_state",
            Self::DuplicateOpenOffer => "duplicate_open_offer",
            Self::DuplicateReport => "duplicate_report",
            Self::BalanceTooLow => "insufficient_sparks",
            Self::AlreadyReviewed => "already_reviewed",
            Self::AlreadyApplied => "already_applied",
            Self::ActiveDeals => "active_deals",
            Self::AlreadyAdmin => "already_admin",
        }
    }

    pub const fn detail(self) -> &'static str {
        match self {
            Self::EmailTaken => "An account with this email already exists. Try signing in.",
            Self::EmailInUse => "Another account already uses this email. Try a different one.",
            Self::InvalidState => {
                "This deal can't do that right now. Refresh to see its latest status."
            }
            Self::DuplicateOpenOffer => {
                "You already have an open offer with this creator. Wait for their reply or withdraw it first."
            }
            Self::AlreadyReviewed => "You already reviewed this deal.",
            Self::AlreadyApplied => "You already applied to this campaign.",
            Self::CampaignNotOpen => "This campaign isn't taking applications anymore.",
            Self::CampaignClosed => "This campaign is closed. Reopen it to make changes.",
            Self::ApplicationState => {
                "This application can't do that anymore. Refresh to see its latest status."
            }
            Self::DuplicateReport => {
                "You already reported this. Our team will look at your open report soon."
            }
            Self::ReportClosed => "This report was already closed. Refresh to see its status.",
            Self::AccountState => {
                "This account is already in that state. Refresh to see its latest status."
            }
            Self::AdminTarget => "Admin accounts can't be suspended here.",
            Self::BalanceTooLow => {
                "That would take the Sparks balance below zero. Remove fewer Sparks."
            }
            Self::ActiveDeals => {
                "You still have open deals (offers waiting for a reply, deals in progress, awaiting payment or in dispute). Finish, withdraw, decline or cancel them first, then delete your account."
            }
            Self::AlreadyAdmin => "This email already belongs to an admin.",
            Self::AdminEmailTaken => {
                "This email belongs to a brand or creator account. Admins need their own email."
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Validation(#[from] ValidationErrors),
    /// Body was not syntactically valid JSON.
    #[error("malformed JSON: {0}")]
    MalformedJson(String),
    /// Body was JSON but had the wrong shape (wrong types, not an object…).
    #[error("invalid request body: {0}")]
    InvalidBody(String),
    #[error("missing or unsupported content type")]
    UnsupportedMediaType,
    #[error("request body too large")]
    PayloadTooLarge,
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("not found")]
    NotFound,
    /// No valid session (401 `unauthenticated`).
    #[error("authentication required")]
    Unauthenticated,
    /// Wrong email or password; same for unknown emails (401 `invalid_credentials`).
    #[error("invalid credentials")]
    InvalidCredentials,
    /// An expired, used or unknown email token (400 `invalid_token`).
    #[error("invalid email token")]
    InvalidToken,
    #[error("forbidden: {}", .0.code())]
    Forbidden(Forbidden),
    #[error("conflict: {}", .0.code())]
    Conflict(Conflict),
    /// The owner deletes an account that still has this many open deals (409
    /// `active_deals`, with the count in `active_deals`).
    #[error("account has {0} open deals")]
    OpenDeals(i64),
    /// Not enough Sparks for this (402 `insufficient_sparks`).
    #[error("insufficient sparks")]
    InsufficientSparks,
    /// A barter offer to a creator who only takes paid offers (422 `creator_paid_only`).
    #[error("creator takes paid offers only")]
    CreatorPaidOnly,
    /// A submitted post is not among the creator's recent Instagram posts (422
    /// `post_not_verified`).
    #[error("post not found on the creator's Instagram account")]
    PostNotVerified,
    #[error("rate limited, retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },
    /// The creator used this month's campaign applications (429 `quota_exceeded`).
    #[error("monthly application quota of {limit} used")]
    QuotaExceeded {
        limit: u32,
        /// The first day of next month (Asia/Karachi).
        resets_on: time::Date,
    },
    #[error("dependency unavailable: {0}")]
    Unavailable(&'static str),
    /// Too much work in flight right now (e.g. every password-hashing slot is taken):
    /// 503 `service_unavailable` with `Retry-After: 1`. Expected under load, so it is
    /// logged as a warning where it happens, not as a failure.
    #[error("busy: {0}")]
    Busy(&'static str),
    /// The chosen payment method has no provider yet (503 `provider_unavailable`).
    #[error("payment provider unavailable")]
    ProviderUnavailable,
    /// Purchases are switched off (`PAYMENT_PROVIDER=off`): 503 `provider_unavailable`
    /// for every method.
    #[error("purchases are switched off")]
    PurchasesOff,
    /// Instagram could not be asked right now, e.g. to verify a post (503
    /// `provider_unavailable`).
    #[error("instagram unavailable: {0}")]
    InstagramUnavailable(String),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("internal error: {0:#}")]
    Internal(#[from] anyhow::Error),
}

impl AppError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Validation(_)
            | Self::InvalidBody(_)
            | Self::CreatorPaidOnly
            | Self::PostNotVerified => StatusCode::UNPROCESSABLE_ENTITY,
            Self::InsufficientSparks => StatusCode::PAYMENT_REQUIRED,
            Self::MalformedJson(_) | Self::BadRequest(_) | Self::InvalidToken => {
                StatusCode::BAD_REQUEST
            }
            Self::Unauthenticated | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::Conflict(_) | Self::OpenDeals(_) => StatusCode::CONFLICT,
            Self::UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::RateLimited { .. } | Self::QuotaExceeded { .. } => StatusCode::TOO_MANY_REQUESTS,
            Self::Unavailable(_)
            | Self::Busy(_)
            | Self::ProviderUnavailable
            | Self::PurchasesOff
            | Self::InstagramUnavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Database(_) | Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn to_problem(&self) -> Problem {
        let status = self.status();
        match self {
            Self::Validation(errors) => Problem {
                errors: Some(
                    errors
                        .iter()
                        .map(|e| ProblemFieldError {
                            field: e.field.clone(),
                            message: e.message.clone(),
                        })
                        .collect(),
                ),
                ..Problem::new(
                    status,
                    "validation_failed",
                    "Some fields are invalid. Fix them and try again.",
                )
            },
            Self::MalformedJson(detail) => Problem::new(status, "invalid_json", detail.clone()),
            Self::InvalidBody(detail) => Problem::new(status, "invalid_body", detail.clone()),
            Self::BadRequest(detail) => Problem::new(status, "bad_request", detail.clone()),
            Self::InvalidCredentials => Problem::new(
                status,
                "invalid_credentials",
                "That email and password don't match. Try again.",
            ),
            Self::InvalidToken => Problem::new(
                status,
                "invalid_token",
                "This link is invalid or has expired. Request a new one.",
            ),
            Self::Forbidden(reason) => Problem::new(status, reason.code(), reason.detail()),
            Self::Conflict(reason) => Problem::new(status, reason.code(), reason.detail()),
            Self::OpenDeals(count) => Problem {
                active_deals: Some(*count),
                ..Problem::new(
                    status,
                    "active_deals",
                    format!(
                        "This account still has {count} open {}. Suspend it instead, or wait until they are finished or closed.",
                        if *count == 1 { "deal" } else { "deals" }
                    ),
                )
            },
            Self::InsufficientSparks => Problem::new(
                status,
                "insufficient_sparks",
                "You need at least 1 Spark to send an offer. Buy Sparks on the billing page.",
            ),
            Self::CreatorPaidOnly => Problem::new(
                status,
                "creator_paid_only",
                "This creator only takes paid offers. Add a cash amount (paid, or paid + product).",
            ),
            Self::ProviderUnavailable => Problem::new(
                status,
                "provider_unavailable",
                "This payment method is not available yet. Please choose another one.",
            ),
            Self::PurchasesOff => Problem::new(
                status,
                "provider_unavailable",
                "Purchases aren't open yet. Payments are coming soon.",
            ),
            Self::QuotaExceeded { limit, resets_on } => {
                let upsell = if *limit < domain::campaign::PASS_MONTHLY_APPLICATIONS {
                    format!(
                        " Creator Pass gives you {} a month.",
                        domain::campaign::PASS_MONTHLY_APPLICATIONS
                    )
                } else {
                    String::new()
                };
                let detail = format!(
                    "You've used all {limit} campaign applications for this month. You can apply again from {}.{upsell}",
                    domain::calendar::display_date(*resets_on)
                );
                Problem::new(status, "quota_exceeded", detail)
            }
            Self::PostNotVerified => Problem::new(
                status,
                "post_not_verified",
                "We couldn't find this post on your connected Instagram account. Make sure it is public and posted from the account you signed in with, then try again.",
            ),
            Self::InstagramUnavailable(_) => Problem::new(
                status,
                "provider_unavailable",
                "We couldn't reach Instagram to check your post. Please try again in a few minutes.",
            ),
            // Server-side failures never leak internals; details go to the logs only.
            _ => Problem::for_status(status),
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        // An unavailable provider is an expected answer, not a failure (callers log the
        // cause as a warning).
        if status.is_server_error()
            && !matches!(
                self,
                Self::ProviderUnavailable
                    | Self::PurchasesOff
                    | Self::InstagramUnavailable(_)
                    | Self::Busy(_)
            )
        {
            // Logged inside the request span, so the entry carries the request id.
            tracing::error!(error = %self, error.debug = ?self, "request failed");
        }
        let mut response = self.to_problem().into_response();
        let retry_after = match self {
            Self::RateLimited { retry_after_secs } => Some(retry_after_secs.max(1)),
            Self::Busy(_) => Some(1),
            _ => None,
        };
        if let Some(secs) = retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(secs));
        }
        response
    }
}

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        match rejection {
            JsonRejection::JsonDataError(e) => Self::InvalidBody(e.body_text()),
            JsonRejection::JsonSyntaxError(e) => Self::MalformedJson(e.body_text()),
            JsonRejection::MissingJsonContentType(_) => Self::UnsupportedMediaType,
            other if other.status() == StatusCode::PAYLOAD_TOO_LARGE => Self::PayloadTooLarge,
            other => Self::BadRequest(other.body_text()),
        }
    }
}

/// Any refused deal transition is 409 `invalid_state` (non-participants get 404 before
/// the state machine is consulted).
impl From<domain::deal::TransitionError> for AppError {
    fn from(_: domain::deal::TransitionError) -> Self {
        Self::Conflict(Conflict::InvalidState)
    }
}

impl From<QueryRejection> for AppError {
    fn from(rejection: QueryRejection) -> Self {
        Self::BadRequest(rejection.body_text())
    }
}

#[cfg(test)]
mod tests {
    use http_body_util::BodyExt as _;

    use super::*;

    async fn render(error: AppError) -> (StatusCode, axum::http::HeaderMap, serde_json::Value) {
        let response = error.into_response();
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, serde_json::from_slice(&body).unwrap())
    }

    #[tokio::test]
    async fn validation_errors_render_field_list() {
        let mut errors = ValidationErrors::new();
        errors.push("email", "Enter a valid email address.");
        let (status, headers, body) = render(errors.into()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(headers[header::CONTENT_TYPE], PROBLEM_JSON);
        assert_eq!(body["code"], "validation_failed");
        assert_eq!(body["status"], 422);
        assert_eq!(body["type"], "about:blank");
        assert_eq!(body["errors"][0]["field"], "email");
    }

    #[tokio::test]
    async fn internal_errors_do_not_leak_details() {
        let (status, _, body) =
            render(anyhow::anyhow!("connection string postgres://secret").into()).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body["code"], "internal_error");
        assert!(!body.to_string().contains("secret"));
        assert!(body.get("errors").is_none());
    }

    #[tokio::test]
    async fn auth_errors_have_stable_codes() {
        for (error, status, code) in [
            (
                AppError::Unauthenticated,
                StatusCode::UNAUTHORIZED,
                "unauthenticated",
            ),
            (
                AppError::InvalidCredentials,
                StatusCode::UNAUTHORIZED,
                "invalid_credentials",
            ),
            (
                AppError::InvalidToken,
                StatusCode::BAD_REQUEST,
                "invalid_token",
            ),
            (
                AppError::Forbidden(Forbidden::NotAllowed),
                StatusCode::FORBIDDEN,
                "forbidden",
            ),
            (
                AppError::Forbidden(Forbidden::EmailUnverified),
                StatusCode::FORBIDDEN,
                "email_unverified",
            ),
            (
                AppError::Forbidden(Forbidden::AccountSuspended),
                StatusCode::FORBIDDEN,
                "account_suspended",
            ),
            (
                AppError::Forbidden(Forbidden::BadOrigin),
                StatusCode::FORBIDDEN,
                "bad_origin",
            ),
            (
                AppError::Forbidden(Forbidden::PassRequired),
                StatusCode::FORBIDDEN,
                "pass_required",
            ),
            (
                AppError::Conflict(Conflict::EmailTaken),
                StatusCode::CONFLICT,
                "email_taken",
            ),
            (
                AppError::ProviderUnavailable,
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_unavailable",
            ),
            (
                AppError::PurchasesOff,
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_unavailable",
            ),
            (
                AppError::Conflict(Conflict::InvalidState),
                StatusCode::CONFLICT,
                "invalid_state",
            ),
            (
                AppError::Conflict(Conflict::DuplicateOpenOffer),
                StatusCode::CONFLICT,
                "duplicate_open_offer",
            ),
            (
                AppError::InsufficientSparks,
                StatusCode::PAYMENT_REQUIRED,
                "insufficient_sparks",
            ),
            (
                AppError::CreatorPaidOnly,
                StatusCode::UNPROCESSABLE_ENTITY,
                "creator_paid_only",
            ),
            (
                AppError::PostNotVerified,
                StatusCode::UNPROCESSABLE_ENTITY,
                "post_not_verified",
            ),
            (
                AppError::InstagramUnavailable("timeout".into()),
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_unavailable",
            ),
            (
                AppError::Conflict(Conflict::AlreadyReviewed),
                StatusCode::CONFLICT,
                "already_reviewed",
            ),
        ] {
            let (actual_status, headers, body) = render(error).await;
            assert_eq!(actual_status, status, "{code}");
            assert_eq!(headers[header::CONTENT_TYPE], PROBLEM_JSON);
            assert_eq!(body["code"], code);
            assert!(body["detail"].as_str().is_some_and(|d| !d.is_empty()));
        }
    }

    #[tokio::test]
    async fn moderation_errors_have_stable_codes() {
        for (error, code) in [
            (Conflict::DuplicateReport, "duplicate_report"),
            (Conflict::ReportClosed, "invalid_state"),
            (Conflict::AccountState, "invalid_state"),
            (Conflict::AdminTarget, "invalid_state"),
            (Conflict::BalanceTooLow, "insufficient_sparks"),
            (Conflict::ActiveDeals, "active_deals"),
            (Conflict::AlreadyAdmin, "already_admin"),
            (Conflict::AdminEmailTaken, "email_taken"),
        ] {
            let (status, _, body) = render(AppError::Conflict(error)).await;
            assert_eq!(status, StatusCode::CONFLICT, "{code}");
            assert_eq!(body["code"], code);
            assert!(body["detail"].as_str().is_some_and(|d| !d.is_empty()));
            assert!(body.get("active_deals").is_none());
        }
        let (status, _, body) = render(AppError::OpenDeals(2)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], "active_deals");
        assert_eq!(body["active_deals"], 2);
        assert!(
            body["detail"]
                .as_str()
                .is_some_and(|d| d.contains("2 open deals"))
        );
    }

    #[test]
    fn framework_401_uses_the_unauthenticated_code() {
        assert_eq!(
            Problem::for_status(StatusCode::UNAUTHORIZED).code,
            "unauthenticated"
        );
    }

    #[tokio::test]
    async fn rate_limited_sets_retry_after() {
        let (status, headers, body) = render(AppError::RateLimited {
            retry_after_secs: 42,
        })
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(headers[header::RETRY_AFTER], "42");
        assert_eq!(body["code"], "rate_limited");
    }

    #[tokio::test]
    async fn busy_is_a_503_with_retry_after() {
        let (status, headers, body) = render(AppError::Busy("password hashing")).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(headers[header::RETRY_AFTER], "1");
        assert_eq!(body["code"], "service_unavailable");
        assert!(!body.to_string().contains("password"), "no internals");
    }
}
