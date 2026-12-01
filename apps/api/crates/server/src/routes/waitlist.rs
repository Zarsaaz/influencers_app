//! `POST /api/v1/waitlist`: join the pre-launch waitlist.

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use domain::waitlist::WaitlistSignup;
use serde::{Deserialize, Serialize};
use tracing::Instrument as _;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::error::{AppError, Problem};
use crate::extract::Json;
use crate::rate_limit::{self, Guard};
use crate::state::AppState;
use crate::{emails, repo};

/// Upper bound for a single confirmation email delivery attempt.
const SEND_TIMEOUT: Duration = Duration::from_secs(30);

pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(join_waitlist))
        .route_layer(axum::middleware::from_fn_with_state(
            Guard::new(state, &rate_limit::WAITLIST),
            rate_limit::guard,
        ))
}

/// Which side of the marketplace the person is joining as.
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum WaitlistRole {
    Creator,
    Brand,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct JoinWaitlistRequest {
    /// Normalized to trimmed lowercase.
    #[serde(default)]
    #[schema(
        required = true,
        format = "email",
        max_length = 254,
        example = "sana@example.com"
    )]
    pub email: String,
    #[serde(default)]
    #[schema(required = true, value_type = WaitlistRole, example = "creator")]
    pub role: String,
    /// Required when `role` is `creator`. A leading `@` is stripped.
    #[schema(pattern = r"^@?[A-Za-z0-9._]{1,30}$", example = "@sana.styles")]
    pub instagram_handle: Option<String>,
    /// Required when `role` is `brand`. 2 to 80 characters.
    #[schema(min_length = 2, max_length = 80, example = "Chai Co.")]
    pub brand_name: Option<String>,
    /// Up to 60 characters.
    #[schema(max_length = 60, example = "Lahore")]
    pub city: Option<String>,
}

impl From<JoinWaitlistRequest> for WaitlistSignup {
    fn from(body: JoinWaitlistRequest) -> Self {
        Self {
            email: body.email,
            role: body.role,
            instagram_handle: body.instagram_handle,
            brand_name: body.brand_name,
            city: body.city,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Accepted {
    #[schema(example = true)]
    pub ok: bool,
}

/// Join the waitlist.
///
/// Always answers `202 {"ok": true}` for a valid request, whether or not the email
/// was already registered, so the endpoint can't be used to discover who signed up.
/// A confirmation email is sent (in the background) only for new sign-ups.
#[utoipa::path(
    post,
    path = "/api/v1/waitlist",
    tag = "waitlist",
    request_body = JoinWaitlistRequest,
    responses(
        (status = 202, description = "Accepted (new or already registered)", body = Accepted),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "Body larger than 64 KiB", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Validation failed; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests; see `Retry-After`", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
    )
)]
pub async fn join_waitlist(
    State(state): State<AppState>,
    Json(body): Json<JoinWaitlistRequest>,
) -> Result<(StatusCode, Json<Accepted>), AppError> {
    let entry = WaitlistSignup::from(body).validate()?;

    let Some(id) = repo::waitlist::insert_if_absent(&state.db, &entry).await? else {
        tracing::info!(role = %entry.role, "waitlist sign-up for an existing email ignored");
        return Ok(accepted());
    };
    tracing::info!(waitlist_id = %id, role = %entry.role, "waitlist entry created");

    let product = state
        .config
        .email_from
        .name
        .clone()
        .unwrap_or_else(|| "DealPakki".to_owned());
    let email = emails::waitlist_confirmation(&entry, &product, &state.config.app_base_url);
    let mailer = state.mailer.clone();
    state.background.spawn(
        async move {
            match tokio::time::timeout(SEND_TIMEOUT, mailer.send(email)).await {
                Ok(Ok(())) => tracing::info!(waitlist_id = %id, "waitlist confirmation sent"),
                Ok(Err(error)) => {
                    tracing::error!(waitlist_id = %id, %error, "failed to send waitlist confirmation");
                }
                Err(_) => tracing::error!(waitlist_id = %id, "timed out sending waitlist confirmation"),
            }
        }
        .in_current_span(),
    );

    Ok(accepted())
}

fn accepted() -> (StatusCode, Json<Accepted>) {
    (StatusCode::ACCEPTED, Json(Accepted { ok: true }))
}
