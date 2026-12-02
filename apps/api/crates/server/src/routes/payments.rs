//! Payment provider callbacks (SPEC §7): `POST /api/v1/payments/jazzcash/return`.
//!
//! The buyer's browser posts JazzCash's result here (a cross-site form post, so there is
//! no session and no CSRF `Origin`; `/api/v1/payments/` is exempt from the origin check).
//! Nothing here trusts the redirect itself: the payload's signature is verified, the raw
//! payload is stored in `payment_events` (metadata only when unsigned), a "paid" is
//! confirmed with JazzCash's Status Inquiry server to server, and only that answer goes
//! through [`billing::apply_outcome`] before the buyer is sent to their billing page.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{CONTENT_TYPE, LOCATION};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use domain::Paisa;
use domain::catalog;
use integrations::{
    CallbackRequest, Inquiry, Outcome, OutcomeStatus, PaymentError, PaymentProvider,
};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::billing::{self, AppliedOutcome};
use crate::error::{AppError, Problem};
use crate::rate_limit::{self, Guard};
use crate::repo;
use crate::repo::orders::OrderWithBuyer;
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
    /// Verified, but the provider did not confirm the payment server to server (yet):
    /// nothing changed and the order stays pending (`payment_reconcile` asks again).
    Unconfirmed(OrderWithBuyer),
    /// Verified, but the order does not exist.
    UnknownOrder,
    /// Not verified (bad signature or inconsistent fields). Nothing was applied.
    Rejected(PaymentError),
}

/// Verifies `request` with `provider`, stores the payload (with `signature_ok`; for an
/// unsigned post only metadata) and applies a verified outcome. A "paid" delivered this
/// way (through the buyer's browser) is only credited once the provider confirms it
/// with [`PaymentProvider::inquire`]. Shared by the mock checkout and the JazzCash
/// return.
pub async fn handle_callback(
    state: &AppState,
    provider: &dyn PaymentProvider,
    request: &CallbackRequest,
) -> Result<CallbackResult, AppError> {
    let name = provider.name();
    let verified = provider.verify_callback(request).await;
    match &verified {
        // Unauthenticated: keep that it happened, not what it said (audit L5).
        Err(PaymentError::InvalidSignature) => {
            repo::orders::insert_rejected_payment_event(
                &state.db,
                name.as_str(),
                "invalid signature",
            )
            .await?;
        }
        Ok(outcome) => {
            repo::orders::insert_payment_event(
                &state.db,
                name.as_str(),
                Some(outcome.order_id),
                &request.to_json(),
                true,
            )
            .await?;
        }
        // Signed but inconsistent: keep the payload, link no order.
        Err(_) => {
            repo::orders::insert_payment_event(
                &state.db,
                name.as_str(),
                None,
                &request.to_json(),
                true,
            )
            .await?;
        }
    }
    let outcome = match verified {
        Ok(outcome) => outcome,
        Err(error) => {
            tracing::warn!(provider = name.as_str(), %error, "payment callback rejected");
            return Ok(CallbackResult::Rejected(error));
        }
    };
    let Some(order) = repo::orders::with_buyer(&state.db, outcome.order_id).await? else {
        tracing::warn!(order_id = %outcome.order_id, "payment callback for an unknown order");
        return Ok(CallbackResult::UnknownOrder);
    };
    // A failure, a replay for a settled order or another provider's order can't credit
    // anything: apply as is. Only a "paid" that could credit needs confirming.
    let needs_confirmation = outcome.status == OutcomeStatus::Paid
        && order.provider == name.as_str()
        && matches!(order.status.as_str(), "pending" | "failed");
    let outcome = if needs_confirmation {
        match confirm(provider, &order).await {
            Confirmation::Settled(confirmed) => confirmed,
            Confirmation::NotYet | Confirmation::Unknown => {
                return Ok(CallbackResult::Unconfirmed(order));
            }
        }
    } else {
        outcome
    };
    Ok(
        match billing::apply_outcome(&state.db, name, &outcome).await? {
            Some(applied) => CallbackResult::Applied(applied),
            None => CallbackResult::UnknownOrder,
        },
    )
}

/// What asking the provider about an order gave.
#[derive(Debug)]
pub enum Confirmation {
    /// A final answer (paid or failed) for this order.
    Settled(Outcome),
    /// The provider has no final result (yet), or does not know the transaction.
    NotYet,
    /// The provider could not be asked or its answer could not be trusted (transport
    /// error, bad signature, inconsistent answer): nothing is known.
    Unknown,
}

/// Asks `provider` (server to server) what became of `order`.
pub async fn confirm(provider: &dyn PaymentProvider, order: &OrderWithBuyer) -> Confirmation {
    let name = provider.name().as_str();
    match provider.inquire(&provider_order(order)).await {
        Ok(Inquiry::Settled(outcome)) if outcome.order_id == order.id => {
            tracing::info!(
                order_id = %order.id,
                provider = name,
                paid = outcome.status == OutcomeStatus::Paid,
                "payment status confirmed by the provider"
            );
            Confirmation::Settled(outcome)
        }
        Ok(Inquiry::Settled(_)) => {
            tracing::warn!(order_id = %order.id, provider = name, "status inquiry answered for another order");
            Confirmation::Unknown
        }
        Ok(Inquiry::Pending { detail }) => {
            tracing::info!(order_id = %order.id, provider = name, %detail, "payment not confirmed yet");
            Confirmation::NotYet
        }
        Err(error) => {
            tracing::warn!(order_id = %order.id, provider = name, %error, "status inquiry failed; the order stays pending");
            Confirmation::Unknown
        }
    }
}

/// The provider's view of an order.
pub fn provider_order(order: &OrderWithBuyer) -> integrations::Order {
    integrations::Order {
        id: order.id,
        amount: Paisa::new(order.amount_paisa),
        description: catalog::product(&order.product).map_or_else(
            || order.product.clone(),
            |product| product.label_en.to_owned(),
        ),
        created_at: order.created_at,
    }
}

/// `303 See Other` to the buyer's billing page for the order.
pub fn see_billing(state: &AppState, order: &OrderWithBuyer) -> Response {
    let location = billing::billing_url(&state.config, &order.role, order.id);
    (StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response()
}

/// JazzCash return (Page Redirection).
///
/// JazzCash sends the buyer's browser here with the payment result as a form post. The
/// `pp_SecureHash` is verified (constant time) and the raw payload is stored. A verified
/// "paid" is then confirmed with JazzCash's Status Inquiry API (server to server) and
/// credited only when that answer says `000` with a matching amount (idempotent); if
/// JazzCash can't confirm it yet, the order stays pending for the `payment_reconcile`
/// job. A verified failure is applied directly. Then `303` to
/// `/{role}/billing?order={id}`. 404 unless `PAYMENT_PROVIDER=live`.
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
        (status = 303, description = "Verified (applied, or pending until JazzCash confirms it): on to the buyer's billing page",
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
        CallbackResult::Applied(applied) => Ok(see_billing(&state, &applied.order)),
        CallbackResult::Unconfirmed(order) => Ok(see_billing(&state, &order)),
        CallbackResult::UnknownOrder | CallbackResult::Rejected(_) => Err(AppError::BadRequest(
            "This payment response could not be verified. If you paid, contact support with your JazzCash receipt.".to_owned(),
        )),
    }
}
