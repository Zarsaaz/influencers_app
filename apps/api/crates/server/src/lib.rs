//! HTTP API for the CollabSeal platform.

pub mod accounts;
pub mod admin;
pub mod analytics;
pub mod auth;
pub mod billing;
pub mod campaigns;
pub mod client_ip;
pub mod config;
pub mod crypto;
pub mod deals;
pub mod emails;
pub mod error;
pub mod extract;
pub mod instagram;
pub mod jobs;
pub mod logs;
pub mod middleware;
pub mod moderation;
pub mod openapi;
pub mod pagination;
pub mod platform;
pub mod rate_limit;
pub mod repo;
pub mod routes;
pub mod seed;
pub mod state;
pub mod telemetry;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use axum::Router;
use tokio::net::TcpListener;
use utoipa::OpenApi as _;
use utoipa_axum::router::OpenApiRouter;

use crate::auth::csrf::AllowedOrigin;
use crate::config::Config;
use crate::error::AppError;
use crate::state::AppState;

/// SQL migrations embedded into the binary at compile time.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

/// Builds the complete application: routes, docs, fallback and middleware.
pub fn router(state: &AppState) -> anyhow::Result<Router> {
    let (api, spec) = OpenApiRouter::with_openapi(openapi::ApiDoc::openapi())
        .merge(routes::api(state))
        .split_for_parts();
    let docs = openapi::docs_router(&spec, state.config.app_env.is_development())?;
    let csrf = AllowedOrigin(state.config.app_origin().into());
    let router = api
        .merge(docs)
        .fallback(|| async { AppError::NotFound })
        .layer(axum::middleware::from_fn_with_state(
            csrf,
            auth::csrf::guard,
        ))
        .with_state(state.clone());
    middleware::apply(router, &state.config, state.analytics.clone())
}

/// Loads `.env` (then `../.env`) for local development only. Real environments set
/// `APP_ENV` to something other than `development` and are never affected.
/// Existing environment variables always win over the file.
pub fn load_dotenv() -> Result<Option<PathBuf>, String> {
    let is_development = std::env::var("APP_ENV")
        .ok()
        .is_none_or(|env| env.trim().eq_ignore_ascii_case("development"));
    if !is_development {
        return Ok(None);
    }
    for candidate in [Path::new(".env"), Path::new("../.env")] {
        if candidate.is_file() {
            return dotenvy::from_path(candidate)
                .map(|()| Some(candidate.to_path_buf()))
                .map_err(|e| format!("failed to parse {}: {e}", candidate.display()));
        }
    }
    Ok(None)
}

/// Connects to Postgres and applies migrations (unless `RUN_MIGRATIONS=false`).
pub async fn connect_and_migrate(config: &Config) -> anyhow::Result<sqlx::PgPool> {
    let db = state::connect_postgres(&config.database).await?;
    if config.database.run_migrations {
        MIGRATOR
            .run(&db)
            .await
            .context("failed to apply database migrations")?;
        tracing::info!("database migrations applied");
    }
    Ok(db)
}

/// Connects to dependencies, runs migrations and serves until SIGINT/SIGTERM.
pub async fn run(config: Config) -> anyhow::Result<()> {
    let config = Arc::new(config);

    let db = connect_and_migrate(&config).await?;

    let redis = state::connect_redis(&config.redis_url)?;
    warn_if_redis_unreachable(&redis).await;

    let mailer = state::smtp_mailer(&config)?;
    let state = AppState::new(Arc::clone(&config), db.clone(), redis, mailer)?;
    let app = router(&state)?;
    let jobs = jobs::spawn(&state);
    analytics::spawn_flusher(&state, jobs.clone());
    logs::spawn_writer(&state, jobs.clone());

    let listener = TcpListener::bind(config.bind_addr)
        .await
        .with_context(|| format!("could not bind {}", config.bind_addr))?;
    tracing::info!(
        addr = %listener.local_addr()?,
        env = %config.app_env,
        version = env!("CARGO_PKG_VERSION"),
        "collabseal-api listening"
    );

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await
    .context("server error")?;

    jobs.cancel();
    tracing::info!("waiting for background tasks");
    if !state.drain_background_tasks(Duration::from_secs(10)).await {
        tracing::warn!("background tasks still running at shutdown; abandoning them");
    }
    db.close().await;
    tracing::info!("shutdown complete");
    Ok(())
}

async fn warn_if_redis_unreachable(redis: &redis::aio::ConnectionManager) {
    let mut conn = redis.clone();
    let cmd = redis::cmd("PING");
    let ping = cmd.query_async::<String>(&mut conn);
    match tokio::time::timeout(Duration::from_secs(3), ping).await {
        Ok(Ok(_)) => tracing::info!("redis reachable"),
        Ok(Err(error)) => {
            tracing::warn!(%error, "redis unreachable at startup; sign-in and sessions answer 503 until it is back");
        }
        Err(_) => tracing::warn!(
            "redis did not answer at startup; sign-in and sessions answer 503 until it is back"
        ),
    }
}

/// Resolves on Ctrl+C or SIGTERM (what container orchestrators send).
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl+C");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("received Ctrl+C, shutting down"),
        () = terminate => tracing::info!("received SIGTERM, shutting down"),
    }
}
