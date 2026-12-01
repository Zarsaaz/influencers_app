//! `GET /api/v1/options`: the fixed lists the web app renders in forms and filters.

use axum::http::HeaderValue;
use axum::http::header::CACHE_CONTROL;
use domain::catalog::{self, OptionItem, Product};
use serde::Serialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::extract::Json;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_options))
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Options {
    pub niches: Vec<OptionItem>,
    pub cities: Vec<OptionItem>,
    /// What a brand sells (brand profile).
    pub industries: Vec<OptionItem>,
    /// Prices still need the owner's confirmation (SPEC §6).
    pub products: Vec<Product>,
    pub deliverable_kinds: Vec<OptionItem>,
}

/// Niches, cities, industries, products and deliverable kinds.
///
/// Public and cacheable. Keys are stable; labels are English and Roman Urdu.
#[utoipa::path(
    get,
    path = "/api/v1/options",
    tag = "options",
    responses((status = 200, description = "Option lists", body = Options))
)]
pub async fn get_options() -> ([(axum::http::HeaderName, HeaderValue); 1], Json<Options>) {
    (
        [(
            CACHE_CONTROL,
            HeaderValue::from_static("public, max-age=300"),
        )],
        Json(Options {
            niches: catalog::NICHES.to_vec(),
            cities: catalog::CITIES.to_vec(),
            industries: catalog::INDUSTRIES.to_vec(),
            products: catalog::PRODUCTS.to_vec(),
            deliverable_kinds: catalog::DELIVERABLE_KINDS.to_vec(),
        }),
    )
}
