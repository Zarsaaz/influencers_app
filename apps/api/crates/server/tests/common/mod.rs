//! Test harness: the real router + real Postgres (per-test database from
//! `#[sqlx::test]`) + real Redis, with an in-memory mailer.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use http_body_util::BodyExt as _;
use integrations::InMemoryMailer;
use secrecy::SecretString;
use server::config::Config;
use server::state::AppState;
use sqlx::PgPool;
use tower::ServiceExt as _;

pub const APP_ORIGIN: &str = "http://localhost:3000";
/// Nothing listens here, so Redis calls fail fast (connection refused).
pub const DEAD_REDIS_URL: &str = "redis://127.0.0.1:1";

pub fn redis_url() -> String {
    std::env::var("REDIS_URL").unwrap_or_else(|_| "redis://localhost:6379".to_owned())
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
    pub fn json(&self) -> serde_json::Value {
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
    IpAddr::V6(Ipv6Addr::from(uuid::Uuid::new_v4().as_u128()))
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

    pub async fn get(&self, uri: &str) -> TestResponse {
        self.send(
            Request::get(uri)
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
    }

    pub async fn post_json(&self, uri: &str, body: impl Into<String>) -> TestResponse {
        self.send(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.into()))
                .expect("valid request"),
        )
        .await
    }

    pub async fn join_waitlist(&self, body: serde_json::Value) -> TestResponse {
        self.post_json("/api/v1/waitlist", body.to_string()).await
    }

    /// Waits for background work (confirmation emails) to finish.
    pub async fn settle(&self) {
        assert!(
            self.state
                .drain_background_tasks(Duration::from_secs(5))
                .await,
            "background tasks did not finish"
        );
    }

    pub async fn waitlist_count(&self) -> i64 {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM waitlist_entries")
            .fetch_one(&self.db)
            .await
            .expect("count waitlist entries")
    }
}
