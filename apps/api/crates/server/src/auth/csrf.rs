//! CSRF defence on top of `SameSite=Lax` (SPEC §2): every state-changing
//! `/api/v1/*` request must come from our website, proven by its `Origin` header (or,
//! when a browser omits it, the origin of `Referer`). Otherwise 403 `bad_origin`.
//!
//! Exempt: provider callbacks (`/api/v1/payments/…`, posted by the payment gateway)
//! and the mock pages (`/api/v1/dev/…`: development, or a demo deployment with
//! `ALLOW_MOCK_PROVIDERS=true`; the mock checkout form is signed, and the other dev
//! routes answer 404 outside development).

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::{ORIGIN, REFERER};
use axum::http::{HeaderMap, Method};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use url::Url;

use crate::error::{AppError, Forbidden};

const PROTECTED_PREFIX: &str = "/api/v1/";
const EXEMPT_PREFIXES: [&str; 2] = ["/api/v1/payments/", "/api/v1/dev/"];

/// Middleware state: the allowed origin (`scheme://host[:port]`).
#[derive(Debug, Clone)]
pub struct AllowedOrigin(pub Arc<str>);

/// Rejects cross-site state-changing requests. Attach with
/// `axum::middleware::from_fn_with_state(AllowedOrigin(...), csrf::guard)`.
pub async fn guard(State(origin): State<AllowedOrigin>, request: Request, next: Next) -> Response {
    if is_allowed(
        request.method(),
        request.uri().path(),
        request.headers(),
        &origin.0,
    ) {
        next.run(request).await
    } else {
        tracing::info!(method = %request.method(), "rejected request with a foreign or missing origin");
        AppError::Forbidden(Forbidden::BadOrigin).into_response()
    }
}

/// The CSRF rule itself.
pub fn is_allowed(method: &Method, path: &str, headers: &HeaderMap, allowed_origin: &str) -> bool {
    let safe = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
    if safe
        || !path.starts_with(PROTECTED_PREFIX)
        || EXEMPT_PREFIXES
            .iter()
            .any(|prefix| path.starts_with(prefix))
    {
        return true;
    }
    request_origin(headers).is_some_and(|origin| origin.eq_ignore_ascii_case(allowed_origin))
}

/// `Origin` if present (even `null`, which never matches), else the origin of `Referer`.
fn request_origin(headers: &HeaderMap) -> Option<String> {
    if let Some(origin) = headers.get(ORIGIN) {
        return origin.to_str().ok().map(|o| o.trim().to_owned());
    }
    let referer = headers.get(REFERER)?.to_str().ok()?;
    let url = Url::parse(referer).ok()?;
    let origin = url.origin();
    origin.is_tuple().then(|| origin.ascii_serialization())
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    const APP: &str = "http://localhost:3000";

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_static(value));
        }
        map
    }

    fn allowed(method: &Method, path: &str, pairs: &[(&'static str, &'static str)]) -> bool {
        is_allowed(method, path, &headers(pairs), APP)
    }

    #[test]
    fn safe_methods_and_other_paths_pass() {
        assert!(allowed(&Method::GET, "/api/v1/me", &[]));
        assert!(allowed(&Method::HEAD, "/api/v1/me", &[]));
        assert!(allowed(&Method::OPTIONS, "/api/v1/auth/signin", &[]));
        assert!(allowed(&Method::POST, "/health/live", &[]));
    }

    #[test]
    fn state_changing_requests_need_our_origin() {
        assert!(allowed(
            &Method::POST,
            "/api/v1/auth/signin",
            &[("origin", APP)]
        ));
        assert!(allowed(
            &Method::DELETE,
            "/api/v1/me",
            &[("origin", "HTTP://LOCALHOST:3000")]
        ));
        assert!(!allowed(&Method::POST, "/api/v1/auth/signin", &[]));
        assert!(!allowed(
            &Method::POST,
            "/api/v1/auth/signin",
            &[("origin", "https://evil.example")]
        ));
        assert!(!allowed(
            &Method::PATCH,
            "/api/v1/me",
            &[("origin", "null")]
        ));
        assert!(!allowed(
            &Method::POST,
            "/api/v1/auth/signin",
            &[("origin", "http://localhost:3000.evil.example")]
        ));
        // An explicit foreign Origin wins over a matching Referer.
        assert!(!allowed(
            &Method::POST,
            "/api/v1/auth/signin",
            &[
                ("origin", "https://evil.example"),
                ("referer", "http://localhost:3000/signin")
            ]
        ));
    }

    #[test]
    fn referer_is_the_fallback() {
        assert!(allowed(
            &Method::POST,
            "/api/v1/auth/signout",
            &[("referer", "http://localhost:3000/brand?x=1")]
        ));
        assert!(!allowed(
            &Method::POST,
            "/api/v1/auth/signout",
            &[("referer", "https://evil.example/")]
        ));
        assert!(!allowed(
            &Method::POST,
            "/api/v1/auth/signout",
            &[("referer", "garbage")]
        ));
    }

    #[test]
    fn provider_callbacks_and_dev_pages_are_exempt() {
        assert!(allowed(
            &Method::POST,
            "/api/v1/payments/jazzcash/return",
            &[]
        ));
        assert!(allowed(
            &Method::POST,
            "/api/v1/dev/payments/123/complete",
            &[]
        ));
        assert!(!allowed(&Method::POST, "/api/v1/paymentsx", &[]));
    }
}
