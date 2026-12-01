//! Liveness and readiness probes.

use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::extract::Json;
use crate::state::AppState;

const CHECK_TIMEOUT: Duration = Duration::from_secs(2);

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(live))
        .routes(routes!(ready))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Ok,
    Error,
}

impl CheckStatus {
    fn from_ok(ok: bool) -> Self {
        if ok { Self::Ok } else { Self::Error }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LiveResponse {
    #[schema(example = "ok")]
    pub status: CheckStatus,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReadyChecks {
    pub postgres: CheckStatus,
    pub redis: CheckStatus,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ReadyResponse {
    pub status: CheckStatus,
    pub checks: ReadyChecks,
}

/// Liveness: the process is up and serving HTTP. Never touches dependencies.
#[utoipa::path(
    get,
    path = "/health/live",
    tag = "health",
    responses((status = 200, description = "The process is alive", body = LiveResponse))
)]
pub async fn live() -> Json<LiveResponse> {
    Json(LiveResponse {
        status: CheckStatus::Ok,
    })
}

/// Readiness: Postgres and Redis are reachable.
#[utoipa::path(
    get,
    path = "/health/ready",
    tag = "health",
    responses(
        (status = 200, description = "All dependencies are reachable", body = ReadyResponse),
        (status = 503, description = "At least one dependency is down", body = ReadyResponse),
    )
)]
pub async fn ready(State(state): State<AppState>) -> (StatusCode, Json<ReadyResponse>) {
    let (postgres, redis) = tokio::join!(check_postgres(&state), check_redis(&state));
    let healthy = postgres && redis;
    let body = ReadyResponse {
        status: CheckStatus::from_ok(healthy),
        checks: ReadyChecks {
            postgres: CheckStatus::from_ok(postgres),
            redis: CheckStatus::from_ok(redis),
        },
    };
    let status = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(body))
}

async fn check_postgres(state: &AppState) -> bool {
    let probe = sqlx::query_scalar!(r#"SELECT 1 AS "ok!""#).fetch_one(&state.db);
    match tokio::time::timeout(CHECK_TIMEOUT, probe).await {
        Ok(Ok(_)) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, "readiness: postgres check failed");
            false
        }
        Err(_) => {
            tracing::warn!("readiness: postgres check timed out");
            false
        }
    }
}

async fn check_redis(state: &AppState) -> bool {
    let mut conn = state.redis.clone();
    let cmd = redis::cmd("PING");
    let probe = cmd.query_async::<String>(&mut conn);
    match tokio::time::timeout(CHECK_TIMEOUT, probe).await {
        Ok(Ok(_)) => true,
        Ok(Err(error)) => {
            tracing::warn!(%error, "readiness: redis check failed");
            false
        }
        Err(_) => {
            tracing::warn!("readiness: redis check timed out");
            false
        }
    }
}
