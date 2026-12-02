//! Short-lived Redis cache for owner console responses (SPEC §17): the dashboard reads
//! cost a few aggregate queries, so each response (keyed by route + parameters) is
//! kept for [`TTL`] ([`LOGS_TTL`] for logs). A cache miss computes; a cache failure
//! (Redis down or slow) also just computes.

use std::time::Duration;

use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderName, HeaderValue};
use axum::response::{IntoResponse, Response};
use serde::Serialize;

use crate::error::AppError;
use crate::state::AppState;

pub const TTL: Duration = Duration::from_mins(1);
pub const LOGS_TTL: Duration = Duration::from_secs(10);

/// `x-cache: hit|miss` on every cached response.
pub const X_CACHE: HeaderName = HeaderName::from_static("x-cache");

const REDIS_TIMEOUT: Duration = Duration::from_millis(300);

/// A JSON body, fresh or from the cache.
#[derive(Debug, Clone)]
pub struct CachedJson {
    pub body: String,
    pub hit: bool,
}

impl IntoResponse for CachedJson {
    fn into_response(self) -> Response {
        (
            [
                (CONTENT_TYPE, HeaderValue::from_static("application/json")),
                (
                    X_CACHE,
                    HeaderValue::from_static(if self.hit { "hit" } else { "miss" }),
                ),
            ],
            self.body,
        )
            .into_response()
    }
}

/// The cached response `name`, or `compute`'s result (then cached for `ttl`).
pub async fn cached<T, F>(
    state: &AppState,
    name: &str,
    ttl: Duration,
    compute: F,
) -> Result<CachedJson, AppError>
where
    T: Serialize,
    F: Future<Output = Result<T, AppError>>,
{
    let key = state.analytics.keys().cache(name);
    let mut conn = state.redis.clone();
    let mut get = redis::cmd("GET");
    get.arg(&key);
    match tokio::time::timeout(REDIS_TIMEOUT, get.query_async::<Option<String>>(&mut conn)).await {
        Ok(Ok(Some(body))) => return Ok(CachedJson { body, hit: true }),
        Ok(Ok(None)) => {}
        Ok(Err(error)) => tracing::warn!(%error, "owner console cache unavailable; computing"),
        Err(_) => tracing::warn!("owner console cache timed out; computing"),
    }

    let body = serde_json::to_string(&compute.await?).map_err(anyhow::Error::from)?;
    let mut set = redis::cmd("SET");
    set.arg(&key).arg(&body).arg("EX").arg(ttl.as_secs().max(1));
    if let Ok(Err(error)) =
        tokio::time::timeout(REDIS_TIMEOUT, set.query_async::<()>(&mut conn)).await
    {
        tracing::debug!(%error, "could not cache an owner console response");
    }
    Ok(CachedJson { body, hit: false })
}
