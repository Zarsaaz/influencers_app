//! Development gateway (SPEC §7): checkout sends the buyer to the API's own mock page
//! (`{APP_BASE_URL}/api/v1/dev/payments/{order_id}`), which shows the amount with
//! **Pay** / **Fail** buttons. The page's form carries a signature (HMAC-SHA256 of the
//! order id with a key the API derives from `TOKEN_ENCRYPTION_KEY`), so only forms the
//! API rendered can complete an order.
//!
//! Form fields posted back: `order_id`, `amount_paisa` (as shown on the page; the API
//! compares it with the order), `result` (`paid` or `failed`) and `signature`.

use std::fmt;

use async_trait::async_trait;
use domain::Paisa;
use hmac::{Hmac, Mac as _};
use sha2::Sha256;
use url::Url;
use uuid::Uuid;

use super::{
    CallbackRequest, CheckoutAction, HttpMethod, Order, Outcome, OutcomeStatus, PaymentError,
    PaymentProvider, ProviderName,
};

type HmacSha256 = Hmac<Sha256>;

/// Failure reason recorded when the buyer presses **Fail**.
pub const MOCK_DECLINED_REASON: &str = "Payment declined on the mock checkout page.";

#[derive(Clone)]
pub struct MockPaymentProvider {
    /// `{APP_BASE_URL}/api/v1/dev/payments` (the order id is appended).
    page_base: String,
    signing_key: [u8; 32],
}

impl fmt::Debug for MockPaymentProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockPaymentProvider")
            .field("page_base", &self.page_base)
            .finish_non_exhaustive()
    }
}

impl MockPaymentProvider {
    /// `page_base` is the mock page URL without the order id; `signing_key` must be
    /// derived for this purpose only (never the raw master key).
    pub fn new(page_base: &Url, signing_key: [u8; 32]) -> Self {
        Self {
            page_base: page_base.as_str().trim_end_matches('/').to_owned(),
            signing_key,
        }
    }

    fn mac(&self) -> HmacSha256 {
        // HMAC takes keys of any length; 32 bytes can never fail.
        <HmacSha256 as hmac::KeyInit>::new_from_slice(&self.signing_key)
            .unwrap_or_else(|_| unreachable!("HMAC accepts any key length"))
    }

    /// Lowercase hex HMAC-SHA256 of the order id (hyphenated form).
    pub fn sign(&self, order_id: Uuid) -> String {
        let mut mac = self.mac();
        mac.update(order_id.hyphenated().to_string().as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    /// Constant-time check of a signature from [`Self::sign`].
    pub fn verify(&self, order_id: Uuid, signature: &str) -> bool {
        let Ok(tag) = hex::decode(signature.trim()) else {
            return false;
        };
        let mut mac = self.mac();
        mac.update(order_id.hyphenated().to_string().as_bytes());
        mac.verify_slice(&tag).is_ok()
    }

    /// The mock checkout page for `order_id`.
    pub fn page_url(&self, order_id: Uuid) -> Result<Url, url::ParseError> {
        Url::parse(&format!("{}/{}", self.page_base, order_id.hyphenated()))
    }

    /// Provider transaction id of a mock payment (one per order).
    pub fn txn_id(order_id: Uuid) -> String {
        format!("mock_{}", order_id.simple())
    }
}

#[async_trait]
impl PaymentProvider for MockPaymentProvider {
    fn name(&self) -> ProviderName {
        ProviderName::Mock
    }

    async fn checkout(&self, order: &Order) -> Result<CheckoutAction, PaymentError> {
        if order.amount <= Paisa::ZERO {
            return Err(PaymentError::Checkout("amount must be positive".into()));
        }
        let url = self
            .page_url(order.id)
            .map_err(|e| PaymentError::Checkout(format!("bad mock page URL: {e}")))?;
        Ok(CheckoutAction {
            method: HttpMethod::Get,
            url,
            fields: None,
        })
    }

    async fn verify_callback(&self, request: &CallbackRequest) -> Result<Outcome, PaymentError> {
        if let Some(field) = request.repeated_field() {
            return Err(PaymentError::Malformed(format!("`{field}` is repeated")));
        }
        let order_id = request
            .get("order_id")
            .and_then(|raw| Uuid::parse_str(raw.trim()).ok())
            .ok_or_else(|| PaymentError::Malformed("missing or invalid `order_id`".into()))?;
        let signature = request
            .get("signature")
            .ok_or(PaymentError::InvalidSignature)?;
        if !self.verify(order_id, signature) {
            return Err(PaymentError::InvalidSignature);
        }
        let amount = request
            .get("amount_paisa")
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .map(Paisa::new)
            .ok_or_else(|| PaymentError::Malformed("missing or invalid `amount_paisa`".into()))?;
        let status = match request.get("result") {
            Some("paid") => OutcomeStatus::Paid,
            Some("failed") => OutcomeStatus::Failed {
                reason: MOCK_DECLINED_REASON.to_owned(),
            },
            _ => {
                return Err(PaymentError::Malformed(
                    "`result` must be paid or failed".into(),
                ));
            }
        };
        Ok(Outcome {
            order_id,
            provider_txn_id: Self::txn_id(order_id),
            status,
            amount,
            raw: request.to_json(),
        })
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn provider() -> MockPaymentProvider {
        MockPaymentProvider::new(
            &Url::parse("http://localhost:3000/api/v1/dev/payments/").unwrap(),
            [9_u8; 32],
        )
    }

    fn order(amount: i64) -> Order {
        Order {
            id: Uuid::parse_str("019ad000-0000-7000-8000-000000000001").unwrap(),
            amount: Paisa::new(amount),
            description: "5 Sparks".into(),
            created_at: OffsetDateTime::UNIX_EPOCH,
        }
    }

    fn form(pairs: &[(&str, &str)]) -> CallbackRequest {
        CallbackRequest {
            fields: pairs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    #[tokio::test]
    async fn checkout_points_at_the_mock_page() {
        let action = provider().checkout(&order(49_900)).await.unwrap();
        assert_eq!(action.method, HttpMethod::Get);
        assert_eq!(
            action.url.as_str(),
            "http://localhost:3000/api/v1/dev/payments/019ad000-0000-7000-8000-000000000001"
        );
        assert_eq!(action.fields, None);
        assert!(provider().checkout(&order(0)).await.is_err());
    }

    #[test]
    fn signatures_are_keyed_and_per_order() {
        let p = provider();
        let id = order(1).id;
        let sig = p.sign(id);
        assert_eq!(sig.len(), 64);
        assert!(p.verify(id, &sig));
        assert!(p.verify(id, &sig.to_uppercase()));
        assert!(!p.verify(Uuid::nil(), &sig));
        assert!(!p.verify(id, "zz"));
        assert!(!p.verify(id, ""));
        let other = MockPaymentProvider::new(
            &Url::parse("http://localhost:3000/api/v1/dev/payments").unwrap(),
            [8_u8; 32],
        );
        assert!(!other.verify(id, &sig));
        assert!(!format!("{p:?}").contains("[9"));
    }

    #[tokio::test]
    async fn verify_callback_reads_the_form() {
        let p = provider();
        let id = order(1).id.to_string();
        let sig = p.sign(order(1).id);
        let paid = p
            .verify_callback(&form(&[
                ("order_id", &id),
                ("amount_paisa", "49900"),
                ("result", "paid"),
                ("signature", &sig),
            ]))
            .await
            .unwrap();
        assert_eq!(paid.order_id, order(1).id);
        assert_eq!(paid.status, OutcomeStatus::Paid);
        assert_eq!(paid.amount, Paisa::new(49_900));
        assert_eq!(
            paid.provider_txn_id,
            "mock_019ad000000070008000000000000001"
        );
        assert_eq!(paid.raw["result"], "paid");

        let failed = p
            .verify_callback(&form(&[
                ("order_id", &id),
                ("amount_paisa", "49900"),
                ("result", "failed"),
                ("signature", &sig),
            ]))
            .await
            .unwrap();
        assert_eq!(
            failed.status,
            OutcomeStatus::Failed {
                reason: MOCK_DECLINED_REASON.into()
            }
        );

        for bad in [
            form(&[
                ("order_id", &id),
                ("amount_paisa", "49900"),
                ("result", "paid"),
            ]),
            form(&[
                ("order_id", &id),
                ("amount_paisa", "49900"),
                ("result", "paid"),
                ("signature", &"0".repeat(64)),
            ]),
        ] {
            assert!(matches!(
                p.verify_callback(&bad).await,
                Err(PaymentError::InvalidSignature)
            ));
        }
        for bad in [
            form(&[
                ("amount_paisa", "1"),
                ("result", "paid"),
                ("signature", &sig),
            ]),
            form(&[("order_id", &id), ("result", "paid"), ("signature", &sig)]),
            form(&[
                ("order_id", &id),
                ("amount_paisa", "1"),
                ("result", "maybe"),
                ("signature", &sig),
            ]),
            form(&[
                ("order_id", &id),
                ("order_id", &id),
                ("amount_paisa", "1"),
                ("result", "paid"),
                ("signature", &sig),
            ]),
        ] {
            assert!(matches!(
                p.verify_callback(&bad).await,
                Err(PaymentError::Malformed(_))
            ));
        }
    }
}
