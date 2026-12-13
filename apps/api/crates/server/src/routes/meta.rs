//! Build/runtime metadata.

use axum::extract::State;
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::extract::Json;
use crate::state::AppState;

pub const SERVICE_NAME: &str = "collabseal-api";

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(meta))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MetaResponse {
    #[schema(example = "collabseal-api")]
    pub name: &'static str,
    #[schema(example = "0.1.0")]
    pub version: &'static str,
    #[schema(example = "development")]
    pub env: &'static str,
}

/// Service name, version and environment.
#[utoipa::path(
    get,
    path = "/api/v1/meta",
    tag = "meta",
    responses((status = 200, description = "Service metadata", body = MetaResponse))
)]
pub async fn meta(State(state): State<AppState>) -> Json<MetaResponse> {
    Json(MetaResponse {
        name: SERVICE_NAME,
        version: env!("CARGO_PKG_VERSION"),
        env: state.config.app_env.as_str(),
    })
}
