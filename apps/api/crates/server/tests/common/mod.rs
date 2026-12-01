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
use integrations::{InMemoryMailer, OutgoingEmail};
use secrecy::SecretString;
use serde_json::{Value, json};
use server::config::Config;
use server::state::AppState;
use sqlx::PgPool;
use tower::ServiceExt as _;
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
    let vars: HashMap<&str, String> = HashMap::from([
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
            "DealPakki <no-reply@dealpakki.local>".to_owned(),
        ),
        (
            "TOKEN_ENCRYPTION_KEY",
            "ZGV2LW9ubHktZGV2LW9ubHktZGV2LW9ubHktMzJieXQ=".to_owned(),
        ),
    ]);
    Config::from_lookup(|key| vars.get(key).cloned()).expect("test config is valid")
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

pub async fn spawn_app_with(db: PgPool, redis_url: &str, mailer: InMemoryMailer) -> TestApp {
    let config = Arc::new(test_config(redis_url));
    let redis = server::state::connect_redis(&SecretString::from(redis_url))
        .expect("redis connection manager");
    let state =
        AppState::new(config, db.clone(), redis, Arc::new(mailer.clone())).expect("app state");
    let router = server::router(&state).expect("router");
    TestApp {
        router,
        state,
        mailer,
        db,
        client_ip: random_ip(),
    }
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
