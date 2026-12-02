//! `POST /api/v1/t`: the page-view beacon (SPEC §17). Public, always 204.
//!
//! The web app sends one `navigator.sendBeacon` per page navigation with the route
//! pattern (`{"path": "/c/[username]"}`). sendBeacon posts `text/plain` (no CORS
//! preflight), so the body is read as JSON whatever the content type says. Like every
//! state-changing `/api/v1/*` request it must carry our `Origin` (same-origin beacons
//! do), otherwise 403 `bad_origin`.
//!
//! Invalid paths, bots, prefetches and clients over 60 views/min are dropped silently
//! (still 204, counted in memory); nothing is written to Postgres. See
//! `analytics::beacon`.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::analytics::beacon::{self, MAX_BODY_BYTES};
use crate::client_ip;
use crate::error::Problem;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(page_view))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PlatformPageViewRequest {
    /// The page's route pattern: starts with `/`, at most 200 characters, no query
    /// string or fragment (a trailing slash is ignored).
    #[schema(example = "/c/[username]", max_length = 200)]
    pub path: String,
}

/// Count a page view.
///
/// Always 204 (also when the view is dropped: bad path, bot, prefetch or more than 60
/// views per minute from this IP). The body may be sent as `text/plain` (sendBeacon).
#[utoipa::path(
    post,
    path = "/api/v1/t",
    operation_id = "platform_page_view",
    tag = "platform",
    request_body(
        content = PlatformPageViewRequest,
        content_type = "application/json",
        description = "Also accepted as `text/plain` with the same JSON body."
    ),
    responses(
        (status = 204, description = "Received (counted or silently dropped)"),
        (status = 403, description = "`bad_origin`", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn page_view(State(state): State<AppState>, request: Request) -> StatusCode {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, MAX_BODY_BYTES)
        .await
        .unwrap_or_default();
    let client = client_ip::resolve(&parts.headers, &parts.extensions, state.config.trust_proxy);
    beacon::count(&state, &parts.headers, client, &body).await;
    StatusCode::NO_CONTENT
}
