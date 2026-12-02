//! Shared application state and the constructors for its dependencies.

use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, bail};
use domain::billing::PaymentMethod;
use integrations::payments::jazzcash;
use integrations::{
    InstagramProvider, JazzCashConfig, JazzCashProvider, LiveInstagramConfig,
    LiveInstagramProvider, Mailer, MockInstagramProvider, MockPaymentProvider, PaymentProvider,
    ProviderName, SmtpMailer, SmtpSettings, UnavailablePaymentProvider,
};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio_util::task::TaskTracker;

use crate::analytics::Analytics;
use crate::auth::SessionStore;
use crate::auth::oauth_state::OAuthStateStore;
use crate::auth::password::PasswordHasher;
use crate::config::{Config, DatabaseConfig, PaymentMode, ProviderMode};
use crate::crypto::{self, TokenCipher};
use crate::platform::session::OwnerSessionStore;
use crate::rate_limit::RateLimiter;

/// Cheap-to-clone handle to everything request handlers need.
#[derive(Clone)]
pub struct AppState(Arc<AppStateInner>);

pub struct AppStateInner {
    pub config: Arc<Config>,
    pub db: PgPool,
    pub redis: ConnectionManager,
    pub rate_limiter: RateLimiter,
    /// Server-side sessions (Redis). Lookups fail closed.
    pub sessions: SessionStore,
    /// argon2 hashing with a bounded number of concurrent hashes (503 when saturated).
    pub passwords: PasswordHasher,
    /// Single-use Instagram OAuth `state` values (Redis).
    pub oauth_states: OAuthStateStore,
    /// The platform owner's console sessions (Redis, separate from user sessions).
    pub owner_sessions: OwnerSessionStore,
    /// In-memory traffic counters for the owner console (flushed to Redis every minute).
    pub analytics: Arc<Analytics>,
    /// When this process started (uptime on the console's system page).
    pub started_at: std::time::Instant,
    /// Encrypts provider access tokens at rest.
    pub token_cipher: TokenCipher,
    pub mailer: Arc<dyn Mailer>,
    pub instagram: Arc<dyn InstagramProvider>,
    pub payments: PaymentProviders,
    /// Fire-and-forget work (e.g. emails) that graceful shutdown waits for.
    pub background: TaskTracker,
}

impl Deref for AppState {
    type Target = AppStateInner;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AppState {
    /// Builds the state with the providers chosen by `config`. Fails when a mock
    /// provider is configured in staging/production without `ALLOW_MOCK_PROVIDERS`.
    pub fn new(
        config: Arc<Config>,
        db: PgPool,
        redis: ConnectionManager,
        mailer: Arc<dyn Mailer>,
    ) -> anyhow::Result<Self> {
        let instagram = build_instagram(&config)?;
        let payments = build_payments(&config)?;
        Ok(Self::with_providers(
            config, db, redis, mailer, instagram, payments,
        ))
    }

    /// Builds the state around explicit providers, without the startup checks (tests
    /// inject failing or mock providers this way).
    pub fn with_providers(
        config: Arc<Config>,
        db: PgPool,
        redis: ConnectionManager,
        mailer: Arc<dyn Mailer>,
        instagram: Arc<dyn InstagramProvider>,
        payments: PaymentProviders,
    ) -> Self {
        Self(Arc::new(AppStateInner {
            rate_limiter: RateLimiter::new(redis.clone()),
            sessions: SessionStore::new(redis.clone()),
            passwords: PasswordHasher::new(
                config.argon2_max_concurrency,
                config.argon2_acquire_timeout,
            ),
            oauth_states: OAuthStateStore::new(redis.clone()),
            owner_sessions: OwnerSessionStore::new(redis.clone()),
            analytics: Arc::new(Analytics::new(config.console_key_prefix.clone())),
            started_at: std::time::Instant::now(),
            token_cipher: TokenCipher::new(config.token_encryption_key.expose_secret()),
            config,
            db,
            redis,
            mailer,
            instagram,
            payments,
            background: TaskTracker::new(),
        }))
    }

    /// Waits (up to `timeout`) for background tasks to finish. Returns `false` on timeout.
    pub async fn drain_background_tasks(&self, timeout: Duration) -> bool {
        self.background.close();
        let finished = tokio::time::timeout(timeout, self.background.wait())
            .await
            .is_ok();
        self.background.reopen();
        finished
    }
}

/// Connects to Postgres eagerly so a bad `DATABASE_URL` fails at startup.
pub async fn connect_postgres(config: &DatabaseConfig) -> anyhow::Result<PgPool> {
    let options = config
        .connect_options()
        .context("DATABASE_URL is not a valid Postgres URL")?;
    PgPoolOptions::new()
        .max_connections(config.max_connections)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .idle_timeout(Duration::from_mins(10))
        .max_lifetime(Duration::from_mins(30))
        .connect_with(options)
        .await
        .context("could not connect to Postgres (is it running? try ./scripts/cloud-services.sh or `pnpm infra:up`)")
}

/// Creates a *lazy*, auto-reconnecting Redis connection. The API can start (and
/// report `redis: error` on /health/ready) while Redis is down.
pub fn connect_redis(url: &SecretString) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(url.expose_secret()).context("REDIS_URL is invalid")?;
    let config = ConnectionManagerConfig::new()
        .set_connection_timeout(Some(Duration::from_secs(2)))
        .set_response_timeout(Some(Duration::from_secs(1)))
        .set_number_of_retries(2)
        .set_max_delay(Duration::from_secs(1));
    ConnectionManager::new_lazy_with_config(client, config)
        .context("could not create Redis connection manager")
}

/// The production mailer (SMTP). Must be called inside the Tokio runtime.
pub fn smtp_mailer(config: &Config) -> anyhow::Result<Arc<dyn Mailer>> {
    let mailer = SmtpMailer::new(SmtpSettings {
        host: config.smtp.host.clone(),
        port: config.smtp.port,
        security: config.smtp.security,
        username: config.smtp.username.clone(),
        password: config.smtp.password.clone(),
        from: config.email_from.clone(),
        timeout: Duration::from_secs(10),
    })
    .context("could not configure SMTP transport")?;
    Ok(Arc::new(mailer))
}

/// Refuses a mock provider in staging/production unless `ALLOW_MOCK_PROVIDERS=true`:
/// the mock Instagram signs anyone in as any creator, the mock gateway "pays" for free.
fn ensure_mock_allowed(config: &Config, variable: &str) -> anyhow::Result<()> {
    if !config.mock_providers_allowed() {
        bail!(
            "{variable}=mock is not allowed in {}; configure the live provider, or set \
             ALLOW_MOCK_PROVIDERS=true for a demo deployment",
            config.app_env
        );
    }
    if config.app_env.is_deployed() {
        tracing::warn!("{variable}=mock in a deployed environment (ALLOW_MOCK_PROVIDERS=true)");
    }
    Ok(())
}

/// Path of the mock consent page (served only with the mock provider outside
/// staging/production).
pub const MOCK_INSTAGRAM_AUTHORIZE_PATH: &str = "/api/v1/dev/instagram/authorize";

fn build_instagram(config: &Config) -> anyhow::Result<Arc<dyn InstagramProvider>> {
    let ig = &config.instagram;
    match ig.provider {
        ProviderMode::Mock => {
            ensure_mock_allowed(config, "INSTAGRAM_PROVIDER")?;
            let page = url::Url::parse(&config.app_url(MOCK_INSTAGRAM_AUTHORIZE_PATH))
                .context("APP_BASE_URL does not form a valid mock authorize URL")?;
            Ok(Arc::new(MockInstagramProvider::new(
                page,
                ig.redirect_uri.clone(),
            )))
        }
        ProviderMode::Live => {
            // Config validation already requires these in live mode.
            let (Some(app_id), Some(app_secret)) = (ig.app_id.clone(), ig.app_secret.clone())
            else {
                bail!("INSTAGRAM_PROVIDER=live needs INSTAGRAM_APP_ID and INSTAGRAM_APP_SECRET");
            };
            let live = LiveInstagramConfig::new(
                app_id,
                app_secret,
                ig.redirect_uri.clone(),
                ig.graph_version.clone(),
            )
            .context("invalid Instagram configuration")?;
            Ok(Arc::new(
                LiveInstagramProvider::new(live).context("could not build the Instagram client")?,
            ))
        }
    }
}

/// Path of the mock checkout page (the order id is appended). Served only with
/// `PAYMENT_PROVIDER=mock` outside staging/production.
pub const MOCK_PAYMENTS_PATH: &str = "/api/v1/dev/payments";

/// The payment providers, chosen by `PAYMENT_PROVIDER` (SPEC §7):
/// - `mock`: the mock checkout for every method;
/// - `live`: JazzCash for `jazzcash`; easypaisa and card are
///   [`UnavailablePaymentProvider`] slots (503 `provider_unavailable`);
/// - `off`: no provider at all (purchases are closed).
#[derive(Clone)]
pub struct PaymentProviders {
    mock: Option<Arc<MockPaymentProvider>>,
    jazzcash: Option<Arc<dyn PaymentProvider>>,
}

impl PaymentProviders {
    /// Off mode: nothing can be bought (every checkout is 503 `provider_unavailable`).
    pub const fn off() -> Self {
        Self {
            mock: None,
            jazzcash: None,
        }
    }

    /// Whether anything can be bought at all (`false` with `PAYMENT_PROVIDER=off`).
    pub const fn purchases_enabled(&self) -> bool {
        self.mock.is_some() || self.jazzcash.is_some()
    }

    /// Mock mode: every method goes to `mock`.
    pub fn mock(mock: MockPaymentProvider) -> Self {
        Self {
            mock: Some(Arc::new(mock)),
            jazzcash: None,
        }
    }

    /// Live mode with this JazzCash provider.
    pub fn live(jazzcash: Arc<dyn PaymentProvider>) -> Self {
        Self {
            mock: None,
            jazzcash: Some(jazzcash),
        }
    }

    /// The provider that handles `method`.
    pub fn for_method(&self, method: PaymentMethod) -> Arc<dyn PaymentProvider> {
        if let Some(mock) = &self.mock {
            return mock.clone();
        }
        match (method, &self.jazzcash) {
            (PaymentMethod::JazzCash, Some(jazzcash)) => jazzcash.clone(),
            (PaymentMethod::JazzCash, None) => {
                Arc::new(UnavailablePaymentProvider(ProviderName::JazzCash))
            }
            (PaymentMethod::Easypaisa, _) => {
                Arc::new(UnavailablePaymentProvider(ProviderName::Easypaisa))
            }
            (PaymentMethod::Card, _) => Arc::new(UnavailablePaymentProvider(ProviderName::Card)),
        }
    }

    /// The mock checkout (signs and verifies the mock page's form), in mock mode only.
    pub fn mock_checkout(&self) -> Option<&MockPaymentProvider> {
        self.mock.as_deref()
    }

    /// The JazzCash provider, in live mode only.
    pub fn jazzcash(&self) -> Option<&Arc<dyn PaymentProvider>> {
        self.jazzcash.as_ref()
    }

    /// The configured provider that handled orders with `orders.provider = name`, if it
    /// is still configured (mock orders have none in live mode, and vice versa).
    pub fn by_name(&self, name: &str) -> Option<Arc<dyn PaymentProvider>> {
        match name {
            "mock" => self
                .mock
                .clone()
                .map(|mock| mock as Arc<dyn PaymentProvider>),
            "jazzcash" => self.jazzcash.clone(),
            _ => None,
        }
    }
}

/// The mock checkout as configured: pages under `{APP_BASE_URL}/api/v1/dev/payments/`,
/// forms signed with a key derived from `TOKEN_ENCRYPTION_KEY`.
pub fn mock_payment_provider(config: &Config) -> anyhow::Result<MockPaymentProvider> {
    let page = url::Url::parse(&config.app_url(MOCK_PAYMENTS_PATH))
        .context("APP_BASE_URL does not form a valid mock checkout URL")?;
    let key = crypto::derive_key(
        config.token_encryption_key.expose_secret(),
        crypto::MOCK_PAYMENTS_KEY_LABEL,
    );
    Ok(MockPaymentProvider::new(&page, key))
}

fn build_payments(config: &Config) -> anyhow::Result<PaymentProviders> {
    match config.payments.provider {
        PaymentMode::Off => {
            tracing::info!("PAYMENT_PROVIDER=off: purchases are closed");
            Ok(PaymentProviders::off())
        }
        PaymentMode::Mock => {
            ensure_mock_allowed(config, "PAYMENT_PROVIDER")?;
            Ok(PaymentProviders::mock(mock_payment_provider(config)?))
        }
        PaymentMode::Live => {
            // Config validation already requires the credentials in live mode.
            let Some(settings) = config.payments.jazzcash.clone() else {
                bail!(
                    "PAYMENT_PROVIDER=live needs JAZZCASH_MERCHANT_ID, JAZZCASH_PASSWORD and \
                     JAZZCASH_INTEGRITY_SALT"
                );
            };
            // Config validation refuses the sandbox when deployed unless explicitly allowed.
            if config.app_env.is_deployed()
                && crate::config::is_jazzcash_sandbox(&settings.endpoint)
            {
                tracing::warn!(
                    "JAZZCASH_ENDPOINT points at the JazzCash sandbox (ALLOW_JAZZCASH_SANDBOX=true)"
                );
            }
            let return_url = url::Url::parse(&config.app_url(jazzcash::RETURN_PATH))
                .context("APP_BASE_URL does not form a valid JazzCash return URL")?;
            let provider = JazzCashProvider::new(JazzCashConfig {
                merchant_id: settings.merchant_id,
                password: settings.password,
                integrity_salt: settings.integrity_salt,
                endpoint: settings.endpoint,
                inquiry_endpoint: settings.inquiry_endpoint,
                inquiry_timeout: jazzcash::INQUIRY_TIMEOUT,
                return_url,
            })
            .context("could not build the JazzCash client")?;
            Ok(PaymentProviders::live(Arc::new(provider)))
        }
    }
}
