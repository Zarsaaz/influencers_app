//! Adapters to the outside world, each behind a trait so the API can swap real
//! implementations for test doubles (and `mock` providers in development).
//!
//! The traits use `async_trait` because the API stores them as `Arc<dyn Trait>`
//! chosen at runtime from configuration; native `async fn` in traits is not yet
//! object-safe.

pub mod error;
pub mod instagram;
pub mod mail;
pub mod payments;

pub use error::ProviderError;
pub use instagram::{
    AccountType, InstagramMedia, InstagramProfile, InstagramProvider, InstagramToken,
    LiveInstagramConfig, LiveInstagramProvider, MediaType, MockInstagramProvider,
};
pub use mail::{
    InMemoryMailer, MailError, Mailer, OutgoingEmail, SmtpMailer, SmtpSecurity, SmtpSettings,
};
pub use payments::{
    CallbackRequest, CheckoutAction, HttpMethod, Inquiry, JazzCashConfig, JazzCashProvider,
    MockPaymentProvider, Order, Outcome, OutcomeStatus, PaymentError, PaymentProvider,
    ProviderName, UnavailablePaymentProvider,
};
