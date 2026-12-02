//! Structured logging via `tracing`.
//!
//! `RUST_LOG` controls verbosity (e.g. `info,api=debug,tower_http=info,sqlx=warn`).
//! Development gets human-friendly pretty output; every other environment emits
//! one JSON object per line for log aggregation. WARN and ERROR events are also copied
//! to `app_logs` for the owner console (`logs::CaptureLayer`).

use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::config::AppEnv;

const DEFAULT_FILTER: &str = "info,api=debug,tower_http=info,sqlx=warn";

/// Installs the global subscriber. Safe to call more than once (later calls are no-ops).
pub fn init(app_env: AppEnv) {
    let (filter, filter_error) = match EnvFilter::try_from_default_env() {
        Ok(filter) => (filter, None),
        Err(e) => (
            EnvFilter::new(DEFAULT_FILTER),
            std::env::var("RUST_LOG").ok().map(|raw| (raw, e)),
        ),
    };

    let registry = tracing_subscriber::registry()
        .with(filter)
        .with(crate::logs::global_layer());
    let result = if app_env.is_development() {
        registry
            .with(
                tracing_subscriber::fmt::layer()
                    .pretty()
                    .with_file(false)
                    .with_line_number(false),
            )
            .try_init()
    } else {
        registry
            .with(
                tracing_subscriber::fmt::layer()
                    .json()
                    .flatten_event(true)
                    .with_current_span(true)
                    .with_span_list(false),
            )
            .try_init()
    };

    if result.is_ok()
        && let Some((raw, error)) = filter_error
    {
        tracing::warn!(rust_log = %raw, %error, "invalid RUST_LOG, using default filter");
    }
}
