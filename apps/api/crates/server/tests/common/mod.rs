//! Test harness: the real router + real Postgres (per-test database from
//! `#[sqlx::test]`) + real Redis, with an in-memory mailer.
//!
//! Redis outlives test runs, so anything rate-limited per email or IP must use a fresh
//! value per test: [`unique_email`] and the random [`TestApp::client_ip`].

// Each test binary uses a different subset of these helpers.
#![allow(dead_code)]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt as _;
use integrations::instagram::{MOCK_PERSONAS, MockLogin};
use integrations::{InMemoryMailer, InstagramProvider, MockInstagramProvider, OutgoingEmail};
use secrecy::SecretString;
use serde_json::{Value, json};
use server::config::Config;
use server::state::{AppState, PaymentProviders};
use sqlx::PgPool;
use tower::ServiceExt as _;
use url::Url;
use uuid::Uuid;

pub const APP_ORIGIN: &str = "http://localhost:3000";
pub const PROBLEM_JSON: &str = "application/problem+json";
/// Nothing listens here, so Redis calls fail fast (connection refused).
pub const DEAD_REDIS_URL: &str = "redis://127.0.0.1:1";
/// A password that passes every rule.
pub const PASSWORD: &str = "Chai-Paratha-2026";

pub fn redis_url() -> String {
    std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_owned())
}

/// A never-before-used address, so per-email rate limits don't leak between runs.
pub fn unique_email(tag: &str) -> String {
    format!("{tag}-{}@example.com", Uuid::new_v4().simple())
}

pub fn test_config(redis_url: &str) -> Config {
    test_config_with(redis_url, &[])
}

/// [`test_config`] with some variables replaced or added.
pub fn test_config_with(redis_url: &str, overrides: &[(&'static str, &str)]) -> Config {
    let mut vars: HashMap<&str, String> = HashMap::from([
        ("APP_ENV", "test".to_owned()),
        ("APP_BASE_URL", APP_ORIGIN.to_owned()),
        ("API_BIND_ADDR", "127.0.0.1:0".to_owned()),
        (
            "DATABASE_URL",
            "postgres://unused:unused@localhost:5432/unused".to_owned(),
        ),
        ("REDIS_URL", redis_url.to_owned()),
        ("SMTP_HOST", "localhost".to_owned()),
        ("SMTP_PORT", "1025".to_owned()),
        (
            "EMAIL_FROM",
            "CollabSeal <no-reply@collabseal.local>".to_owned(),
        ),
        (
            "TOKEN_ENCRYPTION_KEY",
            "ZGV2LW9ubHktZGV2LW9ubHktZGV2LW9ubHktMzJieXQ=".to_owned(),
        ),
    ]);
    for (key, value) in overrides {
        vars.insert(key, (*value).to_owned());
    }
    let mut config =
        Config::from_lookup(|key| vars.get(key).cloned()).expect("test config is valid");
    // Tests share one Redis: each app gets its own console keys (traffic counters,
    // rollup markers, cached responses, the global console sign-in budget).
    config.console_key_prefix = format!("trt{}", Uuid::new_v4().simple());
    config
}

/// The development owner console login (`.env.example`).
pub const OWNER_EMAIL: &str = "owner@demo.pk";
pub const OWNER_PASSWORD: &str = "DealPakki-owner-1";
pub const OWNER_EMAIL_HASH: &str =
    "eb4a849ddd9ea348d0e952cf1059f6a5020f616986b9a693b3876fbe4a62ebf5";
pub const OWNER_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$gXsLN1ybdY9775zGFAWjFw$Si8ADEq8LUBQAJoulw0RFtKEiRRFbDV0ZsvZjkGvojk";

/// A test config with the owner console enabled (the development login).
pub fn owner_config() -> Config {
    test_config_with(
        &redis_url(),
        &[
            ("PLATFORM_ADMIN_EMAIL_HASH", OWNER_EMAIL_HASH),
            ("PLATFORM_ADMIN_PASSWORD_HASH", OWNER_PASSWORD_HASH),
        ],
    )
}

/// An app with the owner console enabled.
pub async fn spawn_owner_app(db: PgPool) -> TestApp {
    spawn_app_with_config(db, owner_config()).await
}

/// A config for a deployed environment (real-looking key, optional extra variables).
pub fn deployed_config(env: &str, overrides: &[(&'static str, &str)]) -> Config {
    let mut all = vec![
        ("APP_ENV", env),
        (
            "TOKEN_ENCRYPTION_KEY",
            "q83vEjRWeJq83vEjRWeJq83vEjRWeJq83vEjRWeJq80=",
        ),
    ];
    all.extend_from_slice(overrides);
    test_config_with(&redis_url(), &all)
}

pub struct TestApp {
    pub router: Router,
    pub state: AppState,
    pub mailer: InMemoryMailer,
    pub db: PgPool,
    /// Unique per app so rate-limit buckets never collide across tests or runs.
    pub client_ip: IpAddr,
}

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl TestResponse {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| {
            panic!(
                "response body is not JSON ({e}): {}",
                String::from_utf8_lossy(&self.body)
            )
        })
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// The raw `Set-Cookie` header for `dp_session`, if any.
    pub fn session_set_cookie(&self) -> Option<&str> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with("dp_session="))
    }

    /// The raw `Set-Cookie` header for `dp_owner`, if any.
    pub fn owner_set_cookie(&self) -> Option<&str> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with("dp_owner="))
    }

    /// The new `dp_owner` token, if the response set a non-empty one.
    pub fn owner_token(&self) -> Option<String> {
        let cookie = self.owner_set_cookie()?;
        let value = cookie.strip_prefix("dp_owner=")?.split(';').next()?;
        (!value.is_empty()).then(|| value.to_owned())
    }

    /// The new `dp_session` token, if the response set a non-empty one.
    pub fn session_token(&self) -> Option<String> {
        let cookie = self.session_set_cookie()?;
        let value = cookie.strip_prefix("dp_session=")?.split(';').next()?;
        (!value.is_empty()).then(|| value.to_owned())
    }

    /// Asserts a problem+json response with `status` and `code`.
    #[track_caller]
    pub fn assert_problem(&self, status: StatusCode, code: &str) {
        assert_eq!(
            self.status,
            status,
            "body: {}",
            String::from_utf8_lossy(&self.body)
        );
        assert_eq!(self.header("content-type"), Some(PROBLEM_JSON));
        assert_eq!(self.json()["code"], code);
    }
}

/// Builder for API requests. POSTs carry `Origin: APP_ORIGIN` unless told otherwise.
pub struct ApiRequest {
    method: Method,
    uri: String,
    origin: Option<String>,
    cookie: Option<String>,
    headers: Vec<(String, String)>,
    content_type: Option<String>,
    body: Option<String>,
}

impl ApiRequest {
    pub fn new(method: Method, uri: &str) -> Self {
        let origin = (method != Method::GET).then(|| APP_ORIGIN.to_owned());
        Self {
            method,
            uri: uri.to_owned(),
            origin,
            cookie: None,
            headers: Vec::new(),
            content_type: None,
            body: None,
        }
    }

    pub fn get(uri: &str) -> Self {
        Self::new(Method::GET, uri)
    }

    pub fn post(uri: &str) -> Self {
        Self::new(Method::POST, uri)
    }

    pub fn json(mut self, body: &Value) -> Self {
        self.content_type = Some("application/json".to_owned());
        self.body = Some(body.to_string());
        self
    }

    pub fn raw(mut self, content_type: &str, body: impl Into<String>) -> Self {
        self.content_type = Some(content_type.to_owned());
        self.body = Some(body.into());
        self
    }

    pub fn cookie(mut self, token: &str) -> Self {
        self.cookie = Some(token.to_owned());
        self
    }

    /// Sends the owner console cookie (`dp_owner`).
    pub fn owner(self, token: &str) -> Self {
        self.header("cookie", &format!("lang=ur; dp_owner={token}"))
    }

    pub fn origin(mut self, origin: Option<&str>) -> Self {
        self.origin = origin.map(str::to_owned);
        self
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn build(self) -> Request<Body> {
        let mut builder = Request::builder().method(self.method).uri(self.uri);
        if let Some(origin) = self.origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        if let Some(token) = self.cookie {
            builder = builder.header(header::COOKIE, format!("theme=dark; dp_session={token}"));
        }
        if let Some(content_type) = self.content_type {
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        for (name, value) in self.headers {
            builder = builder.header(name, value);
        }
        builder
            .body(self.body.map_or_else(Body::empty, Body::from))
            .expect("valid request")
    }
}

/// A brand created through the API, with its session.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub user_id: Uuid,
    pub email: String,
    pub password: String,
    pub token: String,
}

pub async fn spawn_app(db: PgPool) -> TestApp {
    spawn_app_with(db, &redis_url(), InMemoryMailer::new()).await
}

// Async like `spawn_app`, so call sites read the same.
#[allow(clippy::unused_async)]
pub async fn spawn_app_with(db: PgPool, redis_url: &str, mailer: InMemoryMailer) -> TestApp {
    let config = test_config(redis_url);
    let redis = server::state::connect_redis(&SecretString::from(redis_url))
        .expect("redis connection manager");
    let state = AppState::new(
        Arc::new(config),
        db.clone(),
        redis,
        Arc::new(mailer.clone()),
    )
    .expect("app state");
    app_from_state(state, db, mailer)
}

/// An app with `config` (providers chosen by the config, startup checks included).
// Async like `spawn_app`, so call sites read the same.
#[allow(clippy::unused_async)]
pub async fn spawn_app_with_config(db: PgPool, config: Config) -> TestApp {
    let mailer = InMemoryMailer::new();
    let redis = server::state::connect_redis(&SecretString::from(redis_url()))
        .expect("redis connection manager");
    let state = AppState::new(
        Arc::new(config),
        db.clone(),
        redis,
        Arc::new(mailer.clone()),
    )
    .expect("app state");
    app_from_state(state, db, mailer)
}

/// An app with `config` and an explicit Instagram provider (no startup checks).
// Async like `spawn_app`, so call sites read the same.
#[allow(clippy::unused_async)]
pub async fn spawn_app_with_instagram(
    db: PgPool,
    config: Config,
    instagram: Arc<dyn InstagramProvider>,
) -> TestApp {
    let mailer = InMemoryMailer::new();
    let redis = server::state::connect_redis(&SecretString::from(redis_url()))
        .expect("redis connection manager");
    let payments = PaymentProviders::mock(
        server::state::mock_payment_provider(&config).expect("mock payment provider"),
    );
    let state = AppState::with_providers(
        Arc::new(config),
        db.clone(),
        redis,
        Arc::new(mailer.clone()),
        instagram,
        payments,
    );
    app_from_state(state, db, mailer)
}

fn app_from_state(state: AppState, db: PgPool, mailer: InMemoryMailer) -> TestApp {
    let router = server::router(&state).expect("router");
    TestApp {
        router,
        state,
        mailer,
        db,
        client_ip: random_ip(),
    }
}

/// The mock provider as the app builds it for [`test_config`].
pub fn mock_instagram() -> Arc<dyn InstagramProvider> {
    Arc::new(MockInstagramProvider::new(
        Url::parse(&format!("{APP_ORIGIN}/api/v1/dev/instagram/authorize")).expect("url"),
        Url::parse(&format!("{APP_ORIGIN}/api/v1/auth/instagram/callback")).expect("url"),
    ))
}

fn random_ip() -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(Uuid::new_v4().as_u128()))
}

impl TestApp {
    /// Sends `request` as if it came from [`TestApp::client_ip`].
    pub async fn send(&self, mut request: Request<Body>) -> TestResponse {
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::new(self.client_ip, 54_321)));
        let response = self
            .router
            .clone()
            .oneshot(request)
            .await
            .expect("router is infallible");
        let status = response.status();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes();
        TestResponse {
            status,
            headers,
            body,
        }
    }

    pub async fn call(&self, request: ApiRequest) -> TestResponse {
        self.send(request.build()).await
    }

    pub async fn get(&self, uri: &str) -> TestResponse {
        self.call(ApiRequest::get(uri)).await
    }

    /// POSTs a JSON body with our `Origin`.
    pub async fn post_json(&self, uri: &str, body: &Value) -> TestResponse {
        self.call(ApiRequest::post(uri).json(body)).await
    }

    pub async fn me(&self, token: &str) -> TestResponse {
        self.call(ApiRequest::get("/api/v1/me").cookie(token)).await
    }

    pub async fn signup_brand(
        &self,
        email: &str,
        password: &str,
        brand_name: &str,
    ) -> TestResponse {
        self.post_json(
            "/api/v1/auth/brand/signup",
            &json!({"email": email, "password": password, "brand_name": brand_name}),
        )
        .await
    }

    /// Signs up a brand with a fresh email and [`PASSWORD`]; asserts 201.
    pub async fn signup(&self, tag: &str) -> SignedIn {
        let email = unique_email(tag);
        let res = self.signup_brand(&email, PASSWORD, "Chai Co.").await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let user_id = res.json()["user"]["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("user id");
        SignedIn {
            user_id,
            email,
            password: PASSWORD.to_owned(),
            token: res.session_token().expect("session cookie"),
        }
    }

    /// `POST /platform/signin`.
    pub async fn owner_signin(&self, email: &str, password: &str) -> TestResponse {
        self.post_json(
            "/api/v1/platform/signin",
            &json!({"email": email, "password": password}),
        )
        .await
    }

    /// Signs the owner in (development login); asserts 200 and returns the token.
    pub async fn owner(&self) -> String {
        let res = self.owner_signin(OWNER_EMAIL, OWNER_PASSWORD).await;
        assert_eq!(
            res.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        res.owner_token().expect("owner cookie")
    }

    /// `GET` an owner console route with the owner cookie.
    pub async fn owner_get(&self, token: &str, uri: &str) -> TestResponse {
        self.call(ApiRequest::get(uri).owner(token)).await
    }

    pub async fn signin(&self, email: &str, password: &str) -> TestResponse {
        self.post_json(
            "/api/v1/auth/signin",
            &json!({"email": email, "password": password}),
        )
        .await
    }

    /// Waits for background work (emails) to finish.
    pub async fn settle(&self) {
        assert!(
            self.state
                .drain_background_tasks(Duration::from_secs(5))
                .await,
            "background tasks did not finish"
        );
    }

    /// Emails sent to `address` so far (after waiting for background sends).
    pub async fn emails_to(&self, address: &str) -> Vec<OutgoingEmail> {
        self.settle().await;
        self.mailer
            .sent()
            .into_iter()
            .filter(|email| email.to.as_str() == address)
            .collect()
    }

    /// The token from the newest email to `address` linking to `path` (e.g. `/verify-email`).
    pub async fn token_from_email(&self, address: &str, path: &str) -> String {
        let emails = self.emails_to(address).await;
        let email = emails.last().expect("an email was sent");
        token_in(&email.text_body, path).expect("the email contains a token link")
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar::<_, i64>(sql)
            .fetch_one(&self.db)
            .await
            .expect("count query")
    }
}

/// A creator signed in through the mock Instagram flow.
#[derive(Debug, Clone)]
pub struct Creator {
    pub user_id: Uuid,
    pub username: String,
    pub token: String,
}

/// `GET /auth/instagram/start` → the state token and its binding cookie value.
#[derive(Debug, Clone)]
pub struct IgStart {
    pub state: String,
    pub location: String,
}

impl TestApp {
    /// Starts Instagram sign-in; asserts the redirect and returns the state.
    pub async fn ig_start(&self, next: Option<&str>) -> IgStart {
        let uri = match next {
            Some(next) => format!(
                "/api/v1/auth/instagram/start?{}",
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("next", next)
                    .finish()
            ),
            None => "/api/v1/auth/instagram/start".to_owned(),
        };
        let res = self.get(&uri).await;
        assert_eq!(
            res.status,
            StatusCode::FOUND,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let location = res.header("location").expect("location").to_owned();
        let state = Url::parse(&location)
            .expect("absolute authorize URL")
            .query_pairs()
            .find(|(k, _)| k == "state")
            .map(|(_, v)| v.into_owned())
            .expect("state in the authorize URL");
        let cookie = res
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with("dp_ig_state="))
            .expect("state cookie");
        assert!(
            cookie.starts_with(&format!("dp_ig_state={state};")),
            "{cookie}"
        );
        IgStart { state, location }
    }

    /// Calls the callback with `pairs` as the query and (optionally) the state cookie
    /// and a session cookie.
    pub async fn ig_callback(
        &self,
        pairs: &[(&str, &str)],
        state_cookie: Option<&str>,
        session: Option<&str>,
    ) -> TestResponse {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
        let mut request = ApiRequest::get(&format!(
            "/api/v1/auth/instagram/callback?{}",
            query.finish()
        ));
        if let Some(state) = state_cookie {
            request = request.header("cookie", &format!("dp_ig_state={state}"));
        }
        if let Some(token) = session {
            request = request.cookie(token);
        }
        self.call(request).await
    }

    /// The full mock flow for `login` (start → consent → callback).
    pub async fn ig_login(&self, login: &MockLogin, next: Option<&str>) -> TestResponse {
        let start = self.ig_start(next).await;
        let code = login.code();
        self.ig_callback(
            &[("code", &code), ("state", &start.state)],
            Some(&start.state),
            None,
        )
        .await
    }

    /// Signs in a new creator as the demo persona at `index`; asserts success.
    pub async fn creator(&self, index: usize) -> Creator {
        let login = MOCK_PERSONAS[index].login();
        let res = self.ig_login(&login, None).await;
        assert_eq!(
            res.status,
            StatusCode::FOUND,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let token = res
            .session_token()
            .unwrap_or_else(|| panic!("no session; redirected to {:?}", res.header("location")));
        let me = self.me(&token).await.json();
        Creator {
            user_id: me["user"]["id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .expect("user id"),
            username: login.username,
            token,
        }
    }

    /// A creator who finished onboarding (fashion, Lahore, a reel rate, paid only).
    pub async fn onboarded_creator(&self, index: usize) -> Creator {
        let creator = self.creator(index).await;
        let res = self
            .call(
                ApiRequest::new(Method::PATCH, "/api/v1/me/creator-profile")
                    .cookie(&creator.token)
                    .json(&json!({
                        "niche": "fashion",
                        "city": "lahore",
                        "rate_reel_paisa": 1_500_000,
                        "paid_only": true
                    })),
            )
            .await;
        assert_eq!(
            res.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        creator
    }
}

/// Extracts the token from `{APP_ORIGIN}{path}?token=<43 chars>` in `text`.
pub fn token_in(text: &str, path: &str) -> Option<String> {
    let marker = format!("{APP_ORIGIN}{path}?token=");
    let start = text.find(&marker)? + marker.len();
    let token: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    (token.len() == 43).then_some(token)
}

// ---------------------------------------------------------------- billing helpers

/// JazzCash test credentials (live payment mode in tests).
pub const JAZZCASH_MERCHANT_ID: &str = "MC12345";
pub const JAZZCASH_SALT: &str = "test-integrity-salt";

/// A test config with `PAYMENT_PROVIDER=live` and JazzCash test credentials. The
/// Status Inquiry points at a closed port (fails fast): use [`spawn_jazzcash_app`] for
/// tests that need JazzCash to answer.
pub fn live_payments_config() -> Config {
    live_payments_config_at("http://127.0.0.1:1/ApplicationAPI/API/PaymentInquiry/Inquire")
}

/// [`live_payments_config`] with the Status Inquiry at `inquiry`.
pub fn live_payments_config_at(inquiry: &str) -> Config {
    test_config_with(
        &redis_url(),
        &[
            ("PAYMENT_PROVIDER", "live"),
            ("JAZZCASH_MERCHANT_ID", JAZZCASH_MERCHANT_ID),
            ("JAZZCASH_PASSWORD", "test-password"),
            ("JAZZCASH_INTEGRITY_SALT", JAZZCASH_SALT),
            (
                "JAZZCASH_ENDPOINT",
                integrations::payments::jazzcash::SANDBOX_ENDPOINT,
            ),
            ("JAZZCASH_INQUIRY_ENDPOINT", inquiry),
        ],
    )
}

/// What the stub Status Inquiry answers for a transaction.
#[derive(Debug, Clone)]
pub enum InquiryAnswer {
    /// `000` / `000` with this amount (paisa).
    Paid(i64),
    /// The inquiry worked; the payment has this response code (`157` pending, `199`
    /// declined…).
    Payment(&'static str),
    /// The inquiry itself fails (unknown transaction).
    Unknown,
    /// HTTP 500.
    ServerError,
    /// A paid answer (this amount) whose hash does not verify.
    BadHash(i64),
}

/// A stub of JazzCash's Status Inquiry API (signed with [`JAZZCASH_SALT`]). Unset
/// transactions answer [`InquiryAnswer::Unknown`].
#[derive(Clone, Default)]
pub struct JazzCashStub {
    answers: Arc<std::sync::Mutex<HashMap<String, InquiryAnswer>>>,
}

impl JazzCashStub {
    /// Sets the answer for `order_id`'s transaction.
    pub fn answer(&self, order_id: Uuid, answer: InquiryAnswer) {
        self.answers
            .lock()
            .expect("stub answers")
            .insert(integrations::payments::jazzcash::txn_ref(order_id), answer);
    }

    /// Inquiries received so far.
    pub async fn calls(server: &wiremock::MockServer) -> usize {
        server.received_requests().await.map_or(0, |r| r.len())
    }
}

impl wiremock::Respond for JazzCashStub {
    fn respond(&self, request: &wiremock::Request) -> wiremock::ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or_default();
        let reference = body["pp_TxnRefNo"].as_str().unwrap_or_default().to_owned();
        let answer = self
            .answers
            .lock()
            .expect("stub answers")
            .get(&reference)
            .cloned()
            .unwrap_or(InquiryAnswer::Unknown);
        let (response_code, payment_code, amount) = match &answer {
            InquiryAnswer::ServerError => return wiremock::ResponseTemplate::new(500),
            InquiryAnswer::Paid(amount) | InquiryAnswer::BadHash(amount) => {
                ("000", "000", amount.to_string())
            }
            InquiryAnswer::Payment(code) => ("000", *code, String::new()),
            InquiryAnswer::Unknown => ("110", "", String::new()),
        };
        let mut fields: Vec<(String, String)> = [
            ("pp_ResponseCode", response_code),
            ("pp_ResponseMessage", "stub"),
            ("pp_PaymentResponseCode", payment_code),
            ("pp_PaymentResponseMessage", "Stub payment message"),
            ("pp_TxnRefNo", reference.as_str()),
            ("pp_MerchantID", JAZZCASH_MERCHANT_ID),
            ("pp_Amount", amount.as_str()),
        ]
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
        let mut hash = integrations::payments::jazzcash::secure_hash(JAZZCASH_SALT, &fields);
        if matches!(answer, InquiryAnswer::BadHash(_)) {
            hash = integrations::payments::jazzcash::secure_hash("another-salt", &fields);
        }
        fields.push(("pp_SecureHash".to_owned(), hash));
        let object: serde_json::Map<String, Value> = fields
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        wiremock::ResponseTemplate::new(200).set_body_json(Value::Object(object))
    }
}

/// An app in live payment mode whose JazzCash Status Inquiry is a [`JazzCashStub`].
/// Keep the returned server alive for the test.
pub async fn spawn_jazzcash_app(db: PgPool) -> (TestApp, JazzCashStub, wiremock::MockServer) {
    let stub = JazzCashStub::default();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path(
            "/ApplicationAPI/API/PaymentInquiry/Inquire",
        ))
        .respond_with(stub.clone())
        .mount(&server)
        .await;
    let config = live_payments_config_at(&format!(
        "{}/ApplicationAPI/API/PaymentInquiry/Inquire",
        server.uri()
    ));
    let app = spawn_app_with_config(db, config).await;
    (app, stub, server)
}

impl TestApp {
    /// A brand with a verified email.
    pub async fn verified_brand(&self, tag: &str) -> SignedIn {
        let brand = self.signup(tag).await;
        sqlx::query("UPDATE users SET email_verified_at = now() WHERE id = $1")
            .bind(brand.user_id)
            .execute(&self.db)
            .await
            .expect("verify brand");
        brand
    }

    /// A signed-in admin.
    pub async fn admin(&self) -> SignedIn {
        let email = unique_email("admin");
        let created = server::admin::create_admin(&self.db, &email, PASSWORD)
            .await
            .expect("admin");
        let user_id = match created {
            server::admin::CreateAdminOutcome::Created(id)
            | server::admin::CreateAdminOutcome::Updated(id) => id,
        };
        let res = self.signin(&email, PASSWORD).await;
        assert_eq!(
            res.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        SignedIn {
            user_id,
            email,
            password: PASSWORD.to_owned(),
            token: res.session_token().expect("session cookie"),
        }
    }

    /// `POST /billing/checkout`.
    pub async fn checkout(&self, token: &str, product: &str, method: &str) -> TestResponse {
        self.call(
            ApiRequest::post("/api/v1/billing/checkout")
                .cookie(token)
                .json(&json!({"product": product, "method": method})),
        )
        .await
    }

    /// Starts a checkout that must succeed; returns `(order_id, action)`.
    pub async fn start_checkout(&self, token: &str, product: &str) -> (Uuid, Value) {
        let res = self.checkout(token, product, "jazzcash").await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let body = res.json();
        let order_id = body["order_id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("order id");
        (order_id, body["action"].clone())
    }

    /// Posts the mock checkout form for `order_id` (as the mock page renders it, with
    /// `result` and optional field overrides).
    pub async fn mock_complete(
        &self,
        order_id: Uuid,
        result: &str,
        overrides: &[(&str, &str)],
    ) -> TestResponse {
        let mock = self.state.payments.mock_checkout().expect("mock mode");
        let amount: i64 = sqlx::query_scalar("SELECT amount_paisa FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&self.db)
            .await
            .expect("order");
        let mut fields: Vec<(String, String)> = vec![
            ("order_id".into(), order_id.to_string()),
            ("amount_paisa".into(), amount.to_string()),
            ("signature".into(), mock.sign(order_id)),
            ("result".into(), result.into()),
        ];
        for (name, value) in overrides {
            match fields.iter_mut().find(|(k, _)| k == name) {
                Some(slot) => (*value).clone_into(&mut slot.1),
                None => fields.push(((*name).to_owned(), (*value).to_owned())),
            }
        }
        self.post_form(
            &format!("/api/v1/dev/payments/{order_id}/complete"),
            &fields,
        )
        .await
    }

    /// Posts an `application/x-www-form-urlencoded` body (no `Origin`, like a provider
    /// return).
    pub async fn post_form(&self, uri: &str, fields: &[(String, String)]) -> TestResponse {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        for (name, value) in fields {
            form.append_pair(name, value);
        }
        self.call(
            ApiRequest::post(uri)
                .origin(None)
                .raw("application/x-www-form-urlencoded", form.finish()),
        )
        .await
    }

    /// Asserts `wallets.sparks == SUM(spark_ledger.delta)` for `user_id`; returns it.
    pub async fn assert_ledger_invariant(&self, user_id: Uuid) -> i64 {
        let (wallet, ledger): (Option<i32>, Option<i64>) = sqlx::query_as(
            "SELECT (SELECT sparks FROM wallets WHERE user_id = $1), \
                    (SELECT SUM(delta)::bigint FROM spark_ledger WHERE user_id = $1)",
        )
        .bind(user_id)
        .fetch_one(&self.db)
        .await
        .expect("ledger query");
        let wallet = i64::from(wallet.unwrap_or(0));
        assert_eq!(wallet, ledger.unwrap_or(0), "wallet == ledger sum");
        wallet
    }

    /// The order's `status`.
    pub async fn order_status(&self, order_id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM orders WHERE id = $1")
            .bind(order_id)
            .fetch_one(&self.db)
            .await
            .expect("order")
    }
}

// ---------------------------------------------------------------- deal helpers

/// A valid paid offer to `username` (deadline in 10 days, payment due 7 days later).
pub fn offer_body(username: &str) -> Value {
    let today = domain::calendar::karachi_date(time::OffsetDateTime::now_utc());
    let deadline = today + time::Duration::days(10);
    let due = deadline + time::Duration::days(7);
    json!({
        "creator_username": username,
        "title": "Winter lawn launch",
        "brief": "Show the new prints.\nTag us in every post.",
        "deliverables": [
            {"kind": "reel", "count": 1, "notes": "30-60 seconds"},
            {"kind": "story", "count": 2}
        ],
        "compensation": "paid",
        "amount_paisa": 2_500_000,
        "deadline": deadline.to_string(),
        "payment_due": due.to_string(),
    })
}

impl TestApp {
    /// Credits `sparks` to `user_id` through the ledger (`admin_adjust`).
    pub async fn grant_sparks(&self, user_id: Uuid, sparks: i32) {
        let mut conn = self.db.acquire().await.expect("connection");
        server::repo::sparks::record(
            &mut conn,
            &server::repo::sparks::LedgerEntry {
                user_id,
                delta: sparks,
                reason: server::repo::sparks::LedgerReason::AdminAdjust,
                reference: None,
                note: Some("test"),
            },
        )
        .await
        .expect("grant sparks");
    }

    /// A verified brand holding `sparks` Sparks.
    pub async fn brand_with_sparks(&self, tag: &str, sparks: i32) -> SignedIn {
        let brand = self.verified_brand(tag).await;
        if sparks > 0 {
            self.grant_sparks(brand.user_id, sparks).await;
        }
        brand
    }

    /// The user's wallet balance (asserting it equals the ledger sum).
    pub async fn sparks(&self, user_id: Uuid) -> i64 {
        self.assert_ledger_invariant(user_id).await
    }

    /// Gives the user a verified email address.
    pub async fn verify_email_as(&self, user_id: Uuid, email: &str) {
        sqlx::query(
            "UPDATE users SET email = $2::text::citext, email_verified_at = now() WHERE id = $1",
        )
        .bind(user_id)
        .bind(email)
        .execute(&self.db)
        .await
        .expect("set email");
    }

    /// `POST /deals`.
    pub async fn send_offer(&self, token: &str, body: &Value) -> TestResponse {
        self.call(ApiRequest::post("/api/v1/deals").cookie(token).json(body))
            .await
    }

    /// Sends a valid offer to `username`; asserts 201 and returns the deal id.
    pub async fn offer(&self, token: &str, username: &str) -> Uuid {
        let res = self.send_offer(token, &offer_body(username)).await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        res.json()["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("deal id")
    }

    /// `POST /deals/{id}/{action}` with an optional JSON body.
    pub async fn deal_action(
        &self,
        token: &str,
        id: Uuid,
        action: &str,
        body: Option<&Value>,
    ) -> TestResponse {
        let mut request = ApiRequest::post(&format!("/api/v1/deals/{id}/{action}")).cookie(token);
        if let Some(body) = body {
            request = request.json(body);
        }
        self.call(request).await
    }

    /// `GET /deals/{id}`.
    pub async fn get_deal(&self, token: &str, id: Uuid) -> TestResponse {
        self.call(ApiRequest::get(&format!("/api/v1/deals/{id}")).cookie(token))
            .await
    }

    /// `POST /deals/{id}/messages`.
    pub async fn post_message(&self, token: &str, id: Uuid, body: &str) -> TestResponse {
        self.call(
            ApiRequest::post(&format!("/api/v1/deals/{id}/messages"))
                .cookie(token)
                .json(&json!({"body": body})),
        )
        .await
    }

    /// The deal's `status` column.
    pub async fn deal_status(&self, id: Uuid) -> String {
        sqlx::query_scalar("SELECT status FROM deals WHERE id = $1")
            .bind(id)
            .fetch_one(&self.db)
            .await
            .expect("deal")
    }

    /// Ledger rows of `reason` referencing deal `id`.
    pub async fn deal_ledger_rows(&self, id: Uuid, reason: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM spark_ledger WHERE ref_type = 'deal' AND ref_id = $1 AND reason = $2",
        )
        .bind(id)
        .bind(reason)
        .fetch_one(&self.db)
        .await
        .expect("ledger rows")
    }

    /// `(kind, read)` of the user's notifications, newest first.
    pub async fn notification_kinds(&self, user_id: Uuid) -> Vec<(String, bool)> {
        sqlx::query_as::<_, (String, bool)>(
            "SELECT kind, read_at IS NOT NULL FROM notifications WHERE user_id = $1 ORDER BY created_at DESC, id DESC",
        )
        .bind(user_id)
        .fetch_all(&self.db)
        .await
        .expect("notifications")
    }
}

// ---------------------------------------------------------------- delivery helpers

/// What [`ScriptedInstagram`] answers when a deal post is verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostLookup {
    /// Like the mock: any post or reel permalink is found, with made-up metrics.
    Found,
    /// The post is not among the creator's recent media.
    NotFound,
    /// Instagram is down.
    Fail,
}

/// The mock Instagram provider with post verification scripted per test.
pub struct ScriptedInstagram {
    inner: MockInstagramProvider,
    lookup: std::sync::Mutex<PostLookup>,
    /// Post lookups made so far.
    pub lookups: std::sync::atomic::AtomicUsize,
}

impl ScriptedInstagram {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: MockInstagramProvider::new(
                Url::parse(&format!("{APP_ORIGIN}/api/v1/dev/instagram/authorize")).expect("url"),
                Url::parse(&format!("{APP_ORIGIN}/api/v1/auth/instagram/callback")).expect("url"),
            ),
            lookup: std::sync::Mutex::new(PostLookup::Found),
            lookups: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    pub fn set(&self, lookup: PostLookup) {
        *self.lookup.lock().expect("lookup lock") = lookup;
    }

    pub fn lookup_count(&self) -> usize {
        self.lookups.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl InstagramProvider for ScriptedInstagram {
    fn authorize_url(&self, state: &str) -> Url {
        self.inner.authorize_url(state)
    }
    async fn exchange_code(
        &self,
        code: &str,
    ) -> Result<integrations::InstagramToken, integrations::ProviderError> {
        self.inner.exchange_code(code).await
    }
    async fn long_lived_token(
        &self,
        token: &SecretString,
    ) -> Result<integrations::InstagramToken, integrations::ProviderError> {
        self.inner.long_lived_token(token).await
    }
    async fn refresh_token(
        &self,
        token: &SecretString,
    ) -> Result<integrations::InstagramToken, integrations::ProviderError> {
        self.inner.refresh_token(token).await
    }
    async fn fetch_profile(
        &self,
        token: &SecretString,
    ) -> Result<integrations::InstagramProfile, integrations::ProviderError> {
        self.inner.fetch_profile(token).await
    }
    async fn fetch_media(
        &self,
        token: &SecretString,
    ) -> Result<Vec<integrations::InstagramMedia>, integrations::ProviderError> {
        self.inner.fetch_media(token).await
    }
    async fn find_media_by_permalink(
        &self,
        token: &SecretString,
        permalink: &str,
    ) -> Result<Option<integrations::InstagramMedia>, integrations::ProviderError> {
        self.lookups
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let lookup = *self.lookup.lock().expect("lookup lock");
        match lookup {
            PostLookup::Found => self.inner.find_media_by_permalink(token, permalink).await,
            PostLookup::NotFound => Ok(None),
            PostLookup::Fail => Err(integrations::ProviderError::Unavailable("HTTP 503".into())),
        }
    }
}

/// A post permalink as creators paste it.
pub const POST_URL: &str = "https://www.instagram.com/reel/C0deAbc123x/?igsh=MWQ1ZGUxMzBkMA==";
/// [`POST_URL`] normalized.
pub const POST_PERMALINK: &str = "https://www.instagram.com/reel/C0deAbc123x/";

/// How far [`TestApp::deal_at`] takes a deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Offered,
    Accepted,
    Submitted,
    Approved,
    Paid,
    Completed,
}

impl TestApp {
    /// `POST /deals/{id}/submit {post_url}`.
    pub async fn submit_post(&self, token: &str, id: Uuid, post_url: &str) -> TestResponse {
        self.deal_action(token, id, "submit", Some(&json!({"post_url": post_url})))
            .await
    }

    /// Runs `action` and asserts 200.
    pub async fn expect_action(
        &self,
        token: &str,
        id: Uuid,
        action: &str,
        body: Option<&Value>,
    ) -> Value {
        let res = self.deal_action(token, id, action, body).await;
        assert_eq!(
            res.status,
            StatusCode::OK,
            "{action}: {}",
            String::from_utf8_lossy(&res.body)
        );
        res.json()
    }

    /// A deal from `brand` to `creator` (by username) taken to `stage` through the API.
    pub async fn deal_at(
        &self,
        brand: &SignedIn,
        creator: &Creator,
        body: &Value,
        stage: Stage,
    ) -> Uuid {
        let res = self.send_offer(&brand.token, body).await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        let id: Uuid = res.json()["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("deal id");
        let steps: [(Stage, bool, &str, Option<Value>); 5] = [
            (Stage::Accepted, false, "accept", None),
            (
                Stage::Submitted,
                false,
                "submit",
                Some(json!({"post_url": POST_URL})),
            ),
            (Stage::Approved, true, "approve", None),
            (Stage::Paid, true, "mark-paid", Some(json!({}))),
            (Stage::Completed, false, "confirm-payment", None),
        ];
        for (reached, by_brand, action, body) in steps {
            if reached > stage {
                break;
            }
            let token = if by_brand {
                &brand.token
            } else {
                &creator.token
            };
            self.expect_action(token, id, action, body.as_ref()).await;
        }
        id
    }

    /// Posts `{rating, comment}` to `/deals/{id}/review`.
    pub async fn review(&self, token: &str, id: Uuid, body: &Value) -> TestResponse {
        self.call(
            ApiRequest::post(&format!("/api/v1/deals/{id}/review"))
                .cookie(token)
                .json(body),
        )
        .await
    }
}

// ---------------------------------------------------------------- campaign helpers

/// A valid paid campaign for Lahore fashion creators (deadline in 14 days).
pub fn campaign_body() -> Value {
    let today = domain::calendar::karachi_date(time::OffsetDateTime::now_utc());
    json!({
        "title": "Winter shawl styling",
        "description": "Three looks with our shawls.\nTag us in every post.",
        "niche": "fashion",
        "city": "lahore",
        "compensation": "paid",
        "budget_per_creator_paisa": 2_000_000,
        "deliverables": [{"kind": "reel", "count": 1, "notes": "30 seconds"}],
        "deadline": (today + time::Duration::days(14)).to_string(),
    })
}

impl TestApp {
    /// Gives the user an active pass (`brand_pass` or `creator_pass`).
    pub async fn grant_pass(&self, user_id: Uuid, kind: &str) {
        sqlx::query(
            "INSERT INTO passes (id, user_id, kind, starts_at, ends_at) VALUES ($1, $2, $3, now() - interval '1 day', now() + interval '29 days')",
        )
        .bind(Uuid::now_v7())
        .bind(user_id)
        .bind(kind)
        .execute(&self.db)
        .await
        .expect("insert pass");
    }

    /// A verified brand with an active Brand Pass and `sparks` Sparks.
    pub async fn campaign_brand(&self, tag: &str, sparks: i32) -> SignedIn {
        let brand = self.brand_with_sparks(tag, sparks).await;
        self.grant_pass(brand.user_id, "brand_pass").await;
        brand
    }

    /// `POST /campaigns`.
    pub async fn post_campaign(&self, token: &str, body: &Value) -> TestResponse {
        self.call(
            ApiRequest::post("/api/v1/campaigns")
                .cookie(token)
                .json(body),
        )
        .await
    }

    /// Posts [`campaign_body`]; asserts 201 and returns the campaign id.
    pub async fn campaign(&self, token: &str) -> Uuid {
        let res = self.post_campaign(token, &campaign_body()).await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        res.json()["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("campaign id")
    }

    /// `POST /campaigns/{id}/applications {pitch}`.
    pub async fn apply(&self, token: &str, campaign_id: Uuid, pitch: &str) -> TestResponse {
        self.call(
            ApiRequest::post(&format!("/api/v1/campaigns/{campaign_id}/applications"))
                .cookie(token)
                .json(&json!({"pitch": pitch})),
        )
        .await
    }

    /// Applies with a pitch; asserts 201 and returns the application id.
    pub async fn application(&self, token: &str, campaign_id: Uuid) -> Uuid {
        let res = self
            .apply(token, campaign_id, "I make shawl reels in Lahore.")
            .await;
        assert_eq!(
            res.status,
            StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&res.body)
        );
        res.json()["id"]
            .as_str()
            .and_then(|id| id.parse().ok())
            .expect("application id")
    }
}
