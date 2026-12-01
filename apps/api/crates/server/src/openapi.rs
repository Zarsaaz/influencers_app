//! OpenAPI document (generated from the handlers by `utoipa`) and docs routes.

use axum::Router;
use axum::http::{HeaderValue, header};
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use utoipa::OpenApi;

use crate::error::{Problem, ProblemFieldError};
use crate::state::AppState;

pub const OPENAPI_JSON_PATH: &str = "/api/docs/openapi.json";
pub const DOCS_UI_PATH: &str = "/api/docs";

#[derive(OpenApi)]
#[openapi(
    info(
        title = "DealPakki API",
        description = "Backend for the Pakistani micro-influencer <-> brand deals platform. \
            Errors use RFC 9457 `application/problem+json`."
    ),
    tags(
        (name = "health", description = "Liveness and readiness probes"),
        (name = "meta", description = "Service metadata"),
        (name = "waitlist", description = "Pre-launch waitlist"),
    ),
    components(schemas(Problem, ProblemFieldError))
)]
pub struct ApiDoc;

/// Serves the spec as JSON, plus an interactive reference UI when `interactive`.
pub fn docs_router(
    spec: &utoipa::openapi::OpenApi,
    interactive: bool,
) -> anyhow::Result<Router<AppState>> {
    let json = spec.to_pretty_json()?;
    let mut router = Router::new().route(
        OPENAPI_JSON_PATH,
        get(move || {
            let json = json.clone();
            async move {
                (
                    [(
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json"),
                    )],
                    json,
                )
                    .into_response()
            }
        }),
    );
    if interactive {
        router = router.route(DOCS_UI_PATH, get(|| async { Html(DOCS_HTML) }));
    }
    Ok(router)
}

/// Development-only API reference (Scalar, loaded from a pinned CDN build).
const DOCS_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>DealPakki API reference</title>
</head>
<body>
  <script id="api-reference" data-url="/api/docs/openapi.json"></script>
  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.86.1"></script>
</body>
</html>
"#;
