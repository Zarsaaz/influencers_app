//! Request extractors with problem+json rejections.

use axum::extract::{FromRequest, FromRequestParts};
use axum::response::{IntoResponse, Response};

use crate::error::AppError;

/// Drop-in replacement for [`axum::Json`] whose rejections (bad syntax, wrong
/// content type, oversized body…) are rendered as problem+json via [`AppError`].
#[derive(Debug, Clone, Copy, Default, FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct Json<T>(pub T);

/// Drop-in replacement for [`axum::extract::Query`] whose rejections (e.g. a repeated
/// parameter) are 400 `bad_request` problem+json. Handlers that validate values
/// themselves deserialize every parameter as `Option<String>`, so a bad value is a 422
/// with field errors instead.
#[derive(Debug, Clone, Copy, Default, FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(AppError))]
pub struct Query<T>(pub T);

impl<T: serde::Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}
