//! OpenAPI document (generated from the handlers by `utoipa`) and docs routes.

use axum::Router;
use axum::http::{HeaderValue, header};
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::auth::SESSION_COOKIE;
use crate::error::{Problem, ProblemFieldError};
use crate::platform::session::OWNER_COOKIE;
use crate::state::AppState;

pub const OPENAPI_JSON_PATH: &str = "/api/docs/openapi.json";
pub const DOCS_UI_PATH: &str = "/api/docs";

#[derive(OpenApi)]
#[openapi(
    info(
        title = "CollabSeal API",
        description = "Backend for the Pakistani micro-influencer <-> brand deals platform. \
            Errors use RFC 9457 `application/problem+json`."
    ),
    tags(
        (name = "health", description = "Liveness and readiness probes"),
        (name = "meta", description = "Service metadata"),
        (name = "auth", description = "Brand signup, password sign-in, email verification and password reset"),
        (name = "me", description = "The signed-in account"),
        (name = "instagram", description = "Creator sign-in with Instagram (OAuth redirects)"),
        (name = "creators", description = "Creator discovery (brands) and public creator profiles"),
        (name = "brands", description = "Brand profiles with their track record (signed-in users)"),
        (name = "options", description = "Niches, cities, industries, products and deliverable kinds"),
        (name = "billing", description = "Sparks, passes, checkout, orders and the Sparks ledger"),
        (name = "deals", description = "Offers, the deal state machine and the deal chat"),
        (name = "campaigns", description = "Brand campaigns, creator applications and offers from applications"),
        (name = "notifications", description = "The signed-in account's in-app notifications"),
        (name = "reports", description = "Reporting another account (brands and creators)"),
        (name = "admin", description = "Moderation for admins: stats, users, brand verification, reports, orders, deals and the audit log"),
        (name = "payments", description = "Payment provider returns (posted by the buyer's browser; verified server-side)"),
        (name = "platform", description = "The platform owner console (`dp_owner` session; 404 unless enabled) and the public page-view beacon"),
        (name = "dev", description = "Development-only tools (404 in staging and production)"),
    ),
    components(schemas(Problem, ProblemFieldError)),
    modifiers(&SessionCookieAuth)
)]
pub struct ApiDoc;

/// Documents the `dp_session` cookie as the `session` security scheme.
struct SessionCookieAuth;

impl Modify for SessionCookieAuth {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                SESSION_COOKIE,
                "HttpOnly session cookie set by sign-in/signup. State-changing requests \
                 must also send `Origin` (or `Referer`) matching the website.",
            ))),
        );
        components.add_security_scheme(
            "owner",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                OWNER_COOKIE,
                "HttpOnly, SameSite=Strict owner console cookie set by \
                 `POST /api/v1/platform/signin`. Separate from `dp_session`.",
            ))),
        );
    }
}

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
  <title>CollabSeal API reference</title>
</head>
<body>
  <script id="api-reference" data-url="/api/docs/openapi.json"></script>
  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference@1.86.1"></script>
</body>
</html>
"#;
