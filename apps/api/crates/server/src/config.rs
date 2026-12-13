//! Typed configuration loaded from environment variables.
//!
//! Everything is validated up front and *all* problems are reported together so a
//! misconfigured deployment fails fast with one actionable message.

use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD_PAD_INDIFFERENT, URL_SAFE_PAD_INDIFFERENT};
use integrations::SmtpSecurity;
use integrations::mail::Sender;
use secrecy::{ExposeSecret, SecretBox, SecretString};
use sqlx::postgres::PgConnectOptions;
use url::Url;

/// Length in bytes of `TOKEN_ENCRYPTION_KEY` once base64-decoded (AES-256 / XChaCha20 key).
pub const TOKEN_KEY_LEN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEnv {
    Development,
    Test,
    Staging,
    Production,
}

impl AppEnv {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Development => "development",
            Self::Test => "test",
            Self::Staging => "staging",
            Self::Production => "production",
        }
    }

    pub const fn is_development(self) -> bool {
        matches!(self, Self::Development)
    }

    /// Whether cookies must carry `Secure`. Local development and tests run on plain
    /// `http://localhost`, where browsers would drop a `Secure` cookie.
    pub const fn secure_cookies(self) -> bool {
        !matches!(self, Self::Development | Self::Test)
    }

    /// Environments that serve real users and must never run on dev defaults.
    pub const fn is_deployed(self) -> bool {
        matches!(self, Self::Staging | Self::Production)
    }
}

impl FromStr for AppEnv {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "development" | "dev" => Ok(Self::Development),
            "test" => Ok(Self::Test),
            "staging" => Ok(Self::Staging),
            "production" | "prod" => Ok(Self::Production),
            other => Err(format!(
                "unknown environment `{other}`; expected development, test, staging or production"
            )),
        }
    }
}

impl fmt::Display for AppEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a third-party integration talks to the real service or a local fake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderMode {
    Mock,
    Live,
}

impl FromStr for ProviderMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mock" => Ok(Self::Mock),
            "live" => Ok(Self::Live),
            other => Err(format!(
                "unknown provider mode `{other}`; expected mock or live"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub url: SecretString,
    pub max_connections: u32,
    pub run_migrations: bool,
}

impl DatabaseConfig {
    /// Connection options with server-side safety limits applied.
    pub fn connect_options(&self) -> Result<PgConnectOptions, sqlx::Error> {
        Ok(PgConnectOptions::from_str(self.url.expose_secret())?
            .application_name("collabseal-api")
            // A runaway query must never hold a connection longer than a request lives.
            .options([
                ("statement_timeout", "10s"),
                ("idle_in_transaction_session_timeout", "30s"),
            ]))
    }
}

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: SmtpSecurity,
    pub username: Option<String>,
    pub password: Option<SecretString>,
}

#[derive(Debug, Clone)]
pub struct InstagramConfig {
    pub provider: ProviderMode,
    pub app_id: Option<String>,
    pub app_secret: Option<SecretString>,
    /// OAuth callback registered with Meta. Default:
    /// `{APP_BASE_URL}/api/v1/auth/instagram/callback`.
    pub redirect_uri: Url,
    /// Graph API version for profile/media calls, e.g. `v23.0`.
    pub graph_version: String,
}

/// JazzCash merchant settings (`PAYMENT_PROVIDER=live`).
#[derive(Debug, Clone)]
pub struct JazzCashSettings {
    pub merchant_id: String,
    pub password: SecretString,
    pub integrity_salt: SecretString,
    /// Page Redirection form URL (required in live mode; no silent sandbox default).
    pub endpoint: Url,
    /// Status Inquiry API URL. Default: `/ApplicationAPI/API/PaymentInquiry/Inquire` on
    /// [`Self::endpoint`]'s host.
    pub inquiry_endpoint: Url,
}

/// `PAYMENT_PROVIDER`: who takes payments for Sparks and passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMode {
    /// The local mock checkout for every method (development default).
    Mock,
    /// JazzCash for `jazzcash`; easypaisa and card answer 503 `provider_unavailable`.
    Live,
    /// No purchases at all (e.g. until the JazzCash merchant account is approved):
    /// every checkout answers 503 `provider_unavailable`, no JazzCash settings are
    /// needed, and admins can still grant Sparks. Allowed in production.
    Off,
}

impl PaymentMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::Live => "live",
            Self::Off => "off",
        }
    }
}

impl FromStr for PaymentMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mock" => Ok(Self::Mock),
            "live" => Ok(Self::Live),
            "off" => Ok(Self::Off),
            other => Err(format!(
                "unknown payment provider `{other}`; expected mock, live or off"
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PaymentsConfig {
    /// `mock`, `live` or `off` (see [`PaymentMode`]).
    pub provider: PaymentMode,
    /// Set (and required) when `provider` is `live`.
    pub jazzcash: Option<JazzCashSettings>,
}

/// The platform owner's console identity (SPEC §17): hashes only, from the environment.
#[derive(Clone)]
pub struct PlatformAdminConfig {
    /// SHA-256 of the normalized (trimmed, lowercased) email.
    pub email_hash: [u8; 32],
    /// argon2id PHC string of the password.
    pub password_hash: SecretString,
}

impl fmt::Debug for PlatformAdminConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformAdminConfig")
            .finish_non_exhaustive()
    }
}

/// The development owner login whose hashes `.env.example` carries. Staging and
/// production refuse to start with them.
pub const DEV_PLATFORM_ADMIN_EMAIL: &str = "owner@demo.pk";
pub const DEV_PLATFORM_ADMIN_PASSWORD: &str = "DealPakki-owner-1";

/// Default prefix of the owner console's Redis keys ([`Config::console_key_prefix`]).
pub const CONSOLE_KEY_PREFIX: &str = "tr";

/// Path of the Instagram OAuth callback (relative to `APP_BASE_URL`).
pub const INSTAGRAM_CALLBACK_PATH: &str = "/api/v1/auth/instagram/callback";
/// Default `INSTAGRAM_GRAPH_VERSION`.
pub const DEFAULT_GRAPH_VERSION: &str = "v23.0";
/// Path of JazzCash's Status Inquiry API on the `JAZZCASH_ENDPOINT` host (the default
/// `JAZZCASH_INQUIRY_ENDPOINT`). **Needs sandbox verification.**
pub const JAZZCASH_INQUIRY_PATH: &str = "/ApplicationAPI/API/PaymentInquiry/Inquire";
/// Largest `ARGON2_MAX_CONCURRENCY` (each slot can hold ~19 MiB).
pub const MAX_ARGON2_CONCURRENCY: usize = 64;

/// Fully validated application configuration.
#[derive(Debug)]
pub struct Config {
    pub app_env: AppEnv,
    /// Public URL of the website. Its origin is the only one allowed by CORS and the
    /// CSRF check, and email links point at it.
    pub app_base_url: Url,
    pub bind_addr: SocketAddr,
    pub database: DatabaseConfig,
    pub redis_url: SecretString,
    pub smtp: SmtpConfig,
    pub email_from: Sender,
    pub instagram: InstagramConfig,
    pub payments: PaymentsConfig,
    pub token_encryption_key: SecretBox<[u8; TOKEN_KEY_LEN]>,
    /// Trust the nearest `X-Forwarded-For` hop as the client IP.
    pub trust_proxy: bool,
    /// `ALLOW_MOCK_PROVIDERS`: lets staging/production run the mock Instagram and
    /// payment providers (demo deployments only). Off by default: mock providers let
    /// anyone sign in as any creator or "pay" without paying.
    pub allow_mock_providers: bool,
    pub request_timeout: Duration,
    pub body_limit_bytes: usize,
    /// `PLATFORM_ADMIN_EMAIL_HASH` + `PLATFORM_ADMIN_PASSWORD_HASH`: the owner console is
    /// enabled only when both are set (`None`: every `/api/v1/platform/*` route is 404).
    pub platform_admin: Option<PlatformAdminConfig>,
    /// `ARGON2_MAX_CONCURRENCY` (default 3): password hashes/verifies running at once.
    pub argon2_max_concurrency: usize,
    /// How long a request waits for a hashing slot before 503. Not read from the
    /// environment (default [`crate::auth::password::ACQUIRE_TIMEOUT`]); tests shorten it.
    pub argon2_acquire_timeout: Duration,
    /// Prefix of the owner console's Redis keys: traffic counters (`tr:api:…`), rollup
    /// markers, cached dashboard responses and the global console sign-in budget. Not
    /// read from the environment (default [`CONSOLE_KEY_PREFIX`]); tests give every app
    /// its own, so parallel tests sharing one Redis never see each other's counters.
    pub console_key_prefix: String,
}

impl Config {
    /// `scheme://host[:port]` of [`Self::app_base_url`], as browsers send it in `Origin`.
    pub fn app_origin(&self) -> String {
        self.app_base_url.origin().ascii_serialization()
    }

    /// Whether mock providers may run: always outside staging/production, there only
    /// with `ALLOW_MOCK_PROVIDERS=true`.
    pub fn mock_providers_allowed(&self) -> bool {
        !self.app_env.is_deployed() || self.allow_mock_providers
    }

    /// Absolute website URL for `path_and_query` (e.g. `/verify-email?token=…`).
    pub fn app_url(&self, path_and_query: &str) -> String {
        format!(
            "{}/{}",
            self.app_base_url.as_str().trim_end_matches('/'),
            path_and_query.trim_start_matches('/')
        )
    }

    /// Loads configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Loads configuration through an arbitrary lookup function (used by tests).
    #[expect(
        clippy::too_many_lines,
        reason = "reads every variable and reports all problems in one place"
    )]
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let mut env = Reader {
            lookup: &lookup,
            errors: Vec::new(),
        };

        let app_env = env
            .parse_or("APP_ENV", AppEnv::Development)
            .unwrap_or(AppEnv::Development);
        let app_base_url = env
            .required("APP_BASE_URL")
            .and_then(|raw| env.base_url(&raw, app_env));
        // Development and test turn on the dev tools (mock payments, job triggers, the
        // mock Instagram login): a server that forgot APP_ENV must not run like that.
        if let Some(url) = &app_base_url
            && !app_env.is_deployed()
            && !url.host_str().is_some_and(is_local_dev_host)
        {
            env.error(
                "APP_BASE_URL",
                format!(
                    "must point at this machine (localhost, 127.0.0.1, ::1, *.localhost or \
                     *.test) when APP_ENV is {app_env}: it enables the dev tools. Set \
                     APP_ENV=production (or staging) on a server"
                ),
            );
        }
        let bind_addr = env.parse_or("API_BIND_ADDR", SocketAddr::from(([0, 0, 0, 0], 8080)));

        let database_url = env.required_secret("DATABASE_URL");
        if let Some(url) = &database_url
            && let Err(e) = PgConnectOptions::from_str(url.expose_secret())
        {
            env.error("DATABASE_URL", format!("is not a valid Postgres URL ({e})"));
        }
        let max_connections = env.parse_or("DATABASE_MAX_CONNECTIONS", 10_u32);
        if let Some(n) = max_connections
            && !(1..=200).contains(&n)
        {
            env.error("DATABASE_MAX_CONNECTIONS", "must be between 1 and 200");
        }
        let run_migrations = env.bool_or("RUN_MIGRATIONS", !app_env.is_deployed());

        let redis_url = env.required_secret("REDIS_URL");
        if let Some(url) = &redis_url
            && let Err(e) = redis::Client::open(url.expose_secret())
        {
            env.error("REDIS_URL", format!("is not a valid Redis URL ({e})"));
        }

        let smtp = env.smtp(app_env);
        let email_from = env.required("EMAIL_FROM").and_then(|raw| {
            raw.parse::<Sender>()
                .map_err(|e| {
                    env.error(
                        "EMAIL_FROM",
                        format!("must look like `Name <address@example.com>` ({e})"),
                    );
                })
                .ok()
        });

        let instagram = env.instagram(app_env, app_base_url.as_ref());
        let payments = env.payments(app_env);
        let token_encryption_key = env.token_key(app_env);
        let trust_proxy = env.bool_or("TRUST_PROXY", false);
        let allow_mock_providers = env.bool_or("ALLOW_MOCK_PROVIDERS", false);
        let platform_admin = env.platform_admin(app_env).ok();
        let argon2_max_concurrency = env.parse_or(
            "ARGON2_MAX_CONCURRENCY",
            crate::auth::password::DEFAULT_MAX_CONCURRENCY,
        );
        if let Some(n) = argon2_max_concurrency
            && !(1..=MAX_ARGON2_CONCURRENCY).contains(&n)
        {
            env.error(
                "ARGON2_MAX_CONCURRENCY",
                format!("must be between 1 and {MAX_ARGON2_CONCURRENCY}"),
            );
        }

        match (
            app_base_url,
            bind_addr,
            database_url,
            max_connections,
            run_migrations,
            redis_url,
            smtp,
            email_from,
            instagram,
            payments,
            token_encryption_key,
            trust_proxy,
            allow_mock_providers,
            platform_admin,
            argon2_max_concurrency,
        ) {
            (
                Some(app_base_url),
                Some(bind_addr),
                Some(url),
                Some(max_connections),
                Some(run_migrations),
                Some(redis_url),
                Some(smtp),
                Some(email_from),
                Some(instagram),
                Some(payments),
                Some(token_encryption_key),
                Some(trust_proxy),
                Some(allow_mock_providers),
                Some(platform_admin),
                Some(argon2_max_concurrency),
            ) if env.errors.is_empty() => Ok(Self {
                app_env,
                app_base_url,
                bind_addr,
                database: DatabaseConfig {
                    url,
                    max_connections,
                    run_migrations,
                },
                redis_url,
                smtp,
                email_from,
                instagram,
                payments,
                token_encryption_key,
                trust_proxy,
                allow_mock_providers,
                request_timeout: Duration::from_secs(15),
                body_limit_bytes: 64 * 1024,
                platform_admin,
                argon2_max_concurrency,
                argon2_acquire_timeout: crate::auth::password::ACQUIRE_TIMEOUT,
                console_key_prefix: CONSOLE_KEY_PREFIX.to_owned(),
            }),
            _ => Err(ConfigError(env.errors)),
        }
    }
}

/// Every configuration problem found, one per variable.
#[derive(Debug, thiserror::Error)]
pub struct ConfigError(pub Vec<String>);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "invalid configuration:")?;
        for problem in &self.0 {
            writeln!(f, "  - {problem}")?;
        }
        write!(f, "(see .env.example for every supported variable)")
    }
}

/// Accumulates parse errors while reading variables.
struct Reader<'a> {
    lookup: &'a dyn Fn(&str) -> Option<String>,
    errors: Vec<String>,
}

impl Reader<'_> {
    fn error(&mut self, key: &str, message: impl fmt::Display) {
        self.errors.push(format!("{key} {message}"));
    }

    /// The trimmed value, treating empty strings as unset.
    fn optional(&self, key: &str) -> Option<String> {
        (self.lookup)(key)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }

    fn required(&mut self, key: &str) -> Option<String> {
        let value = self.optional(key);
        if value.is_none() {
            self.error(key, "is required");
        }
        value
    }

    fn required_secret(&mut self, key: &str) -> Option<SecretString> {
        self.required(key).map(SecretString::from)
    }

    /// Parses `key` if set, otherwise returns `default`. `None` means a parse error was recorded.
    fn parse_or<T>(&mut self, key: &str, default: T) -> Option<T>
    where
        T: FromStr,
        T::Err: fmt::Display,
    {
        match self.optional(key) {
            None => Some(default),
            Some(raw) => raw
                .parse()
                .map_err(|e| self.error(key, format!("is invalid: {e}")))
                .ok(),
        }
    }

    fn bool_or(&mut self, key: &str, default: bool) -> Option<bool> {
        match self.optional(key).map(|v| v.to_ascii_lowercase()) {
            None => Some(default),
            Some(v) if matches!(v.as_str(), "true" | "1" | "yes" | "on") => Some(true),
            Some(v) if matches!(v.as_str(), "false" | "0" | "no" | "off") => Some(false),
            Some(v) => {
                self.error(key, format!("must be true or false (got `{v}`)"));
                None
            }
        }
    }

    fn base_url(&mut self, raw: &str, app_env: AppEnv) -> Option<Url> {
        match Url::parse(raw) {
            // Deployed cookies are `Secure` and Caddy sends HSTS: plain http only works
            // for a loopback smoke test, never for real users.
            Ok(url)
                if app_env.is_deployed()
                    && url.scheme() == "http"
                    && !url.host_str().is_some_and(is_loopback_host) =>
            {
                self.error(
                    "APP_BASE_URL",
                    format!("must use https in {app_env} (e.g. https://collabseal.com)"),
                );
                None
            }
            Ok(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => {
                Some(url)
            }
            Ok(_) => {
                self.error("APP_BASE_URL", "must be an absolute http(s) URL");
                None
            }
            Err(e) => {
                self.error("APP_BASE_URL", format!("is not a valid URL ({e})"));
                None
            }
        }
    }

    fn smtp(&mut self, app_env: AppEnv) -> Option<SmtpConfig> {
        let host = self.required("SMTP_HOST");
        let port = self.required("SMTP_PORT").and_then(|raw| {
            raw.parse::<u16>()
                .map_err(|_| self.error("SMTP_PORT", "must be a port number"))
                .ok()
        });
        let default_security = if app_env.is_deployed() {
            SmtpSecurity::StartTls
        } else {
            SmtpSecurity::None
        };
        let security = self.parse_or("SMTP_TLS", default_security);
        // Real mail providers need TLS: plain SMTP would send credentials and reset
        // links in clear text. Only a relay on the same machine may skip it.
        if let (Some(SmtpSecurity::None), Some(host)) = (security, &host)
            && app_env.is_deployed()
            && !is_loopback_host(host)
        {
            self.error(
                "SMTP_TLS",
                format!(
                    "must be starttls (port 587) or tls (port 465) in {app_env}; `none` is only \
                     allowed for a relay on localhost"
                ),
            );
        }
        let username = self.optional("SMTP_USERNAME");
        let password = self.optional("SMTP_PASSWORD").map(SecretString::from);
        if username.is_some() != password.is_some() {
            self.error(
                "SMTP_USERNAME",
                "and SMTP_PASSWORD must be set together (or both left empty)",
            );
        }
        Some(SmtpConfig {
            host: host?,
            port: port?,
            security: security?,
            username,
            password,
        })
    }

    fn instagram(
        &mut self,
        app_env: AppEnv,
        app_base_url: Option<&Url>,
    ) -> Option<InstagramConfig> {
        let provider = self.parse_or("INSTAGRAM_PROVIDER", ProviderMode::Mock);
        let app_id = self.optional("INSTAGRAM_APP_ID");
        let app_secret = self
            .optional("INSTAGRAM_APP_SECRET")
            .map(SecretString::from);
        let redirect_uri = match self.optional("INSTAGRAM_REDIRECT_URI") {
            Some(raw) => match Url::parse(&raw) {
                Ok(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => {
                    Some(url)
                }
                _ => {
                    self.error("INSTAGRAM_REDIRECT_URI", "must be an absolute http(s) URL");
                    None
                }
            },
            // APP_BASE_URL problems are reported on their own.
            None => app_base_url.and_then(|base| {
                Url::parse(&format!(
                    "{}{INSTAGRAM_CALLBACK_PATH}",
                    base.as_str().trim_end_matches('/')
                ))
                .ok()
            }),
        };
        // Meta only accepts https redirect URIs for real apps.
        if let (Some(url), Some(ProviderMode::Live)) = (&redirect_uri, provider)
            && app_env.is_deployed()
            && url.scheme() != "https"
        {
            self.error(
                "INSTAGRAM_REDIRECT_URI",
                "must use https outside development",
            );
        }
        let graph_version = self
            .optional("INSTAGRAM_GRAPH_VERSION")
            .unwrap_or_else(|| DEFAULT_GRAPH_VERSION.to_owned());
        let valid_version = graph_version
            .strip_prefix('v')
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(major, minor)| {
                !major.is_empty()
                    && !minor.is_empty()
                    && major.bytes().all(|b| b.is_ascii_digit())
                    && minor.bytes().all(|b| b.is_ascii_digit())
            });
        if !valid_version {
            self.error("INSTAGRAM_GRAPH_VERSION", "must look like `v23.0`");
        }
        let provider = provider?;
        if provider == ProviderMode::Live {
            if app_id.is_none() {
                self.error(
                    "INSTAGRAM_APP_ID",
                    "is required when INSTAGRAM_PROVIDER=live",
                );
            }
            if app_secret.is_none() {
                self.error(
                    "INSTAGRAM_APP_SECRET",
                    "is required when INSTAGRAM_PROVIDER=live",
                );
            }
        }
        Some(InstagramConfig {
            provider,
            app_id,
            app_secret,
            redirect_uri: redirect_uri?,
            graph_version,
        })
    }

    fn payments(&mut self, app_env: AppEnv) -> Option<PaymentsConfig> {
        let provider = self.parse_or("PAYMENT_PROVIDER", PaymentMode::Mock)?;
        let allow_sandbox = self.bool_or("ALLOW_JAZZCASH_SANDBOX", false);
        if matches!(provider, PaymentMode::Mock | PaymentMode::Off) {
            return Some(PaymentsConfig {
                provider,
                jazzcash: None,
            });
        }
        let merchant_id = self.optional("JAZZCASH_MERCHANT_ID");
        let password = self.optional("JAZZCASH_PASSWORD").map(SecretString::from);
        let integrity_salt = self
            .optional("JAZZCASH_INTEGRITY_SALT")
            .map(SecretString::from);
        // Live mode never falls back to the sandbox silently.
        let endpoint = match self.optional("JAZZCASH_ENDPOINT") {
            None => {
                self.error(
                    "JAZZCASH_ENDPOINT",
                    format!(
                        "is required when PAYMENT_PROVIDER=live (the Page Redirection form URL; \
                         sandbox: {})",
                        integrations::payments::jazzcash::SANDBOX_ENDPOINT
                    ),
                );
                None
            }
            Some(raw) => match Url::parse(&raw) {
                Ok(url) if url.scheme() == "https" && url.host().is_some() => Some(url),
                _ => {
                    self.error("JAZZCASH_ENDPOINT", "must be an absolute https URL");
                    None
                }
            },
        };
        let inquiry_endpoint = match self.optional("JAZZCASH_INQUIRY_ENDPOINT") {
            None => endpoint.as_ref().and_then(|form| {
                Url::parse(&format!(
                    "{}{JAZZCASH_INQUIRY_PATH}",
                    form.origin().ascii_serialization()
                ))
                .ok()
            }),
            Some(raw) => match Url::parse(&raw) {
                // Plain http only for a local stub outside staging/production.
                Ok(url)
                    if url.host().is_some()
                        && (url.scheme() == "https"
                            || (url.scheme() == "http"
                                && !app_env.is_deployed()
                                && url.host_str().is_some_and(is_loopback_host))) =>
                {
                    Some(url)
                }
                _ => {
                    self.error("JAZZCASH_INQUIRY_ENDPOINT", "must be an absolute https URL");
                    None
                }
            },
        };
        // Sandbox wallets "pay" with test money: never credit real Sparks for them by
        // accident.
        if app_env.is_deployed() && allow_sandbox == Some(false) {
            for (key, url) in [
                ("JAZZCASH_ENDPOINT", &endpoint),
                ("JAZZCASH_INQUIRY_ENDPOINT", &inquiry_endpoint),
            ] {
                if url.as_ref().is_some_and(is_jazzcash_sandbox) {
                    self.error(
                        key,
                        format!(
                            "points at the JazzCash sandbox in {app_env}; use the live \
                             endpoint, or set ALLOW_JAZZCASH_SANDBOX=true for a test deployment"
                        ),
                    );
                }
            }
        }
        for (key, missing) in [
            ("JAZZCASH_MERCHANT_ID", merchant_id.is_none()),
            ("JAZZCASH_PASSWORD", password.is_none()),
            ("JAZZCASH_INTEGRITY_SALT", integrity_salt.is_none()),
        ] {
            if missing {
                self.error(key, "is required when PAYMENT_PROVIDER=live");
            }
        }
        allow_sandbox?;
        Some(PaymentsConfig {
            provider,
            jazzcash: Some(JazzCashSettings {
                merchant_id: merchant_id?,
                password: password?,
                integrity_salt: integrity_salt?,
                endpoint: endpoint?,
                inquiry_endpoint: inquiry_endpoint?,
            }),
        })
    }

    /// `PLATFORM_ADMIN_EMAIL_HASH` + `PLATFORM_ADMIN_PASSWORD_HASH`: both (console on),
    /// neither (`Ok(None)`: console off) or an error (recorded; `Err`).
    fn platform_admin(&mut self, app_env: AppEnv) -> Result<Option<PlatformAdminConfig>, ()> {
        const EMAIL: &str = "PLATFORM_ADMIN_EMAIL_HASH";
        const PASSWORD: &str = "PLATFORM_ADMIN_PASSWORD_HASH";
        const HOW: &str = "generate both with `cargo run -p server -- platform-admin-hash --email <email> --password <password>`";
        let email = self.optional(EMAIL);
        let password = self.optional(PASSWORD).map(|raw| unquote(&raw).to_owned());
        let (email, password) = match (email, password) {
            (None, None) => return Ok(None),
            (Some(email), Some(password)) => (email, password),
            _ => {
                self.error(
                    EMAIL,
                    format!("and {PASSWORD} must be set together (or both left empty); {HOW}"),
                );
                return Err(());
            }
        };
        let email_hash = hex::decode(email.to_ascii_lowercase())
            .ok()
            .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok());
        if email_hash.is_none() {
            self.error(
                EMAIL,
                format!("must be 64 hex characters (SHA-256 of the email); {HOW}"),
            );
        }
        let phc_ok = argon2::PasswordHash::new(&password)
            .is_ok_and(|hash| hash.algorithm.as_str() == "argon2id");
        if !phc_ok {
            self.error(
                PASSWORD,
                format!(
                    "must be an argon2id PHC string (`$argon2id$v=19$...`, single-quoted in .env files); {HOW}"
                ),
            );
        }
        let (Some(email_hash), true) = (email_hash, phc_ok) else {
            return Err(());
        };
        if app_env.is_deployed() {
            if email_hash == platform_email_hash(DEV_PLATFORM_ADMIN_EMAIL) {
                self.error(EMAIL, format!("is the development owner login; {HOW}"));
                return Err(());
            }
            if verify_phc(DEV_PLATFORM_ADMIN_PASSWORD, &password) {
                self.error(
                    PASSWORD,
                    format!("is the development owner password; {HOW}"),
                );
                return Err(());
            }
        }
        Ok(Some(PlatformAdminConfig {
            email_hash,
            password_hash: SecretString::from(password),
        }))
    }

    fn token_key(&mut self, app_env: AppEnv) -> Option<SecretBox<[u8; TOKEN_KEY_LEN]>> {
        const KEY: &str = "TOKEN_ENCRYPTION_KEY";
        let raw = SecretString::from(self.required(KEY)?);
        let decoded = STANDARD_PAD_INDIFFERENT
            .decode(raw.expose_secret())
            .or_else(|_| URL_SAFE_PAD_INDIFFERENT.decode(raw.expose_secret()));
        let Ok(bytes) = decoded.map(|bytes| SecretBox::new(bytes.into_boxed_slice())) else {
            self.error(
                KEY,
                "must be base64 (generate one with `openssl rand -base64 32`)",
            );
            return None;
        };
        let Ok(key) = <[u8; TOKEN_KEY_LEN]>::try_from(bytes.expose_secret()) else {
            self.error(
                KEY,
                format!(
                    "must decode to exactly {TOKEN_KEY_LEN} bytes, got {} (generate one with `openssl rand -base64 32`)",
                    bytes.expose_secret().len()
                ),
            );
            return None;
        };
        if app_env.is_deployed() && key.starts_with(b"dev-only-") {
            self.error(
                KEY,
                "is the development placeholder; generate a real key with `openssl rand -base64 32`",
            );
            return None;
        }
        Some(SecretBox::new(Box::new(key)))
    }
}

/// SHA-256 of the normalized (trimmed, lowercased) email: what
/// `PLATFORM_ADMIN_EMAIL_HASH` holds.
pub fn platform_email_hash(email: &str) -> [u8; 32] {
    use sha2::{Digest as _, Sha256};
    Sha256::digest(domain::Email::normalize(email).as_bytes()).into()
}

/// Whether `password` matches the PHC string `phc` (argon2, synchronous).
fn verify_phc(password: &str, phc: &str) -> bool {
    use argon2::PasswordVerifier as _;
    argon2::PasswordHash::new(phc).is_ok_and(|hash| {
        argon2::Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

/// `localhost` or a loopback IP (`127.0.0.1`, `[::1]`): the same machine.
fn is_loopback_host(host: &str) -> bool {
    let host = host
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .unwrap_or(host);
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// A host where development and test may run: loopback, `*.localhost` or `*.test`
/// (reserved names that never resolve on the public internet).
fn is_local_dev_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    is_loopback_host(&lower)
        || [".localhost", ".test"]
            .iter()
            .any(|suffix| lower.ends_with(suffix))
}

/// Whether `url` is one of JazzCash's sandbox hosts (`sandbox.jazzcash.com.pk`).
pub fn is_jazzcash_sandbox(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| host.to_ascii_lowercase().contains("sandbox"))
}

/// `'value'` → `value` (a PHC string pasted with its quotes into a secret manager).
fn unquote(raw: &str) -> &str {
    raw.strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(raw)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const DEV_KEY: &str = "ZGV2LW9ubHktZGV2LW9ubHktZGV2LW9ubHktMzJieXQ=";

    fn base() -> HashMap<&'static str, String> {
        HashMap::from([
            ("APP_ENV", "development".to_owned()),
            ("APP_BASE_URL", "http://localhost:3000".to_owned()),
            ("API_BIND_ADDR", "127.0.0.1:8080".to_owned()),
            (
                "DATABASE_URL",
                "postgres://dealpakki:dealpakki@localhost:5432/dealpakki".to_owned(),
            ),
            ("REDIS_URL", "redis://localhost:6379".to_owned()),
            ("SMTP_HOST", "localhost".to_owned()),
            ("SMTP_PORT", "1025".to_owned()),
            (
                "EMAIL_FROM",
                "CollabSeal <no-reply@collabseal.local>".to_owned(),
            ),
            ("INSTAGRAM_PROVIDER", "mock".to_owned()),
            ("PAYMENT_PROVIDER", "mock".to_owned()),
            ("TOKEN_ENCRYPTION_KEY", DEV_KEY.to_owned()),
            ("INSTAGRAM_APP_ID", String::new()),
        ])
    }

    fn load(vars: &HashMap<&'static str, String>) -> Result<Config, ConfigError> {
        Config::from_lookup(|k| vars.get(k).cloned())
    }

    #[test]
    fn loads_development_defaults() {
        let config = load(&base()).unwrap();
        assert_eq!(config.app_env, AppEnv::Development);
        assert_eq!(config.app_origin(), "http://localhost:3000");
        assert_eq!(config.database.max_connections, 10);
        assert!(config.database.run_migrations);
        assert!(!config.trust_proxy);
        assert_eq!(config.smtp.security, SmtpSecurity::None);
        assert_eq!(config.instagram.app_id, None);
        assert_eq!(config.token_encryption_key.expose_secret().len(), 32);
    }

    #[test]
    fn cookies_are_secure_outside_local_environments() {
        assert!(!AppEnv::Development.secure_cookies());
        assert!(!AppEnv::Test.secure_cookies());
        assert!(AppEnv::Staging.secure_cookies());
        assert!(AppEnv::Production.secure_cookies());
    }

    #[test]
    fn app_url_joins_paths() {
        let mut vars = base();
        assert_eq!(
            load(&vars).unwrap().app_url("/verify-email?token=abc"),
            "http://localhost:3000/verify-email?token=abc"
        );
        vars.insert("APP_BASE_URL", "https://collabseal.test/".into());
        assert_eq!(
            load(&vars).unwrap().app_url("reset-password?token=abc"),
            "https://collabseal.test/reset-password?token=abc"
        );
    }

    #[test]
    fn reports_all_problems_at_once() {
        let mut vars = base();
        vars.remove("DATABASE_URL");
        vars.insert("SMTP_PORT", "smtp".into());
        vars.insert("APP_BASE_URL", "localhost:3000".into());
        vars.insert("TRUST_PROXY", "maybe".into());
        let err = load(&vars).unwrap_err();
        let text = err.to_string();
        assert_eq!(err.0.len(), 4, "{text}");
        assert!(text.contains("DATABASE_URL is required"));
        assert!(text.contains("SMTP_PORT"));
        assert!(text.contains("APP_BASE_URL"));
        assert!(text.contains("TRUST_PROXY"));
    }

    #[test]
    fn token_key_must_be_32_bytes() {
        let mut vars = base();
        vars.insert("TOKEN_ENCRYPTION_KEY", "c2hvcnQ=".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("exactly 32 bytes, got 5"), "{err}");

        vars.insert("TOKEN_ENCRYPTION_KEY", "***not base64***".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("must be base64"), "{err}");
    }

    #[test]
    fn deployed_envs_reject_dev_placeholders() {
        let mut vars = base();
        vars.insert("APP_ENV", "production".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("development placeholder"), "{err}");

        vars.insert(
            "TOKEN_ENCRYPTION_KEY",
            "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=".into(),
        );
        let config = load(&vars).unwrap();
        assert!(!config.database.run_migrations);
        assert_eq!(config.smtp.security, SmtpSecurity::StartTls);
    }

    /// A production environment as `.env.production.example` describes it.
    fn production() -> HashMap<&'static str, String> {
        let mut vars = base();
        vars.extend([
            ("APP_ENV", "production".to_owned()),
            ("APP_BASE_URL", "https://collabseal.com".to_owned()),
            ("SMTP_HOST", "smtp-relay.brevo.com".to_owned()),
            ("SMTP_PORT", "587".to_owned()),
            ("SMTP_USERNAME", "mailer".to_owned()),
            ("SMTP_PASSWORD", "hunter2-smtp".to_owned()),
            (
                "EMAIL_FROM",
                "CollabSeal <no-reply@collabseal.com>".to_owned(),
            ),
            (
                "TOKEN_ENCRYPTION_KEY",
                "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=".to_owned(),
            ),
        ]);
        vars
    }

    #[test]
    fn production_defaults_are_hardened() {
        let config = load(&production()).unwrap();
        assert!(config.app_env.secure_cookies());
        assert!(
            !config.mock_providers_allowed(),
            "startup refuses the mock providers"
        );
        assert!(!config.database.run_migrations, "`server migrate` does it");
        assert_eq!(config.smtp.security, SmtpSecurity::StartTls);
        assert!(!config.trust_proxy, "opt-in, set by the compose file");
    }

    #[test]
    fn deployed_envs_require_https() {
        for env in ["production", "staging"] {
            let mut vars = production();
            vars.insert("APP_ENV", env.into());
            vars.insert("APP_BASE_URL", "http://collabseal.com".into());
            let err = load(&vars).unwrap_err().to_string();
            assert!(
                err.contains(&format!("APP_BASE_URL must use https in {env}")),
                "{err}"
            );

            // A loopback smoke test of the production stack may stay on http.
            for local in [
                "http://localhost:18080",
                "http://127.0.0.1",
                "http://[::1]:3000",
            ] {
                vars.insert("APP_BASE_URL", local.into());
                assert!(load(&vars).is_ok(), "{local}");
            }
        }

        let mut vars = base();
        vars.insert("APP_BASE_URL", "http://collabseal.test:3000".into());
        assert!(load(&vars).is_ok(), "development may use plain http");
    }

    /// Audit L1: a server that forgot `APP_ENV` (development by default) must not run
    /// with the dev tools on.
    #[test]
    fn development_and_test_only_run_on_local_hosts() {
        for env in ["development", "test"] {
            for local in [
                "http://localhost:3000",
                "http://LOCALHOST:3002",
                "http://127.0.0.1:8080",
                "http://[::1]:3000",
                "http://app.localhost:3000",
                "https://collabseal.test",
            ] {
                let mut vars = base();
                vars.insert("APP_ENV", env.into());
                vars.insert("APP_BASE_URL", local.into());
                assert!(load(&vars).is_ok(), "{env} {local}");
            }
            for remote in [
                "https://collabseal.com",
                "http://192.168.1.20:3000",
                "http://10.0.0.5",
                "https://localhost.evil.pk",
                "https://test.collabseal.com",
            ] {
                let mut vars = base();
                vars.insert("APP_ENV", env.into());
                vars.insert("APP_BASE_URL", remote.into());
                let err = load(&vars).unwrap_err().to_string();
                assert!(
                    err.contains("APP_BASE_URL must point at this machine"),
                    "{env} {remote}: {err}"
                );
                assert!(err.contains("APP_ENV=production"), "{err}");
            }
        }
        // An unset APP_ENV means development: refused on a real domain too.
        let mut vars = base();
        vars.remove("APP_ENV");
        vars.insert("APP_BASE_URL", "https://collabseal.com".into());
        assert!(load(&vars).is_err());
        // Deployed environments are unaffected.
        assert!(load(&production()).is_ok());
    }

    #[test]
    fn argon2_concurrency_is_bounded() {
        let mut vars = base();
        let config = load(&vars).unwrap();
        assert_eq!(config.argon2_max_concurrency, 3);
        assert_eq!(config.argon2_acquire_timeout, Duration::from_secs(2));
        vars.insert("ARGON2_MAX_CONCURRENCY", "8".into());
        assert_eq!(load(&vars).unwrap().argon2_max_concurrency, 8);
        for bad in ["0", "65", "lots"] {
            vars.insert("ARGON2_MAX_CONCURRENCY", bad.into());
            let err = load(&vars).unwrap_err().to_string();
            assert!(err.contains("ARGON2_MAX_CONCURRENCY"), "{bad}: {err}");
        }
    }

    #[test]
    fn deployed_envs_require_smtp_tls() {
        let mut vars = production();
        vars.insert("SMTP_TLS", "none".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("SMTP_TLS must be starttls (port 587) or tls (port 465) in production"),
            "{err}"
        );

        vars.insert("SMTP_TLS", "tls".into());
        vars.insert("SMTP_PORT", "465".into());
        assert_eq!(load(&vars).unwrap().smtp.security, SmtpSecurity::Tls);

        // A relay on the same machine may stay plain.
        vars.insert("SMTP_TLS", "none".into());
        vars.insert("SMTP_HOST", "127.0.0.1".into());
        assert_eq!(load(&vars).unwrap().smtp.security, SmtpSecurity::None);

        // Development keeps plain SMTP for Mailpit, wherever it runs.
        let mut vars = base();
        vars.insert("SMTP_HOST", "mailpit".into());
        vars.insert("SMTP_TLS", "none".into());
        assert!(load(&vars).is_ok());
    }

    #[test]
    fn loopback_hosts() {
        for host in [
            "localhost",
            "LOCALHOST",
            "127.0.0.1",
            "127.0.0.53",
            "::1",
            "[::1]",
        ] {
            assert!(is_loopback_host(host), "{host}");
        }
        for host in [
            "collabseal.com",
            "mailpit",
            "10.0.0.5",
            "localhost.evil.pk",
            "[::2]",
        ] {
            assert!(!is_loopback_host(host), "{host}");
            assert!(!is_local_dev_host(host), "{host}");
        }
        for host in ["app.localhost", "collabseal.test", "API.TEST", "[::1]"] {
            assert!(is_local_dev_host(host), "{host}");
        }
    }

    #[test]
    fn mock_providers_need_an_opt_in_when_deployed() {
        let mut vars = base();
        let config = load(&vars).unwrap();
        assert!(!config.allow_mock_providers);
        assert!(
            config.mock_providers_allowed(),
            "always fine in development"
        );

        vars.insert("APP_ENV", "production".into());
        vars.insert(
            "TOKEN_ENCRYPTION_KEY",
            "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=".into(),
        );
        assert!(!load(&vars).unwrap().mock_providers_allowed());
        vars.insert("ALLOW_MOCK_PROVIDERS", "true".into());
        assert!(load(&vars).unwrap().mock_providers_allowed());
        vars.insert("ALLOW_MOCK_PROVIDERS", "sometimes".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("ALLOW_MOCK_PROVIDERS"), "{err}");
    }

    #[test]
    fn live_instagram_requires_credentials() {
        let mut vars = base();
        vars.insert("INSTAGRAM_PROVIDER", "live".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("INSTAGRAM_APP_ID is required"), "{err}");
        assert!(err.contains("INSTAGRAM_APP_SECRET is required"), "{err}");

        vars.insert("INSTAGRAM_APP_ID", "1234".into());
        vars.insert("INSTAGRAM_APP_SECRET", "hunter2-ig".into());
        let config = load(&vars).unwrap();
        assert_eq!(config.instagram.provider, ProviderMode::Live);
        assert!(!format!("{config:?}").contains("hunter2-ig"));
    }

    #[test]
    fn instagram_redirect_uri_and_graph_version() {
        let mut vars = base();
        let config = load(&vars).unwrap();
        assert_eq!(
            config.instagram.redirect_uri.as_str(),
            "http://localhost:3000/api/v1/auth/instagram/callback"
        );
        assert_eq!(config.instagram.graph_version, "v23.0");

        vars.insert("APP_BASE_URL", "https://collabseal.test/".into());
        let config = load(&vars).unwrap();
        assert_eq!(
            config.instagram.redirect_uri.as_str(),
            "https://collabseal.test/api/v1/auth/instagram/callback"
        );

        vars.insert(
            "INSTAGRAM_REDIRECT_URI",
            "https://api.collabseal.com/ig/cb".into(),
        );
        vars.insert("INSTAGRAM_GRAPH_VERSION", "v24.0".into());
        let config = load(&vars).unwrap();
        assert_eq!(
            config.instagram.redirect_uri.as_str(),
            "https://api.collabseal.com/ig/cb"
        );
        assert_eq!(config.instagram.graph_version, "v24.0");

        vars.insert("INSTAGRAM_REDIRECT_URI", "/relative".into());
        vars.insert("INSTAGRAM_GRAPH_VERSION", "23".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("INSTAGRAM_REDIRECT_URI"), "{err}");
        assert!(err.contains("INSTAGRAM_GRAPH_VERSION"), "{err}");

        // Live Instagram in a deployed environment needs https.
        let mut vars = base();
        vars.insert("APP_ENV", "production".into());
        vars.insert("INSTAGRAM_PROVIDER", "live".into());
        vars.insert("INSTAGRAM_APP_ID", "1234".into());
        vars.insert("INSTAGRAM_APP_SECRET", "s".into());
        vars.insert(
            "TOKEN_ENCRYPTION_KEY",
            "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=".into(),
        );
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("INSTAGRAM_REDIRECT_URI must use https"),
            "{err}"
        );
    }

    #[test]
    fn payments_default_to_mock() {
        let mut vars = base();
        vars.insert("JAZZCASH_MERCHANT_ID", "MC1".into());
        let config = load(&vars).unwrap();
        assert_eq!(config.payments.provider, PaymentMode::Mock);
        assert!(config.payments.jazzcash.is_none(), "unused in mock mode");
    }

    #[test]
    fn payments_can_be_switched_off_without_jazzcash_settings() {
        let mut vars = base();
        vars.insert("PAYMENT_PROVIDER", " OFF ".into());
        let config = load(&vars).unwrap();
        assert_eq!(config.payments.provider, PaymentMode::Off);
        assert_eq!(config.payments.provider.as_str(), "off");
        assert!(config.payments.jazzcash.is_none());

        // Allowed in production, with no JazzCash variables at all.
        let mut vars = production();
        vars.insert("PAYMENT_PROVIDER", "off".into());
        let config = load(&vars).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(config.payments.provider, PaymentMode::Off);
        assert!(!config.mock_providers_allowed());

        vars.insert("PAYMENT_PROVIDER", "paused".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("expected mock, live or off"), "{err}");
    }

    #[test]
    fn live_payments_require_jazzcash_credentials() {
        let mut vars = base();
        vars.insert("PAYMENT_PROVIDER", "live".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("JAZZCASH_MERCHANT_ID is required"), "{err}");
        assert!(err.contains("JAZZCASH_PASSWORD is required"), "{err}");
        assert!(err.contains("JAZZCASH_INTEGRITY_SALT is required"), "{err}");
        // No silent sandbox default (audit M2).
        assert!(err.contains("JAZZCASH_ENDPOINT is required"), "{err}");

        vars.insert("JAZZCASH_MERCHANT_ID", "MC12345".into());
        vars.insert("JAZZCASH_PASSWORD", "hunter2-jc".into());
        vars.insert("JAZZCASH_INTEGRITY_SALT", "salty-jc".into());
        vars.insert(
            "JAZZCASH_ENDPOINT",
            integrations::payments::jazzcash::SANDBOX_ENDPOINT.into(),
        );
        let config = load(&vars).unwrap();
        let jazzcash = config.payments.jazzcash.as_ref().unwrap();
        assert_eq!(config.payments.provider, PaymentMode::Live);
        assert_eq!(jazzcash.merchant_id, "MC12345");
        assert_eq!(
            jazzcash.endpoint.as_str(),
            integrations::payments::jazzcash::SANDBOX_ENDPOINT
        );
        // The inquiry API lives on the same host by default.
        assert_eq!(
            jazzcash.inquiry_endpoint.as_str(),
            "https://sandbox.jazzcash.com.pk/ApplicationAPI/API/PaymentInquiry/Inquire"
        );
        let debug = format!("{config:?}");
        assert!(!debug.contains("hunter2-jc") && !debug.contains("salty-jc"));

        vars.insert("JAZZCASH_ENDPOINT", "http://insecure.example/form".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("JAZZCASH_ENDPOINT must be an absolute https URL"),
            "{err}"
        );
        vars.insert(
            "JAZZCASH_ENDPOINT",
            "https://payments.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/"
                .into(),
        );
        let config = load(&vars).unwrap();
        let jazzcash = config.payments.jazzcash.unwrap();
        assert_eq!(
            jazzcash.endpoint.host_str(),
            Some("payments.jazzcash.com.pk")
        );
        assert_eq!(
            jazzcash.inquiry_endpoint.as_str(),
            "https://payments.jazzcash.com.pk/ApplicationAPI/API/PaymentInquiry/Inquire"
        );

        // An explicit inquiry URL: https, or a loopback stub outside staging/production.
        vars.insert(
            "JAZZCASH_INQUIRY_ENDPOINT",
            "https://api.jazzcash.example/inquire".into(),
        );
        assert_eq!(
            load(&vars)
                .unwrap()
                .payments
                .jazzcash
                .unwrap()
                .inquiry_endpoint
                .as_str(),
            "https://api.jazzcash.example/inquire"
        );
        vars.insert(
            "JAZZCASH_INQUIRY_ENDPOINT",
            "http://127.0.0.1:9999/inquire".into(),
        );
        assert!(load(&vars).is_ok());
        vars.insert(
            "JAZZCASH_INQUIRY_ENDPOINT",
            "http://jazzcash.example/inquire".into(),
        );
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("JAZZCASH_INQUIRY_ENDPOINT must be an absolute https URL"),
            "{err}"
        );
    }

    #[test]
    fn deployed_live_payments_refuse_the_sandbox() {
        let mut vars = production();
        vars.extend([
            ("PAYMENT_PROVIDER", "live".to_owned()),
            ("JAZZCASH_MERCHANT_ID", "MC12345".to_owned()),
            ("JAZZCASH_PASSWORD", "hunter2-jc".to_owned()),
            ("JAZZCASH_INTEGRITY_SALT", "salty-jc".to_owned()),
            (
                "JAZZCASH_ENDPOINT",
                integrations::payments::jazzcash::SANDBOX_ENDPOINT.to_owned(),
            ),
        ]);
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("JAZZCASH_ENDPOINT points at the JazzCash sandbox in production"),
            "{err}"
        );
        assert!(
            err.contains("JAZZCASH_INQUIRY_ENDPOINT points at the JazzCash sandbox"),
            "{err}"
        );
        assert!(err.contains("ALLOW_JAZZCASH_SANDBOX=true"), "{err}");

        // A test deployment against the sandbox opts in.
        vars.insert("ALLOW_JAZZCASH_SANDBOX", "true".into());
        assert!(load(&vars).is_ok());
        vars.insert("ALLOW_JAZZCASH_SANDBOX", "maybe".into());
        assert!(
            load(&vars)
                .unwrap_err()
                .to_string()
                .contains("ALLOW_JAZZCASH_SANDBOX")
        );

        // The live host is fine; a sandbox inquiry URL alone is still refused.
        vars.insert("ALLOW_JAZZCASH_SANDBOX", "false".into());
        vars.insert(
            "JAZZCASH_ENDPOINT",
            "https://payments.jazzcash.com.pk/CustomerPortal/transactionmanagement/merchantform/"
                .into(),
        );
        assert!(load(&vars).is_ok());
        vars.insert(
            "JAZZCASH_INQUIRY_ENDPOINT",
            "https://sandbox.jazzcash.com.pk/ApplicationAPI/API/PaymentInquiry/Inquire".into(),
        );
        assert!(load(&vars).is_err());
        // A loopback http stub is never accepted when deployed.
        vars.insert(
            "JAZZCASH_INQUIRY_ENDPOINT",
            "http://127.0.0.1:9999/inquire".into(),
        );
        assert!(load(&vars).is_err());

        // Development may use the sandbox without the flag.
        let mut vars = base();
        vars.extend([
            ("PAYMENT_PROVIDER", "live".to_owned()),
            ("JAZZCASH_MERCHANT_ID", "MC12345".to_owned()),
            ("JAZZCASH_PASSWORD", "p".to_owned()),
            ("JAZZCASH_INTEGRITY_SALT", "s".to_owned()),
            (
                "JAZZCASH_ENDPOINT",
                integrations::payments::jazzcash::SANDBOX_ENDPOINT.to_owned(),
            ),
        ]);
        assert!(load(&vars).is_ok());
    }

    #[test]
    fn smtp_credentials_come_in_pairs() {
        let mut vars = base();
        vars.insert("SMTP_USERNAME", "user".into());
        assert!(load(&vars).is_err());
        vars.insert("SMTP_PASSWORD", "pass".into());
        assert!(load(&vars).is_ok());
    }

    fn phc(password: &str) -> String {
        use argon2::PasswordHasher as _;
        argon2::Argon2::default()
            .hash_password(password.as_bytes())
            .unwrap()
            .to_string()
    }

    fn owner_hashes(vars: &mut HashMap<&'static str, String>, email: &str, password: &str) {
        vars.insert(
            "PLATFORM_ADMIN_EMAIL_HASH",
            hex::encode(platform_email_hash(email)),
        );
        vars.insert("PLATFORM_ADMIN_PASSWORD_HASH", phc(password));
    }

    #[test]
    fn owner_console_is_off_without_hashes() {
        let config = load(&base()).unwrap();
        assert!(config.platform_admin.is_none());
        assert_eq!(config.console_key_prefix, "tr");
    }

    #[test]
    fn owner_console_needs_both_hashes() {
        let mut vars = base();
        owner_hashes(&mut vars, " Owner@Example.PK ", "Chai-Paratha-Owner-2026");
        let config = load(&vars).unwrap();
        let owner = config.platform_admin.as_ref().unwrap();
        assert_eq!(owner.email_hash, platform_email_hash("owner@example.pk"));
        assert!(!format!("{config:?}").contains("argon2id"), "hash redacted");

        let mut only_email = vars.clone();
        only_email.remove("PLATFORM_ADMIN_PASSWORD_HASH");
        let err = load(&only_email).unwrap_err().to_string();
        assert!(err.contains("must be set together"), "{err}");
        let mut only_password = vars.clone();
        only_password.insert("PLATFORM_ADMIN_EMAIL_HASH", "  ".into());
        let err = load(&only_password).unwrap_err().to_string();
        assert!(err.contains("must be set together"), "{err}");
    }

    #[test]
    fn owner_console_hashes_are_validated() {
        let mut vars = base();
        vars.insert("PLATFORM_ADMIN_EMAIL_HASH", "owner@example.pk".into());
        vars.insert("PLATFORM_ADMIN_PASSWORD_HASH", "hunter2".into());
        let err = load(&vars).unwrap_err().to_string();
        assert!(
            err.contains("PLATFORM_ADMIN_EMAIL_HASH must be 64 hex"),
            "{err}"
        );
        assert!(
            err.contains("PLATFORM_ADMIN_PASSWORD_HASH must be an argon2id"),
            "{err}"
        );

        // A PHC string pasted with its single quotes still works; uppercase hex too.
        let mut vars = base();
        owner_hashes(&mut vars, "owner@example.pk", "Chai-Paratha-Owner-2026");
        let quoted = format!("'{}'", vars["PLATFORM_ADMIN_PASSWORD_HASH"]);
        let upper = vars["PLATFORM_ADMIN_EMAIL_HASH"].to_ascii_uppercase();
        vars.insert("PLATFORM_ADMIN_PASSWORD_HASH", quoted);
        vars.insert("PLATFORM_ADMIN_EMAIL_HASH", upper);
        assert!(load(&vars).unwrap().platform_admin.is_some());
    }

    #[test]
    fn deployed_envs_refuse_the_dev_owner_login() {
        let mut vars = base();
        vars.insert("APP_ENV", "production".into());
        vars.insert(
            "TOKEN_ENCRYPTION_KEY",
            "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=".into(),
        );
        owner_hashes(
            &mut vars,
            DEV_PLATFORM_ADMIN_EMAIL,
            "Chai-Paratha-Owner-2026",
        );
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("development owner login"), "{err}");

        // The dev password with a fresh salt is refused too.
        owner_hashes(&mut vars, "owner@example.pk", DEV_PLATFORM_ADMIN_PASSWORD);
        let err = load(&vars).unwrap_err().to_string();
        assert!(err.contains("development owner password"), "{err}");

        owner_hashes(&mut vars, "owner@example.pk", "Chai-Paratha-Owner-2026");
        assert!(load(&vars).unwrap().platform_admin.is_some());

        // Development accepts the dev login.
        let mut vars = base();
        owner_hashes(
            &mut vars,
            DEV_PLATFORM_ADMIN_EMAIL,
            DEV_PLATFORM_ADMIN_PASSWORD,
        );
        assert!(load(&vars).unwrap().platform_admin.is_some());
    }

    #[test]
    fn secrets_are_redacted_in_debug_output() {
        let mut vars = base();
        vars.insert("SMTP_USERNAME", "user".into());
        vars.insert("SMTP_PASSWORD", "hunter2-smtp".into());
        let debug = format!("{:?}", load(&vars).unwrap());
        assert!(!debug.contains("hunter2-smtp"));
        assert!(!debug.contains("dealpakki:dealpakki@"));
        assert!(!debug.contains(DEV_KEY));
    }
}
