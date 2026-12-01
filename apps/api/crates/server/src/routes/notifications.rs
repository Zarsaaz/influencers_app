//! `/api/v1/notifications/*` (SPEC §9, §11): the caller's in-app notifications. Every
//! query is scoped to the session user; other users' ids are simply never matched.

use axum::extract::State;
use axum::http::StatusCode;
use domain::ValidationErrors;
use domain::pagination::PageRequest;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, Problem};
use crate::extract::{Json, Query};
use crate::pagination::Page;
use crate::repo;
use crate::repo::notifications::Notification;
use crate::state::AppState;

/// Most ids one `POST /notifications/read` may name.
pub const MAX_READ_IDS: usize = 200;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_notifications))
        .routes(routes!(unread_count))
        .routes(routes!(mark_read))
}

#[derive(Debug, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NotificationsQuery {
    /// `true`: unread only.
    #[param(value_type = Option<bool>)]
    pub unread_only: Option<String>,
    /// 1-based page (default 1).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 10000)]
    pub page: Option<String>,
    /// Results per page (default 20, at most 50).
    #[param(value_type = Option<u32>, minimum = 1, maximum = 50)]
    pub per_page: Option<String>,
}

fn parse_bool(raw: Option<&str>) -> Result<bool, String> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        None | Some("" | "false" | "0") => Ok(false),
        Some("true" | "1") => Ok(true),
        Some(_) => Err("Use true or false.".to_owned()),
    }
}

/// The caller's notifications, newest first.
#[utoipa::path(
    get,
    path = "/api/v1/notifications",
    tag = "notifications",
    security(("session" = [])),
    params(NotificationsQuery),
    responses(
        (status = 200, description = "One page of notifications", body = Page<Notification>),
        (status = 400, description = "`bad_request`: a repeated query parameter", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid `unread_only`, `page` or `per_page`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_notifications(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<NotificationsQuery>,
) -> Result<Json<Page<Notification>>, AppError> {
    let mut errors = ValidationErrors::new();
    let unread_only = parse_bool(query.unread_only.as_deref())
        .map_err(|message| errors.push("unread_only", message))
        .unwrap_or(false);
    let page = PageRequest::parse(query.page.as_deref(), query.per_page.as_deref())
        .map_err(|e| errors.merge(e))
        .unwrap_or_default();
    if !errors.is_empty() {
        return Err(errors.into());
    }
    let total = repo::notifications::count_for_user(&state.db, user.id, unread_only).await?;
    let items = if total > page.offset() {
        repo::notifications::list_for_user(
            &state.db,
            user.id,
            unread_only,
            page.limit(),
            page.offset(),
        )
        .await?
    } else {
        Vec::new()
    };
    Ok(Json(Page::new(items, page, total)))
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UnreadCount {
    #[schema(minimum = 0, example = 3)]
    pub count: i64,
}

/// How many of the caller's notifications are unread (for the bell badge).
#[utoipa::path(
    get,
    path = "/api/v1/notifications/unread-count",
    tag = "notifications",
    security(("session" = [])),
    responses(
        (status = 200, description = "Unread count", body = UnreadCount),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended`", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unread_count(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<UnreadCount>, AppError> {
    let count = repo::notifications::count_for_user(&state.db, user.id, true).await?;
    Ok(Json(UnreadCount { count }))
}

/// Which notifications to mark read: `ids`, or `all: true`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct MarkReadRequest {
    /// The caller's notification ids (others' ids are ignored), at most 200.
    #[serde(default)]
    pub ids: Option<Vec<Uuid>>,
    /// Mark every notification read.
    #[serde(default)]
    pub all: Option<bool>,
}

/// Mark notifications read.
///
/// Send `{"ids": [...]}` or `{"all": true}`. Ids that are not the caller's, or already
/// read, are ignored.
#[utoipa::path(
    post,
    path = "/api/v1/notifications/read",
    tag = "notifications",
    security(("session" = [])),
    request_body = MarkReadRequest,
    responses(
        (status = 204, description = "Marked read"),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Neither `ids` nor `all`, too many ids, or ids that are not UUIDs", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Session store unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn mark_read(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<MarkReadRequest>,
) -> Result<StatusCode, AppError> {
    let mut errors = ValidationErrors::new();
    match (body.all, body.ids) {
        (Some(true), _) => {
            repo::notifications::mark_all_read(&state.db, user.id).await?;
        }
        (_, Some(ids)) if ids.len() > MAX_READ_IDS => {
            errors.push("ids", format!("Send at most {MAX_READ_IDS} ids at a time."));
        }
        (_, Some(ids)) if !ids.is_empty() => {
            repo::notifications::mark_read(&state.db, user.id, &ids).await?;
        }
        _ => errors.push("ids", "Send the ids to mark read, or \"all\": true."),
    }
    if errors.is_empty() {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(errors.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn booleans() {
        assert_eq!(parse_bool(None), Ok(false));
        assert_eq!(parse_bool(Some("")), Ok(false));
        assert_eq!(parse_bool(Some("TRUE")), Ok(true));
        assert_eq!(parse_bool(Some("1")), Ok(true));
        assert_eq!(parse_bool(Some("false")), Ok(false));
        assert!(parse_bool(Some("yes")).is_err());
    }
}
