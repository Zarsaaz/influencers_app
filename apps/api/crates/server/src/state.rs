//! Shared application state and the constructors for its dependencies.

use std::ops::Deref;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, bail};
use integrations::{
    InstagramProvider, Mailer, MockInstagramProvider, MockPaymentProvider, PaymentProvider,
    SmtpMailer, SmtpSettings,
};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use secrecy::{ExposeSecret, SecretString};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio_util::task::TaskTracker;

use crate::auth::SessionStore;
use crate::config::{Config, DatabaseConfig, ProviderMode};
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
    pub mailer: Arc<dyn Mailer>,
    pub instagram: Arc<dyn InstagramProvider>,
    pub payments: Arc<dyn PaymentProvider>,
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
    pub fn new(
        config: Arc<Config>,
        db: PgPool,
        redis: ConnectionManager,
        mailer: Arc<dyn Mailer>,
    ) -> anyhow::Result<Self> {
        let instagram = build_instagram(&config)?;
        let payments = build_payments(&config)?;
        Ok(Self(Arc::new(AppStateInner {
            rate_limiter: RateLimiter::new(redis.clone()),
            sessions: SessionStore::new(redis.clone()),
            config,
            db,
            redis,
            mailer,
            instagram,
            payments,
            background: TaskTracker::new(),
        })))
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

fn build_instagram(config: &Config) -> anyhow::Result<Arc<dyn InstagramProvider>> {
    match config.instagram.provider {
        ProviderMode::Mock => {
            if config.app_env.is_deployed() {
                tracing::warn!("INSTAGRAM_PROVIDER=mock in a deployed environment");
            }
            Ok(Arc::new(MockInstagramProvider))
        }
        ProviderMode::Live => bail!("INSTAGRAM_PROVIDER=live is not implemented yet; use mock"),
    }
}

fn build_payments(config: &Config) -> anyhow::Result<Arc<dyn PaymentProvider>> {
    match config.payment_provider {
        ProviderMode::Mock => {
            if config.app_env.is_deployed() {
                tracing::warn!("PAYMENT_PROVIDER=mock in a deployed environment");
            }
            Ok(Arc::new(MockPaymentProvider))
        }
        ProviderMode::Live => bail!("PAYMENT_PROVIDER=live is not implemented yet; use mock"),
    }
}
