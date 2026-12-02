//! Payment providers (SPEC §7) behind one trait:
//!
//! - [`PaymentProvider::checkout`] turns an order into a [`CheckoutAction`]: where to
//!   send the buyer's browser (a plain GET redirect, or a POST form the web app
//!   auto-submits).
//! - [`PaymentProvider::verify_callback`] checks what the provider sent back (signature,
//!   order reference) and returns an [`Outcome`]. The API credits nothing without it, and
//!   still compares the amount with its own order before crediting.
//! - [`PaymentProvider::inquire`] asks the provider server to server what became of an
//!   order ([`Inquiry`]). A browser-delivered "paid" is only credited once the inquiry
//!   confirms it, and the `payment_reconcile` job uses it for orders left pending.
//!
//! Implementations: [`MockPaymentProvider`] (development: a local Pay / Fail page),
//! [`JazzCashProvider`] (hosted checkout, Page Redirection v1.1) and
//! [`UnavailablePaymentProvider`] (the easypaisa and card slots, until the owner has
//! merchant docs or an aggregator).

pub mod jazzcash;
pub mod mock;

use std::collections::HashSet;

use async_trait::async_trait;
use domain::Paisa;
use serde::Serialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

pub use jazzcash::{JazzCashConfig, JazzCashProvider};
pub use mock::MockPaymentProvider;

/// `orders.provider` / `payment_events.provider`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProviderName {
    Mock,
    JazzCash,
    Easypaisa,
    Card,
}

impl ProviderName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::JazzCash => "jazzcash",
            Self::Easypaisa => "easypaisa",
            Self::Card => "card",
        }
    }
}

/// The order a checkout is for. The amount always comes from the product catalog,
/// never from the client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub id: Uuid,
    pub amount: Paisa,
    /// Short human description, e.g. `5 Sparks`.
    pub description: String,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
}

/// Where the buyer goes next. A `Post` action carries form `fields` that the web app
/// renders as an auto-submitting form; a `Get` action is a plain redirect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutAction {
    pub method: HttpMethod,
    pub url: Url,
    pub fields: Option<Vec<(String, String)>>,
}

/// Field names never copied into stored payloads.
const REDACTED_FIELDS: [&str; 1] = ["pp_Password"];

/// A provider callback as received (form fields, in order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallbackRequest {
    pub fields: Vec<(String, String)>,
}

impl CallbackRequest {
    /// Parses an `application/x-www-form-urlencoded` body.
    pub fn from_form(body: &[u8]) -> Self {
        Self {
            fields: url::form_urlencoded::parse(body)
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect(),
        }
    }

    /// The value of `name` (the first one, if repeated).
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Like [`Self::get`], treating an empty value as missing.
    pub fn non_empty(&self, name: &str) -> Option<&str> {
        self.get(name).filter(|value| !value.is_empty())
    }

    /// The first field name that appears more than once, if any. Callbacks with
    /// repeated fields are refused: which value was signed would be ambiguous.
    pub fn repeated_field(&self) -> Option<&str> {
        let mut seen = HashSet::new();
        self.fields
            .iter()
            .map(|(key, _)| key.as_str())
            .find(|key| !seen.insert(*key))
    }

    /// The fields as a JSON object for `payment_events.payload` (secrets redacted,
    /// repeated fields become arrays).
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        for (key, value) in &self.fields {
            let value = if REDACTED_FIELDS.contains(&key.as_str()) {
                Value::String("[redacted]".to_owned())
            } else {
                Value::String(value.clone())
            };
            match object.get_mut(key) {
                Some(Value::Array(values)) => values.push(value),
                Some(existing) => {
                    let first = existing.take();
                    *existing = Value::Array(vec![first, value]);
                }
                None => {
                    object.insert(key.clone(), value);
                }
            }
        }
        Value::Object(object)
    }
}

/// The provider's own answer about an order, asked server to server.
#[derive(Debug, Clone, PartialEq)]
pub enum Inquiry {
    /// Final: paid or failed (the API still checks the amount against the order).
    Settled(Outcome),
    /// Not final yet, or the provider does not know the transaction (e.g. the buyer
    /// never finished the hosted page).
    Pending { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutcomeStatus {
    Paid,
    Failed { reason: String },
}

/// A verified provider result. The API still checks `amount` against the order.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub order_id: Uuid,
    /// The provider's transaction reference (unique per order attempt).
    pub provider_txn_id: String,
    pub status: OutcomeStatus,
    /// What the provider says was charged.
    pub amount: Paisa,
    /// The callback fields, for the audit log.
    pub raw: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum PaymentError {
    /// This method has no provider yet (503 `provider_unavailable`).
    #[error("payment provider unavailable")]
    Unavailable,
    /// The callback's signature is missing or wrong.
    #[error("callback signature is missing or invalid")]
    InvalidSignature,
    /// The callback is signed but incomplete or inconsistent.
    #[error("malformed callback: {0}")]
    Malformed(String),
    /// The checkout could not be built (e.g. the order has a non-positive amount).
    #[error("could not start checkout: {0}")]
    Checkout(String),
    /// The provider could not be reached or answered with an HTTP error (timeouts
    /// included): nothing is known, try again later.
    #[error("provider unreachable: {0}")]
    Transport(String),
}

#[async_trait]
pub trait PaymentProvider: Send + Sync + 'static {
    /// What goes into `orders.provider`.
    fn name(&self) -> ProviderName;

    async fn checkout(&self, order: &Order) -> Result<CheckoutAction, PaymentError>;

    async fn verify_callback(&self, request: &CallbackRequest) -> Result<Outcome, PaymentError>;

    /// Asks the provider (server to server) what became of `order`. Providers without
    /// such an API answer [`PaymentError::Unavailable`].
    async fn inquire(&self, _order: &Order) -> Result<Inquiry, PaymentError> {
        Err(PaymentError::Unavailable)
    }
}

/// A slot without a provider yet (easypaisa, card): every call is
/// [`PaymentError::Unavailable`].
#[derive(Debug, Clone, Copy)]
pub struct UnavailablePaymentProvider(pub ProviderName);

#[async_trait]
impl PaymentProvider for UnavailablePaymentProvider {
    fn name(&self) -> ProviderName {
        self.0
    }

    async fn checkout(&self, _order: &Order) -> Result<CheckoutAction, PaymentError> {
        Err(PaymentError::Unavailable)
    }

    async fn verify_callback(&self, _request: &CallbackRequest) -> Result<Outcome, PaymentError> {
        Err(PaymentError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn callback_requests_parse_forms() {
        let request = CallbackRequest::from_form(b"a=1&b=hello+world&c=&pp_Password=secret&a=2");
        assert_eq!(request.get("a"), Some("1"));
        assert_eq!(request.get("b"), Some("hello world"));
        assert_eq!(request.get("c"), Some(""));
        assert_eq!(request.non_empty("c"), None);
        assert_eq!(request.get("missing"), None);
        assert_eq!(request.repeated_field(), Some("a"));
        assert_eq!(
            request.to_json(),
            json!({"a": ["1", "2"], "b": "hello world", "c": "", "pp_Password": "[redacted]"})
        );
        assert_eq!(
            CallbackRequest::from_form(b"x=1&y=2").repeated_field(),
            None
        );
    }

    #[tokio::test]
    async fn unavailable_slots_refuse_everything() {
        let provider = UnavailablePaymentProvider(ProviderName::Easypaisa);
        assert_eq!(provider.name().as_str(), "easypaisa");
        let order = Order {
            id: Uuid::nil(),
            amount: Paisa::new(49_900),
            description: "5 Sparks".into(),
            created_at: OffsetDateTime::UNIX_EPOCH,
        };
        assert!(matches!(
            provider.checkout(&order).await,
            Err(PaymentError::Unavailable)
        ));
        assert!(matches!(
            provider.verify_callback(&CallbackRequest::default()).await,
            Err(PaymentError::Unavailable)
        ));
        assert!(matches!(
            provider.inquire(&order).await,
            Err(PaymentError::Unavailable)
        ));
    }
}
