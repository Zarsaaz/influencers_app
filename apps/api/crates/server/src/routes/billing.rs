//! `/api/v1/billing/*` (SPEC §6, §7, §9): the wallet summary, starting a checkout, and
//! the caller's own orders and Sparks ledger.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain::Paisa;
use domain::Role;
use domain::billing::{self as rules, CheckoutInput};
use domain::catalog::Product;
use domain::pagination::PageRequest;
use integrations::{HttpMethod, PaymentError};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, Forbidden, Problem};
use crate::extract::{Json, Query};
use crate::pagination::Page;
use crate::rate_limit;
use crate::repo;
use crate::repo::orders::{NewOrder, Order, PaymentMethodSchema};
use crate::repo::profiles::Pass;
use crate::repo::sparks::LedgerItem;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(summary))
        .routes(routes!(checkout))
        .routes(routes!(list_orders))
        .routes(routes!(get_order))
        .routes(routes!(ledger))
}

// ---------------------------------------------------------------- summary

/// Wallet, active passes and what the caller can buy.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BillingSummary {
    /// Current Sparks balance.
    #[schema(example = 5)]
    pub sparks: i32,
    /// Passes active right now, soonest-ending first.
    pub passes: Vec<Pass>,
    /// Products the caller may buy (brands: Spark packs and the Brand Pass; creators:
    /// the Creator Pass; admins: none). Prices are integer paisa.
    pub products: Vec<Product>,
    /// `false` while purchases are switched off (`PAYMENT_PROVIDER=off`): show "coming
    /// soon" instead of the buy flow; every checkout would answer 503
    /// `provider_unavailable`.
    pub purchases_enabled: bool,
}

/// Sparks balance, active passes and buyable products.
#[utoipa::path(
    get,
    path = "/api/v1/billing/summary",
    tag = "billing",
    security(("session" = [])),
    responses(
        (status = 200, description = "Billing summary", body = BillingSummary),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn summary(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<BillingSummary>, AppError> {
    let sparks = repo::profiles::wallet_sparks(&state.db, user.id)
        .await?
        .unwrap_or(0);
    let passes = repo::profiles::active_passes(&state.db, user.id).await?;
    Ok(Json(BillingSummary {
        sparks,
        passes,
        products: rules::products_for(user.role),
        purchases_enabled: state.payments.purchases_enabled(),
    }))
}

// ---------------------------------------------------------------- checkout

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct CheckoutRequest {
    /// Product id from `GET /billing/summary` (or `GET /options`).
    #[serde(default)]
    #[schema(required = true, example = "spark_5")]
    pub product: String,
    #[serde(default)]
    #[schema(required = true, value_type = PaymentMethodSchema, example = "jazzcash")]
    pub method: String,
}

/// HTTP method of a checkout action (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "UPPERCASE")]
pub enum CheckoutMethod {
    Get,
    Post,
}

/// One hidden form field of a `POST` checkout action.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct FormField {
    #[schema(example = "pp_Amount")]
    pub name: String,
    #[schema(example = "49900")]
    pub value: String,
}

/// Where to send the buyer next. `GET`: navigate to `url`. `POST`: render a form with
/// `fields` as hidden inputs and submit it to `url` right away.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CheckoutAction {
    #[schema(value_type = CheckoutMethod)]
    pub method: HttpMethod,
    #[schema(
        example = "http://localhost:3000/api/v1/dev/payments/019ad3c2-7b1e-7c4d-9f00-5b2f0c1d2e3f"
    )]
    pub url: String,
    /// Form fields for `POST`; `null` for `GET`.
    #[schema(required = true)]
    pub fields: Option<Vec<FormField>>,
}

impl From<integrations::CheckoutAction> for CheckoutAction {
    fn from(action: integrations::CheckoutAction) -> Self {
        Self {
            method: action.method,
            url: action.url.into(),
            fields: action.fields.map(|fields| {
                fields
                    .into_iter()
                    .map(|(name, value)| FormField { name, value })
                    .collect()
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CheckoutResponse {
    pub order_id: Uuid,
    pub action: CheckoutAction,
}

/// Start buying a product.
///
/// Creates a `pending` order (the amount comes from the catalog) and returns where to
/// send the buyer. Brands may buy `spark_5`, `spark_15` and `brand_pass` (verified
/// email required); creators `creator_pass`. With `PAYMENT_PROVIDER=mock` every method
/// opens the mock checkout page; in live mode `jazzcash` goes to JazzCash and
/// `easypaisa` / `card` answer 503 `provider_unavailable`; with `off` every method
/// answers 503 `provider_unavailable` (no order is created). After paying, the buyer is
/// sent to `/{role}/billing?order={order_id}`; poll `GET /billing/orders/{id}` there.
#[utoipa::path(
    post,
    path = "/api/v1/billing/checkout",
    tag = "billing",
    security(("session" = [])),
    request_body = CheckoutRequest,
    responses(
        (status = 201, description = "Order created; follow `action`", body = CheckoutResponse),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (this role can't buy this product; admins can't buy), `email_unverified` (brand), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Unknown product or method; see `errors`", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many checkouts (20/hour per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "`provider_unavailable` (no provider for this method yet, or purchases are switched off) or `service_unavailable` (session store or rate limiter down)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn checkout(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CheckoutRequest>,
) -> Result<(StatusCode, Json<CheckoutResponse>), AppError> {
    if user.role == Role::Admin {
        return Err(AppError::Forbidden(Forbidden::NotAllowed));
    }
    let wanted = CheckoutInput {
        product: body.product,
        method: body.method,
    }
    .validate()?;
    if !rules::may_buy(user.role, wanted.product) {
        return Err(AppError::Forbidden(Forbidden::NotAllowed));
    }
    if !state.payments.purchases_enabled() {
        return Err(AppError::PurchasesOff);
    }
    if user.role == Role::Brand && !user.email_verified {
        return Err(AppError::Forbidden(Forbidden::EmailUnverified));
    }
    state
        .rate_limiter
        .enforce(&rate_limit::CHECKOUT_USER, &user.id.to_string())
        .await?;

    let provider = state.payments.for_method(wanted.method);
    let mut tx = state.db.begin().await?;
    let order = repo::orders::insert(
        &mut *tx,
        &NewOrder {
            id: Uuid::now_v7(),
            user_id: user.id,
            product: wanted.product.id,
            amount_paisa: wanted.product.price_paisa.as_i64(),
            method: wanted.method.as_str(),
            provider: provider.name().as_str(),
        },
    )
    .await?;
    let action = provider
        .checkout(&integrations::Order {
            id: order.id,
            amount: Paisa::new(order.amount_paisa),
            description: wanted.product.label_en.to_owned(),
            created_at: order.created_at,
        })
        .await
        .map_err(|error| match error {
            PaymentError::Unavailable => AppError::ProviderUnavailable,
            other => AppError::Internal(anyhow::Error::new(other).context("checkout failed")),
        })?;
    // Only now: an unavailable provider leaves no order behind.
    tx.commit().await?;
    tracing::info!(
        order_id = %order.id,
        product = wanted.product.id,
        provider = provider.name().as_str(),
        "checkout started"
    );
    Ok((
        StatusCode::CREATED,
        Json(CheckoutResponse {
            order_id: order.id,
            action: action.into(),
        }),
    ))
}

// ---------------------------------------------------------------- orders & ledger

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

impl PageQuery {
    fn parse(&self) -> Result<PageRequest, AppError> {
        Ok(PageRequest::parse(
            self.page.as_deref(),
            self.per_page.as_deref(),
        )?)
    }
}

/// The caller's orders, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/billing/orders",
    tag = "billing",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of orders", body = Page<Order>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid `page` / `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_orders(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<Order>>, AppError> {
    let page = query.parse()?;
    let total = repo::orders::count_for_user(&state.db, user.id).await?;
    let items = if total > page.offset() {
        repo::orders::list_for_user(&state.db, user.id, page.limit(), page.offset()).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

/// One of the caller's orders (the billing page polls it after a payment).
#[utoipa::path(
    get,
    path = "/api/v1/billing/orders/{id}",
    tag = "billing",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Order id")),
    responses(
        (status = 200, description = "The order", body = Order),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such order, or another user's", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_order(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<Order>, AppError> {
    let id = Uuid::parse_str(&id).map_err(|_| AppError::NotFound)?;
    repo::orders::find_for_user(&state.db, user.id, id)
        .await?
        .map(Json)
        .ok_or(AppError::NotFound)
}

/// The caller's Sparks ledger, newest first. The rows add up to the balance.
#[utoipa::path(
    get,
    path = "/api/v1/billing/ledger",
    tag = "billing",
    security(("session" = [])),
    params(PageQuery),
    responses(
        (status = 200, description = "One page of ledger entries", body = Page<LedgerItem>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid `page` / `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn ledger(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<PageQuery>,
) -> Result<Json<Page<LedgerItem>>, AppError> {
    let page = query.parse()?;
    let total = repo::sparks::count_for_user(&state.db, user.id).await?;
    let items = if total > page.offset() {
        repo::sparks::list_for_user(&state.db, user.id, page.limit(), page.offset()).await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}
