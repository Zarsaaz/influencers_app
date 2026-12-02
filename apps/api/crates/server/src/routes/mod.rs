pub mod admin;
pub mod analytics;
pub mod auth;
pub mod billing;
pub mod brands;
pub mod campaigns;
pub mod creators;
pub mod deals;
pub mod dev;
pub mod health;
pub mod instagram;
pub mod me;
pub mod meta;
pub mod notifications;
pub mod options;
pub mod payments;
pub mod platform;
pub mod platform_admins;
pub mod platform_people;
pub mod reports;

use utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

/// Every documented route, ready to be split into an axum router + OpenAPI spec.
pub fn api(state: &AppState) -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .merge(health::router())
        .merge(meta::router())
        .merge(auth::router(state))
        .merge(instagram::router(state))
        .merge(me::router())
        .merge(options::router())
        .merge(creators::router())
        .merge(brands::router())
        .merge(billing::router())
        .merge(deals::router())
        .merge(campaigns::router())
        .merge(notifications::router())
        .merge(reports::router())
        .merge(admin::router())
        .merge(payments::router(state))
        .merge(platform::router(state))
        .merge(analytics::router())
        .merge(dev::router())
}
