//! Buying Sparks (prepaid credits). Only the mock exists in Phase 0; a live
//! Pakistani gateway (for example `Safepay`, `JazzCash` or `Easypaisa`) comes later.

use async_trait::async_trait;
use domain::{Email, Paisa};
use url::Url;
use uuid::Uuid;

use crate::error::ProviderError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutRequest {
    /// Our own idempotency key / order id.
    pub reference: Uuid,
    pub amount: Paisa,
    pub description: String,
    pub customer_email: Email,
    /// Where the gateway sends the buyer after paying.
    pub return_url: Url,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutSession {
    /// The gateway's identifier for this payment.
    pub provider_reference: String,
    /// Hosted checkout page to redirect the buyer to.
    pub redirect_url: Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentStatus {
    Pending,
    Paid,
    Failed,
}

#[async_trait]
pub trait PaymentProvider: Send + Sync + 'static {
    async fn create_checkout(
        &self,
        request: &CheckoutRequest,
    ) -> Result<CheckoutSession, ProviderError>;

    async fn payment_status(
        &self,
        provider_reference: &str,
    ) -> Result<PaymentStatus, ProviderError>;
}

/// Fake gateway: checkout "completes" immediately by redirecting straight back,
/// and every reference it issued reports as paid.
#[derive(Debug, Clone, Copy, Default)]
pub struct MockPaymentProvider;

const MOCK_REFERENCE_PREFIX: &str = "mock_pay_";

#[async_trait]
impl PaymentProvider for MockPaymentProvider {
    async fn create_checkout(
        &self,
        request: &CheckoutRequest,
    ) -> Result<CheckoutSession, ProviderError> {
        if request.amount <= Paisa::ZERO {
            return Err(ProviderError::Rejected("amount must be positive".into()));
        }
        let provider_reference = format!("{MOCK_REFERENCE_PREFIX}{}", request.reference.simple());
        let mut redirect_url = request.return_url.clone();
        redirect_url
            .query_pairs_mut()
            .append_pair("payment_reference", &provider_reference);
        Ok(CheckoutSession {
            provider_reference,
            redirect_url,
        })
    }

    async fn payment_status(
        &self,
        provider_reference: &str,
    ) -> Result<PaymentStatus, ProviderError> {
        if provider_reference.starts_with(MOCK_REFERENCE_PREFIX) {
            Ok(PaymentStatus::Paid)
        } else {
            Err(ProviderError::Rejected("unknown payment reference".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_checkout_is_paid() {
        let provider = MockPaymentProvider;
        let session = provider
            .create_checkout(&CheckoutRequest {
                reference: Uuid::nil(),
                amount: Paisa::from_rupees(2_500).unwrap(),
                description: "100 Sparks".into(),
                customer_email: Email::parse("brand@example.com").unwrap(),
                return_url: Url::parse("http://localhost:3000/sparks/return").unwrap(),
            })
            .await
            .unwrap();
        assert!(
            session
                .redirect_url
                .as_str()
                .contains("payment_reference=mock_pay_")
        );
        assert_eq!(
            provider
                .payment_status(&session.provider_reference)
                .await
                .unwrap(),
            PaymentStatus::Paid
        );
    }

    #[tokio::test]
    async fn mock_checkout_rejects_non_positive_amounts() {
        let request = CheckoutRequest {
            reference: Uuid::nil(),
            amount: Paisa::ZERO,
            description: "nothing".into(),
            customer_email: Email::parse("brand@example.com").unwrap(),
            return_url: Url::parse("http://localhost:3000/").unwrap(),
        };
        assert!(MockPaymentProvider.create_checkout(&request).await.is_err());
    }
}
