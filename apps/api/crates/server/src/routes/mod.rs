pub mod auth;
pub mod health;
pub mod me;
pub mod meta;

use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

/// Every documented route, ready to be split into an axum router + OpenAPI spec.
pub fn api(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(health::router())
        .merge(meta::router())
        .merge(auth::router(state))
        .merge(me::router())
}
