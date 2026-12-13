//! Development endpoints.
//!
//! The mock provider pages, served wherever the mock provider itself may run
//! (development and test, or a demo deployment with `ALLOW_MOCK_PROVIDERS=true`;
//! 404 otherwise):
//!
//! - `GET /api/v1/dev/instagram/authorize`: the mock Instagram consent page (only with
//!   `INSTAGRAM_PROVIDER=mock`). Pick a demo persona or enter a username + follower
//!   count; the page continues to the OAuth callback with a code encoding the choice.
//! - `GET /api/v1/dev/payments/{order_id}` and `POST …/complete`: the mock checkout
//!   (only with `PAYMENT_PROVIDER=mock`). The page shows the order with **Pay** / **Fail**
//!   buttons; its form is signed, and completing it goes through the same verified
//!   "apply outcome" path as a real provider.
//!
//! Test tooling, development and test only (404 in staging and production, even with
//! `ALLOW_MOCK_PROVIDERS=true`):
//!
//! - `POST /api/v1/dev/jobs/{job}/run`: runs a background job now and returns its report.
//! - `POST /api/v1/dev/deals/{id}/force-expire`: makes an open offer due for expiry, so
//!   e2e tests can run `expire_offers` right away (participants or admins).
//! - `POST /api/v1/dev/deals/{id}/backdate-payment-due`: makes payment overdue (due
//!   yesterday), so e2e tests can run `payment_reminders` right away.

use std::fmt::Write as _;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::header::{CONTENT_SECURITY_POLICY, LOCATION};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use domain::Paisa;
use domain::billing::PaymentMethod;
use domain::catalog;
use integrations::instagram::{MOCK_PERSONAS, MockLogin, MockPersona, MockStyle};
use integrations::{AccountType, MockPaymentProvider, PaymentError};
use serde::Deserialize;
use url::Url;
use utoipa::IntoParams;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::billing;
use crate::config::ProviderMode;
use crate::emails::escape_html as h;
use crate::error::{AppError, Conflict, Forbidden, Problem};
use crate::extract::Json;
use crate::jobs::{self, Job, JobReport};
use crate::repo;
use crate::repo::orders::OrderWithBuyer;
use crate::routes::payments::{self, CallbackResult};
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(mock_instagram_authorize))
        .routes(routes!(mock_payment_page))
        .routes(routes!(mock_payment_complete))
        .routes(routes!(run_job))
        .routes(routes!(force_expire_offer))
        .routes(routes!(backdate_payment_due))
}

/// Job triggers and deal time travel exist only in development and test environments
/// (never in staging or production, even with `ALLOW_MOCK_PROVIDERS=true`).
fn dev_tools_enabled(state: &AppState) -> bool {
    !state.config.app_env.is_deployed()
}

/// The mock consent page and mock checkout are served wherever the mock providers may
/// run: always in development and test, and on a staging/production demo deployment
/// only with `ALLOW_MOCK_PROVIDERS=true` (startup refuses a mock provider there
/// without it, so this is defense in depth). Each page also needs its provider in mock
/// mode.
fn mock_pages_enabled(state: &AppState) -> bool {
    state.config.mock_providers_allowed()
}

// ---------------------------------------------------------------- mock Instagram

#[derive(Debug, Default, Deserialize, IntoParams)]
pub struct AuthorizeQuery {
    /// OAuth state from `start` (passed through to the callback).
    pub state: Option<String>,
    /// Must be the configured callback when present.
    pub redirect_uri: Option<String>,
    /// Custom account: username (submitting the form).
    pub username: Option<String>,
    /// Custom account: follower count.
    pub followers: Option<String>,
    /// Custom account: `BUSINESS`, `MEDIA_CREATOR` or `PERSONAL`.
    pub account_type: Option<String>,
    /// Custom account: `natural`, `bought_followers` or `bot_likes`.
    pub style: Option<String>,
}

fn valid_state(state: &str) -> bool {
    (1..=128).contains(&state.len())
        && state
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Mock Instagram consent page (development, or a demo deployment).
///
/// 404 unless `INSTAGRAM_PROVIDER=mock` where mock providers may run (development, or
/// `ALLOW_MOCK_PROVIDERS=true`). With `username` (the custom form) it redirects
/// straight to the callback.
#[utoipa::path(
    get,
    path = "/api/v1/dev/instagram/authorize",
    tag = "dev",
    params(AuthorizeQuery),
    responses(
        (status = 200, description = "Consent page", content_type = "text/html", body = String),
        (status = 302, description = "Custom account chosen: on to the callback",
            headers(("Location" = String, description = "Callback with `code` and `state`"))),
        (status = 400, description = "Missing/invalid `state` or a foreign `redirect_uri`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not available here", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn mock_instagram_authorize(
    State(state): State<AppState>,
    Query(query): Query<AuthorizeQuery>,
) -> Result<Response, AppError> {
    if !mock_pages_enabled(&state) || state.config.instagram.provider != ProviderMode::Mock {
        return Err(AppError::NotFound);
    }
    let callback = &state.config.instagram.redirect_uri;
    if query
        .redirect_uri
        .as_deref()
        .is_some_and(|uri| uri != callback.as_str())
    {
        return Err(AppError::BadRequest(
            "redirect_uri does not match the configured Instagram callback.".to_owned(),
        ));
    }
    let oauth_state = query
        .state
        .as_deref()
        .filter(|s| valid_state(s))
        .ok_or_else(|| AppError::BadRequest("Missing or invalid OAuth state.".to_owned()))?;

    let mut form = CustomForm::default();
    let mut error = None;
    if let Some(username) = query.username.as_deref() {
        form = CustomForm {
            username: username.to_owned(),
            followers: query.followers.clone().unwrap_or_default(),
            account_type: query.account_type.clone().unwrap_or_default(),
            style: query.style.clone().unwrap_or_default(),
        };
        match form.login() {
            Ok(login) => {
                let location =
                    callback_url(callback, &[("code", &login.code()), ("state", oauth_state)]);
                return Ok((StatusCode::FOUND, [(LOCATION, location)]).into_response());
            }
            Err(message) => error = Some(message),
        }
    }

    let page = render_page(callback, oauth_state, &form, error);
    let csp = format!(
        "default-src 'none'; style-src 'unsafe-inline'; form-action 'self' {}; base-uri 'none'; frame-ancestors 'none'",
        callback.origin().ascii_serialization()
    );
    let csp = HeaderValue::from_str(&csp).unwrap_or_else(|_| {
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'")
    });
    let headers: [(HeaderName, HeaderValue); 1] = [(CONTENT_SECURITY_POLICY, csp)];
    Ok((headers, Html(page)).into_response())
}

/// Values of the custom-account form (as typed, for redisplay).
#[derive(Debug, Default)]
struct CustomForm {
    username: String,
    followers: String,
    account_type: String,
    style: String,
}

impl CustomForm {
    fn login(&self) -> Result<MockLogin, &'static str> {
        let followers: u64 = self
            .followers
            .trim()
            .replace([',', '_'], "")
            .parse()
            .map_err(|_| "Enter the follower count as a whole number.")?;
        let account_type =
            AccountType::parse(&self.account_type).unwrap_or(AccountType::MediaCreator);
        let style = MockStyle::parse(self.style.trim()).unwrap_or(MockStyle::Natural);
        MockLogin::new(&self.username, followers, account_type, style).ok_or(
            "Use a valid Instagram username (letters, numbers, dots, underscores; up to 30) and at most 10,000,000 followers.",
        )
    }
}

fn callback_url(callback: &Url, pairs: &[(&str, &str)]) -> String {
    let mut url = callback.clone();
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
    }
    url.into()
}

/// `12400` → `12.4k`.
fn compact(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => {
            let tenths = n / 100;
            if tenths.is_multiple_of(10) {
                format!("{}k", tenths / 10)
            } else {
                format!("{}.{}k", tenths / 10, tenths % 10)
            }
        }
        _ => format!("{}.{}M", n / 1_000_000, n / 100_000 % 10),
    }
}

fn persona_card(callback: &Url, oauth_state: &str, persona: &MockPersona) -> String {
    let href = callback_url(
        callback,
        &[("code", &persona.login().code()), ("state", oauth_state)],
    );
    let initial = persona.name.chars().next().unwrap_or('?');
    let (style_class, style_label) = match persona.style {
        MockStyle::Natural => ("ok", "Looks genuine"),
        MockStyle::BoughtFollowers => ("warn", "Bought followers"),
        MockStyle::BotLikes => ("warn", "Bot likes"),
    };
    let type_class = if persona.account_type == AccountType::Personal {
        "personal"
    } else {
        ""
    };
    format!(
        r#"<a class="card" href="{href}">
  <div class="row"><span class="avatar" aria-hidden="true">{initial}</span>
    <span><span class="handle">@{username}</span><br><span class="muted">{name}</span></span></div>
  <p class="muted">{niche} &middot; {city} &middot; {followers} followers</p>
  <div class="badges"><span class="badge {type_class}">{account_type}</span><span class="badge {style_class}">{style_label}</span></div>
</a>"#,
        href = h(&href),
        initial = h(&initial.to_string()),
        username = h(persona.username),
        name = h(persona.name),
        niche = h(persona.niche),
        city = h(persona.city),
        followers = compact(persona.followers),
        account_type = h(persona.account_type.as_str()),
    )
}

fn option_tags(options: &[(&str, &str)], selected: &str) -> String {
    let mut out = String::new();
    for (value, label) in options {
        let sel = if *value == selected { " selected" } else { "" };
        let _ = write!(
            out,
            r#"<option value="{}"{sel}>{}</option>"#,
            h(value),
            h(label)
        );
    }
    out
}

fn render_page(
    callback: &Url,
    oauth_state: &str,
    form: &CustomForm,
    error: Option<&str>,
) -> String {
    let cards: String = MOCK_PERSONAS
        .iter()
        .map(|p| persona_card(callback, oauth_state, p))
        .collect();
    let error = error
        .map(|message| format!(r#"<div class="error" role="alert">{}</div>"#, h(message)))
        .unwrap_or_default();
    let types = option_tags(
        &[
            ("MEDIA_CREATOR", "Creator"),
            ("BUSINESS", "Business"),
            ("PERSONAL", "Personal"),
        ],
        if form.account_type.is_empty() {
            "MEDIA_CREATOR"
        } else {
            &form.account_type
        },
    );
    let styles: Vec<(&str, &str)> = MockStyle::ALL
        .iter()
        .map(|s| (s.as_str(), s.label()))
        .collect();
    let styles = option_tags(
        &styles,
        if form.style.is_empty() {
            "natural"
        } else {
            &form.style
        },
    );
    let cancel = callback_url(
        callback,
        &[
            ("error", "access_denied"),
            ("error_reason", "user_denied"),
            ("error_description", "The user denied your request."),
            ("state", oauth_state),
        ],
    );
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>Mock Instagram sign-in | CollabSeal test mode</title>
<style>{CSS}</style>
</head>
<body>
<main>
  <span class="tag">Test mode</span>
  <h1>Continue with Instagram (mock)</h1>
  <p class="lead">No real Instagram here. Pick a demo account, or make your own below. Stats are generated from the username, so the same account always looks the same.</p>
  {error}
  <div class="grid">{cards}</div>
  <section>
    <h2>Custom account</h2>
    <form method="get" action="">
      <input type="hidden" name="state" value="{state}">
      <input type="hidden" name="redirect_uri" value="{redirect_uri}">
      <label>Username<input name="username" value="{username}" placeholder="your.handle" maxlength="31" required autocomplete="off"></label>
      <label>Followers<input name="followers" value="{followers}" placeholder="8500" inputmode="numeric" required></label>
      <label>Account type<select name="account_type">{types}</select></label>
      <label>Engagement<select name="style">{styles}</select></label>
      <button type="submit">Continue</button>
    </form>
  </section>
  <a class="cancel" href="{cancel}">Cancel (deny access)</a>
</main>
</body>
</html>
"#,
        state = h(oauth_state),
        redirect_uri = h(callback.as_str()),
        username = h(&form.username),
        followers = h(&form.followers),
        cancel = h(&cancel),
    )
}

const CSS: &str = r#"
:root{--ink:#0b0a10;--cream:#f5f0e6;--pink:#ff5cc8;--volt:#d4ff3a;--chai:#ff9a3c;--lilac:#b9a8ff}
*{box-sizing:border-box}
body{margin:0;background:var(--cream);color:var(--ink);font:16px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
main{max-width:980px;margin:0 auto;padding:32px 16px 64px}
.tag{display:inline-block;border:2px solid var(--ink);background:var(--volt);font-weight:800;font-size:12px;padding:2px 10px;border-radius:999px;text-transform:uppercase;letter-spacing:.04em}
h1{font-size:clamp(26px,5vw,38px);line-height:1.1;margin:14px 0 8px}
h2{font-size:22px;margin:0 0 12px}
.lead{margin:0 0 24px;max-width:62ch}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(260px,1fr));gap:16px}
.card{display:block;background:#fff;border:3px solid var(--ink);border-radius:16px;padding:16px;color:inherit;text-decoration:none;box-shadow:4px 4px 0 var(--ink);transition:transform .1s,box-shadow .1s}
.card:hover,.card:focus-visible{transform:translate(-2px,-2px);box-shadow:6px 6px 0 var(--ink);outline:none}
.card p{margin:10px 0 0}
.row{display:flex;align-items:center;gap:12px}
.avatar{flex:none;width:48px;height:48px;border:3px solid var(--ink);border-radius:50%;display:grid;place-items:center;font-weight:800;font-size:20px;background:var(--pink)}
.handle{font-weight:800}
.muted{color:#4d4857;font-size:14px}
.badges{display:flex;flex-wrap:wrap;gap:6px;margin-top:12px}
.badge{border:2px solid var(--ink);border-radius:999px;padding:1px 8px;font-size:12px;font-weight:800;background:var(--cream)}
.badge.ok{background:var(--volt)}.badge.warn{background:var(--chai)}.badge.personal{background:var(--lilac)}
section{margin-top:40px}
form{background:#fff;border:3px solid var(--ink);border-radius:16px;padding:20px;box-shadow:4px 4px 0 var(--ink);display:grid;gap:14px;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));align-items:end}
label{display:grid;gap:6px;font-weight:800;font-size:14px}
input,select{font:inherit;font-weight:400;padding:10px 12px;border:2px solid var(--ink);border-radius:10px;background:var(--cream);color:var(--ink);width:100%}
button{font:inherit;font-weight:800;padding:11px 16px;border:3px solid var(--ink);border-radius:12px;background:var(--pink);color:var(--ink);cursor:pointer;box-shadow:3px 3px 0 var(--ink)}
button:active{transform:translate(2px,2px);box-shadow:1px 1px 0 var(--ink)}
.error{border:3px solid var(--ink);background:#ffc9c9;border-radius:12px;padding:12px 16px;margin-bottom:20px;font-weight:800}
.cancel{display:inline-block;margin-top:28px;color:var(--ink);font-weight:800}
"#;

// ---------------------------------------------------------------- mock payments

/// The mock checkout, when it may be served: `PAYMENT_PROVIDER=mock` where mock
/// providers may run (development, or `ALLOW_MOCK_PROVIDERS=true`).
fn mock_checkout(state: &AppState) -> Option<&MockPaymentProvider> {
    if mock_pages_enabled(state) {
        state.payments.mock_checkout()
    } else {
        None
    }
}

/// Mock checkout page (development, or a demo deployment).
///
/// Shows the order (product, amount, method) with **Pay** and **Fail** buttons. The
/// buttons post a signed form to `POST /api/v1/dev/payments/{order_id}/complete`. 404
/// unless `PAYMENT_PROVIDER=mock` where mock providers may run (development, or
/// `ALLOW_MOCK_PROVIDERS=true`), and for unknown orders.
#[utoipa::path(
    get,
    path = "/api/v1/dev/payments/{order_id}",
    tag = "dev",
    params(("order_id" = Uuid, Path, description = "Order id from `POST /billing/checkout`")),
    responses(
        (status = 200, description = "Mock checkout page", content_type = "text/html", body = String),
        (status = 404, description = "Unknown order, or not available here", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn mock_payment_page(
    State(state): State<AppState>,
    Path(order_id): Path<String>,
) -> Result<Response, AppError> {
    let mock = mock_checkout(&state).ok_or(AppError::NotFound)?;
    let id = Uuid::parse_str(&order_id).map_err(|_| AppError::NotFound)?;
    let order = repo::orders::with_buyer(&state.db, id)
        .await?
        .filter(|order| order.provider == integrations::ProviderName::Mock.as_str())
        .ok_or(AppError::NotFound)?;
    let back = billing::billing_url(&state.config, &order.role, order.id);
    let page = render_payment_page(&order, &mock.sign(order.id), &back);
    let csp = format!(
        "default-src 'none'; style-src 'unsafe-inline'; form-action 'self' {}; base-uri 'none'; frame-ancestors 'none'",
        state.config.app_origin()
    );
    let csp = HeaderValue::from_str(&csp).unwrap_or_else(|_| {
        HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'")
    });
    let headers: [(HeaderName, HeaderValue); 1] = [(CONTENT_SECURITY_POLICY, csp)];
    Ok((headers, Html(page)).into_response())
}

/// Mock checkout result (development only).
///
/// The mock page's form: `order_id`, `amount_paisa`, `result` (`paid` or `failed`) and
/// `signature` (HMAC of the order id). The signature is checked in constant time, the
/// payload is stored in `payment_events`, and the result is applied like a real
/// provider's (idempotent; the amount must match the order). Then `303` to
/// `/{role}/billing?order={id}`. Exempt from the CSRF origin check: the signature is the
/// proof that the form came from the mock page.
#[utoipa::path(
    post,
    path = "/api/v1/dev/payments/{order_id}/complete",
    tag = "dev",
    params(("order_id" = Uuid, Path, description = "Order id")),
    request_body(
        content = String,
        content_type = "application/x-www-form-urlencoded",
        description = "`order_id`, `amount_paisa`, `result` (`paid`/`failed`), `signature`"
    ),
    responses(
        (status = 303, description = "Applied: on to the buyer's billing page",
            headers(("Location" = String, description = "`{APP_BASE_URL}/{role}/billing?order={id}`"))),
        (status = 400, description = "`bad_request`: not a form, or missing/inconsistent fields", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden`: missing or wrong signature (nothing applied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Unknown order, or not available here", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn mock_payment_complete(
    State(state): State<AppState>,
    Path(order_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, AppError> {
    let mock = mock_checkout(&state).ok_or(AppError::NotFound)?;
    let id = Uuid::parse_str(&order_id).map_err(|_| AppError::NotFound)?;
    let request = payments::parse_form(&headers, &body)?;
    let form_id = request
        .get("order_id")
        .and_then(|raw| Uuid::parse_str(raw).ok());
    if form_id != Some(id) {
        return Err(AppError::BadRequest(
            "The form is for another order.".to_owned(),
        ));
    }
    match payments::handle_callback(&state, mock, &request).await? {
        CallbackResult::Applied(applied) => Ok(payments::see_billing(&state, &applied.order)),
        CallbackResult::Unconfirmed(order) => Ok(payments::see_billing(&state, &order)),
        CallbackResult::UnknownOrder => Err(AppError::NotFound),
        CallbackResult::Rejected(PaymentError::InvalidSignature) => {
            Err(AppError::Forbidden(Forbidden::NotAllowed))
        }
        CallbackResult::Rejected(error) => Err(AppError::BadRequest(format!(
            "The mock checkout form is incomplete ({error})."
        ))),
    }
}

fn render_payment_page(order: &OrderWithBuyer, signature: &str, back: &str) -> String {
    let product = catalog::product(&order.product).map_or(order.product.as_str(), |p| p.label_en);
    let method = PaymentMethod::parse(&order.method).map_or(order.method.as_str(), |m| m.label());
    let amount = Paisa::new(order.amount_paisa).to_string();
    let action = format!("/api/v1/dev/payments/{}/complete", order.id);
    let body = if order.status == "paid" {
        format!(
            r#"<p class="note" role="status">This order is already paid.</p>
  <a class="back" href="{back}">Back to billing</a>"#,
            back = h(back),
        )
    } else {
        let retry = if order.status == "failed" {
            r#"<p class="note" role="status">The last attempt failed. You can try again.</p>"#
        } else {
            ""
        };
        format!(
            r#"{retry}
  <form method="post" action="{action}">
    <input type="hidden" name="order_id" value="{id}">
    <input type="hidden" name="amount_paisa" value="{amount_paisa}">
    <input type="hidden" name="signature" value="{signature}">
    <div class="buttons">
      <button type="submit" name="result" value="paid" class="pay">Pay {amount}</button>
      <button type="submit" name="result" value="failed" class="fail">Fail</button>
    </div>
  </form>
  <a class="back" href="{back}">Cancel and go back</a>"#,
            action = h(&action),
            id = h(&order.id.to_string()),
            amount_paisa = order.amount_paisa,
            signature = h(signature),
            amount = h(&amount),
            back = h(back),
        )
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>Mock checkout | CollabSeal test mode</title>
<style>{PAY_CSS}</style>
</head>
<body>
<main>
  <span class="tag">Test mode</span>
  <h1>Mock checkout</h1>
  <p class="lead">No real money moves here. Pay credits the order right away; Fail marks it failed.</p>
  <dl>
    <dt>Product</dt><dd>{product}</dd>
    <dt>Amount</dt><dd class="amount">{amount}</dd>
    <dt>Method</dt><dd>{method}</dd>
    <dt>Order</dt><dd class="mono">{id}</dd>
  </dl>
  {body}
</main>
</body>
</html>
"#,
        product = h(product),
        amount = h(&amount),
        method = h(method),
        id = h(&order.id.to_string()),
    )
}

const PAY_CSS: &str = r#"
:root{--ink:#0b0a10;--cream:#f5f0e6;--pink:#ff5cc8;--volt:#d4ff3a;--chai:#ff9a3c}
*{box-sizing:border-box}
body{margin:0;background:var(--cream);color:var(--ink);font:16px/1.5 system-ui,-apple-system,"Segoe UI",Roboto,sans-serif}
main{max-width:520px;margin:0 auto;padding:32px 16px 64px}
.tag{display:inline-block;border:2px solid var(--ink);background:var(--volt);font-weight:800;font-size:12px;padding:2px 10px;border-radius:999px;text-transform:uppercase;letter-spacing:.04em}
h1{font-size:clamp(26px,6vw,36px);line-height:1.1;margin:14px 0 8px}
.lead{margin:0 0 20px}
dl{background:#fff;border:3px solid var(--ink);border-radius:16px;padding:16px 20px;box-shadow:4px 4px 0 var(--ink);display:grid;grid-template-columns:auto 1fr;gap:8px 16px;margin:0 0 20px}
dt{font-weight:800}
dd{margin:0;overflow-wrap:anywhere}
.amount{font-weight:800;font-size:20px}
.mono{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13px}
.buttons{display:flex;gap:12px;flex-wrap:wrap}
button{font:inherit;font-weight:800;padding:12px 18px;border:3px solid var(--ink);border-radius:12px;color:var(--ink);cursor:pointer;box-shadow:3px 3px 0 var(--ink)}
button:active{transform:translate(2px,2px);box-shadow:1px 1px 0 var(--ink)}
.pay{background:var(--volt);flex:1}
.fail{background:var(--chai)}
.note{border:3px solid var(--ink);background:#fff;border-radius:12px;padding:12px 16px;font-weight:800}
.back{display:inline-block;margin-top:20px;color:var(--ink);font-weight:800}
"#;

// ---------------------------------------------------------------- jobs

/// Run a background job now (development and test only).
///
/// Takes the job's advisory lock like the scheduler does (`ran: false` if another run
/// holds it). Jobs: `expire_offers`, `instagram_sync`, `pass_reminders`,
/// `payment_reminders`.
#[utoipa::path(
    post,
    path = "/api/v1/dev/jobs/{job}/run",
    tag = "dev",
    params(("job" = String, Path, description = "Job name", example = "instagram_sync")),
    responses(
        (status = 200, description = "Job report", body = JobReport),
        (status = 404, description = "Unknown job, or not available here", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn run_job(
    State(state): State<AppState>,
    Path(job): Path<String>,
) -> Result<Json<JobReport>, AppError> {
    if !dev_tools_enabled(&state) {
        return Err(AppError::NotFound);
    }
    let job = Job::from_name(&job).ok_or(AppError::NotFound)?;
    Ok(Json(jobs::run(&state, job).await?))
}

// ---------------------------------------------------------------- deals

/// Make an open offer due for expiry (development and test only).
///
/// Sets `expires_at` to one second ago; the next `expire_offers` run (or
/// `POST /api/v1/dev/jobs/expire_offers/run`) then expires it and refunds the Spark.
/// For the deal's brand or creator, or an admin.
#[utoipa::path(
    post,
    path = "/api/v1/dev/deals/{id}/force-expire",
    tag = "dev",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 204, description = "The offer is now past its expiry"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not available here, no such deal, or not the caller's", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not an open offer", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn force_expire_offer(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    if !dev_tools_enabled(&state) {
        return Err(AppError::NotFound);
    }
    let id = dev_deal_access(&state, &user, &id).await?;
    if !repo::deals::force_expire(&state.db, id).await? {
        return Err(AppError::Conflict(Conflict::InvalidState));
    }
    tracing::info!(deal_id = %id, "offer forced past its expiry (dev)");
    Ok(StatusCode::NO_CONTENT)
}

/// The deal id if `user` is its brand or creator, or an admin (404 otherwise, and for a
/// malformed id).
async fn dev_deal_access(state: &AppState, user: &AuthUser, id: &str) -> Result<Uuid, AppError> {
    let id = Uuid::parse_str(id).map_err(|_| AppError::NotFound)?;
    let (brand_id, creator_id, _) = repo::deals::parties(&state.db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let allowed = user.role == domain::Role::Admin || user.id == brand_id || user.id == creator_id;
    if allowed {
        Ok(id)
    } else {
        Err(AppError::NotFound)
    }
}

/// Make a deal's payment overdue (development and test only).
///
/// Sets `payment_due` to yesterday (Asia/Karachi), and `deadline` too when it was
/// later, for a deal that is `accepted`, `submitted` or `approved`. Once approved, the
/// next `payment_reminders` run (or `POST /api/v1/dev/jobs/payment_reminders/run`)
/// reminds the brand. For the deal's brand or creator, or an admin.
#[utoipa::path(
    post,
    path = "/api/v1/dev/deals/{id}/backdate-payment-due",
    tag = "dev",
    security(("session" = [])),
    params(("id" = Uuid, Path, description = "Deal id")),
    responses(
        (status = 204, description = "Payment is now overdue"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not available here, no such deal, or not the caller's", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`invalid_state`: the deal is not accepted, submitted or approved", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn backdate_payment_due(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    if !dev_tools_enabled(&state) {
        return Err(AppError::NotFound);
    }
    let id = dev_deal_access(&state, &user, &id).await?;
    let yesterday = crate::deals::karachi_today() - time::Duration::days(1);
    if !repo::deals::backdate_payment_due(&state.db, id, yesterday).await? {
        return Err(AppError::Conflict(Conflict::InvalidState));
    }
    tracing::info!(deal_id = %id, "payment due date moved to yesterday (dev)");
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_counts() {
        assert_eq!(compact(950), "950");
        assert_eq!(compact(4_300), "4.3k");
        assert_eq!(compact(12_000), "12k");
        assert_eq!(compact(46_050), "46k");
        assert_eq!(compact(2_500_000), "2.5M");
    }

    #[test]
    fn state_tokens() {
        assert!(valid_state("abcDEF012-_"));
        assert!(!valid_state(""));
        assert!(!valid_state("a b"));
        assert!(!valid_state("<script>"));
        assert!(!valid_state(&"a".repeat(129)));
    }

    #[test]
    fn page_escapes_everything() {
        let callback = Url::parse("http://localhost:3000/api/v1/auth/instagram/callback").unwrap();
        let form = CustomForm {
            username: "\"><script>alert(1)</script>".into(),
            followers: "<b>".into(),
            account_type: "\"x".into(),
            style: String::new(),
        };
        let page = render_page(&callback, "state_1", &form, Some("<i>bad</i>"));
        assert!(!page.contains("<script>alert"));
        assert!(!page.contains("<b>"));
        assert!(!page.contains("<i>bad"));
        assert!(page.contains("&lt;script&gt;"));
        assert!(page.contains(
            "code=mock-v1%3AMEDIA_CREATOR%3A12400%3Anatural%3Asana.styles&amp;state=state_1"
        ));
        assert!(!page.contains('\u{2014}'));
    }

    #[test]
    fn payment_page_escapes_and_signs() {
        let order = OrderWithBuyer {
            id: Uuid::nil(),
            user_id: Uuid::nil(),
            role: "brand".into(),
            product: "spark_5".into(),
            amount_paisa: 49_900,
            method: "jazzcash".into(),
            provider: "mock".into(),
            status: "pending".into(),
            created_at: time::OffsetDateTime::UNIX_EPOCH,
        };
        let page = render_payment_page(
            &order,
            "ab\"><script>",
            "http://l/brand/billing?order=1&x=<y>",
        );
        assert!(page.contains("5 Sparks"));
        assert!(page.contains("Rs 499"));
        assert!(!page.contains("Rs 499.00"));
        assert!(page.contains("JazzCash"));
        assert!(page.contains(r#"name="amount_paisa" value="49900""#));
        assert!(page.contains("ab&quot;&gt;&lt;script&gt;"));
        assert!(!page.contains("<script>"));
        assert!(page.contains("order=1&amp;x=&lt;y&gt;"));
        assert!(!page.contains('\u{2014}'));
        let paid = render_payment_page(
            &OrderWithBuyer {
                status: "paid".into(),
                ..order
            },
            "sig",
            "http://l/b",
        );
        assert!(paid.contains("already paid"));
        assert!(!paid.contains("<form"));
    }

    #[test]
    fn custom_form_validation() {
        let ok = CustomForm {
            username: "@New.Creator".into(),
            followers: "8,500".into(),
            account_type: "BUSINESS".into(),
            style: "bot_likes".into(),
        }
        .login()
        .unwrap();
        assert_eq!(ok.code(), "mock-v1:BUSINESS:8500:bot_likes:new.creator");
        let bad = CustomForm {
            username: "has space".into(),
            followers: "100".into(),
            ..CustomForm::default()
        };
        assert!(bad.login().is_err());
        let bad = CustomForm {
            username: "ok".into(),
            followers: "lots".into(),
            ..CustomForm::default()
        };
        assert!(bad.login().is_err());
    }
}
