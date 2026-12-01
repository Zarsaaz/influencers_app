//! Payment provider callbacks (SPEC §7): `POST /api/v1/payments/jazzcash/return`.
//!
//! The buyer's browser posts JazzCash's result here (a cross-site form post, so there is
//! no session and no CSRF `Origin`; `/api/v1/payments/` is exempt from the origin check).
//! Nothing here trusts the redirect itself: the payload's signature is verified, the raw
//! payload is stored in `payment_events`, and the outcome goes through
//! [`billing::apply_outcome`] before the buyer is sent to their billing page.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use integrations::{CallbackRequest, PaymentError, PaymentProvider};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::billing::{self, AppliedOutcome};
use crate::error::{AppError, Problem};
use crate::rate_limit::{self, Guard};
use crate::repo;
use crate::state::AppState;

/// More fields than any provider sends: refuse the rest before storing anything.
const MAX_CALLBACK_FIELDS: usize = 100;

pub fn router(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(jazzcash_return))
        .route_layer(axum::middleware::from_fn_with_state(
            Guard::new(state, &rate_limit::PAYMENT_CALLBACK_IP),
            rate_limit::guard,
        ))
}

/// Reads an `application/x-www-form-urlencoded` body (400 otherwise).
pub fn parse_form(headers: &HeaderMap, body: &[u8]) -> Result<CallbackRequest, AppError> {
    let is_form = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| {
            mime.trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        });
    if !is_form {
        return Err(AppError::BadRequest(
            "Send the form as application/x-www-form-urlencoded.".to_owned(),
        ));
    }
    let request = CallbackRequest::from_form(body);
    if request.fields.len() > MAX_CALLBACK_FIELDS {
        return Err(AppError::BadRequest("Too many form fields.".to_owned()));
    }
    Ok(request)
}

/// What became of a callback.
#[derive(Debug)]
pub enum CallbackResult {
    /// Verified and applied to its order.
    Applied(AppliedOutcome),
    /// Verified, but the order does not exist.
    UnknownOrder,
    /// Not verified (bad signature or inconsistent fields). Nothing was applied.
    Rejected(PaymentError),
}

/// Verifies `request` with `provider`, stores the raw payload (with `signature_ok`) and
/// applies a verified outcome. Shared by the mock checkout and the JazzCash return.
pub async fn handle_callback(
    state: &AppState,
    provider: &dyn PaymentProvider,
    request: &CallbackRequest,
) -> Result<CallbackResult, AppError> {
    let name = provider.name();
    let verified = provider.verify_callback(request).await;
    let (order_id, signature_ok) = match &verified {
        Ok(outcome) => (Some(outcome.order_id), true),
        Err(PaymentError::InvalidSignature) => (None, false),
        // Signed but inconsistent: keep the payload, link no order.
        Err(_) => (None, true),
    };
    repo::orders::insert_payment_event(
        &state.db,
        name.as_str(),
        order_id,
        &request.to_json(),
        signature_ok,
    )
    .await?;
    let outcome = match verified {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::warn!(provider = name.as_str(), %error, "payment callback rejected");
            return Ok(CallbackResult::Rejected(error));
        }
    };
    Ok(
        match billing::apply_outcome(&state.db, name, &outcome).await? {
            Some(applied) => CallbackResult::Applied(applied),
            None => CallbackResult::UnknownOrder,
        },
    )
}

/// `303 See Other` to the buyer's billing page for the order.
pub fn see_billing(state: &AppState, applied: &AppliedOutcome) -> Response {
    let location = billing::billing_url(&state.config, &applied.order.role, applied.order.id);
    (StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response()
}

/// JazzCash return (Page Redirection).
///
/// JazzCash sends the buyer's browser here with the payment result as a form post. The
/// `pp_SecureHash` is verified (constant time), the raw payload is stored, and a verified
/// result is applied to the order (paid only for `pp_ResponseCode` `000` and a matching
/// amount; idempotent). Then `303` to `/{role}/billing?order={id}`. 404 unless
/// `PAYMENT_PROVIDER=live`.
#[utoipa::path(
    post,
    path = "/api/v1/payments/jazzcash/return",
    tag = "payments",
    request_body(
        content = String,
        content_type = "application/x-www-form-urlencoded",
        description = "JazzCash `pp_*` response fields, including `pp_SecureHash`"
    ),
    responses(
        (status = 303, description = "Verified and applied: on to the buyer's billing page",
            headers(("Location" = String, description = "`{APP_BASE_URL}/{role}/billing?order={id}`"))),
        (status = 400, description = "`bad_request`: not a form, or the payload could not be verified (nothing applied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "JazzCash is not configured", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many posts from this address", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn jazzcash_return(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, AppError> {
    let Some(provider) = state.payments.jazzcash().cloned() else {
        return Err(AppError::NotFound);
    };
    let request = parse_form(&headers, &body)?;
    match handle_callback(&state, provider.as_ref(), &request).await? {
        CallbackResult::Applied(applied) => Ok(see_billing(&state, &applied)),
        CallbackResult::UnknownOrder | CallbackResult::Rejected(_) => Err(AppError::BadRequest(
            "This payment response could not be verified. If you paid, contact support with your JazzCash receipt.".to_owned(),
        )),
    }
}
