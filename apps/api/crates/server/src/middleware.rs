//! The HTTP middleware stack shared by every route.
//!
//! Order (outermost first):
//! 0. count the response in memory for the owner console (`analytics::record_request`;
//!    no I/O)
//! 1. mark `authorization` / `cookie` / `set-cookie` as sensitive (never logged)
//! 2. drop client-supplied request ids: always in staging/production (the id must be
//!    ours, so logs can't be confused), otherwise when oversized or odd
//! 3. set `x-request-id` (UUIDv7) when absent
//! 4. tracing span per request (method, route, request id) + response/failure logs
//! 5. echo `x-request-id` on the response
//! 6. CORS (only `APP_BASE_URL`'s origin, with credentials)
//! 7. security headers + `Cache-Control: no-store`
//! 8. response compression (gzip, br)
//! 9. convert framework-generated plain-text/empty errors into problem+json
//! 10. catch panics → 500 problem+json
//! 11. overall request timeout → 503 problem+json
//! 12. request body size limit → 413 problem+json

use std::any::Any;
use std::sync::Arc;
use std::time::Duration;

use axum::BoxError;
use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{MatchedPath, Request};
use axum::http::header::{
    ACCEPT, AUTHORIZATION, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, COOKIE,
    PROXY_AUTHORIZATION, REFERRER_POLICY, RETRY_AFTER, SET_COOKIE, X_CONTENT_TYPE_OPTIONS,
    X_FRAME_OPTIONS,
};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use tower::ServiceBuilder;
use tower_http::LatencyUnit;
use tower_http::catch_panic::CatchPanicLayer;
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::request_id::{
    MakeRequestId, PropagateRequestIdLayer, RequestId, SetRequestIdLayer,
};
use tower_http::sensitive_headers::SetSensitiveHeadersLayer;
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::timeout::TimeoutLayer;
use tower_http::trace::{DefaultOnFailure, DefaultOnRequest, DefaultOnResponse, TraceLayer};
use tracing::Level;

use crate::analytics::Analytics;
use crate::config::Config;
use crate::error::Problem;

pub const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// Wraps `router` in the full middleware stack.
pub fn apply(router: Router, config: &Config, analytics: Arc<Analytics>) -> anyhow::Result<Router> {
    let stack = ServiceBuilder::new()
        .layer(axum::middleware::from_fn_with_state(
            analytics,
            crate::analytics::record_request,
        ))
        .layer(SetSensitiveHeadersLayer::new([
            AUTHORIZATION,
            PROXY_AUTHORIZATION,
            COOKIE,
            SET_COOKIE,
        ]))
        .layer(axum::middleware::map_request_with_state(
            config.app_env.is_deployed(),
            sanitize_request_id,
        ))
        .layer(SetRequestIdLayer::new(X_REQUEST_ID, MakeRequestUuidV7))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(make_span)
                .on_request(DefaultOnRequest::new().level(Level::DEBUG))
                .on_response(
                    DefaultOnResponse::new()
                        .level(Level::INFO)
                        .latency_unit(LatencyUnit::Millis),
                )
                .on_failure(
                    DefaultOnFailure::new()
                        .level(Level::ERROR)
                        .latency_unit(LatencyUnit::Millis),
                ),
        )
        .layer(PropagateRequestIdLayer::new(X_REQUEST_ID))
        .layer(cors(config)?)
        .layer(SetResponseHeaderLayer::overriding(
            X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        // API responses are per-user and must never be cached by browsers or proxies.
        .layer(SetResponseHeaderLayer::if_not_present(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(CompressionLayer::new())
        .layer(axum::middleware::map_response(problem_for_bare_errors))
        .layer(CatchPanicLayer::custom(panic_response))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::SERVICE_UNAVAILABLE,
            config.request_timeout,
        ))
        .layer(RequestBodyLimitLayer::new(config.body_limit_bytes));

    Ok(router.layer(stack))
}

fn cors(config: &Config) -> anyhow::Result<CorsLayer> {
    let origin = HeaderValue::from_str(&config.app_origin())?;
    Ok(CorsLayer::new()
        .allow_origin(AllowOrigin::list([origin]))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([ACCEPT, AUTHORIZATION, CONTENT_TYPE, X_REQUEST_ID])
        .expose_headers([X_REQUEST_ID, RETRY_AFTER])
        .max_age(Duration::from_mins(10)))
}

/// Generates time-ordered UUIDv7 request ids.
#[derive(Clone, Copy, Debug, Default)]
struct MakeRequestUuidV7;

impl MakeRequestId for MakeRequestUuidV7 {
    fn make_request_id<B>(&mut self, _request: &Request<B>) -> Option<RequestId> {
        HeaderValue::from_str(&uuid::Uuid::now_v7().to_string())
            .ok()
            .map(RequestId::new)
    }
}

/// When deployed, a client-supplied request id is always dropped (a fresh UUIDv7 is
/// generated), so nobody can reuse another request's id in our logs. Locally, an
/// upstream id is kept if it is short and made of safe characters.
async fn sanitize_request_id(
    axum::extract::State(deployed): axum::extract::State<bool>,
    mut request: Request,
) -> Request {
    let acceptable = request.headers().get(&X_REQUEST_ID).is_none_or(|value| {
        let bytes = value.as_bytes();
        !deployed
            && !bytes.is_empty()
            && bytes.len() <= 128
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    });
    if !acceptable {
        request.headers_mut().remove(&X_REQUEST_ID);
    }
    request
}

fn make_span(request: &Request<Body>) -> tracing::Span {
    let request_id = request
        .headers()
        .get(&X_REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("-");
    // Log the route template, not the raw path, to keep ids/PII out of span names.
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("<unmatched>", MatchedPath::as_str);
    tracing::info_span!(
        "http_request",
        method = %request.method(),
        route,
        request_id,
    )
}

/// Responses produced by the framework or tower layers (404/405 fallbacks, 413 from
/// the body limit, 503 timeouts…) carry an empty or plain-text body. Give every
/// error response a consistent problem+json body instead.
async fn problem_for_bare_errors<B>(response: Response<B>) -> Response
where
    B: HttpBody<Data = Bytes> + Send + 'static,
    B::Error: Into<BoxError>,
{
    let status = response.status();
    let is_error = status.is_client_error() || status.is_server_error();
    let is_bare = response
        .headers()
        .get(CONTENT_TYPE)
        .is_none_or(|ct| ct.as_bytes().starts_with(b"text/plain"));
    if !(is_error && is_bare) {
        return response.map(Body::new);
    }
    let (mut parts, _) = response.into_parts();
    parts.headers.remove(CONTENT_LENGTH);
    let (problem_parts, body) = Problem::for_status(status).into_response().into_parts();
    parts.headers.extend(problem_parts.headers);
    Response::from_parts(parts, body)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "signature required by `CatchPanicLayer`"
)]
fn panic_response(panic: Box<dyn Any + Send + 'static>) -> Response {
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("<non-string panic payload>");
    tracing::error!(panic = message, "request handler panicked");
    Problem::for_status(StatusCode::INTERNAL_SERVER_ERROR).into_response()
}
