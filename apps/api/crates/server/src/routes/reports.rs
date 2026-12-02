//! `POST /api/v1/reports` (SPEC §9 Reports): a brand or creator reports another account,
//! optionally about a deal they share. Admins read and close reports through
//! `/admin/reports`.

use axum::extract::State;
use axum::http::StatusCode;
use domain::ValidationErrors;
use domain::moderation::{ReportInput, ReportReason};
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

use crate::auth::DealParty;
use crate::error::{AppError, Problem};
use crate::extract::Json;
use crate::moderation;
use crate::moderation::view::Report;
use crate::rate_limit;
use crate::state::AppState;

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(create_report))
}

/// A report about another account.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[schema(as = ReportInput)]
pub struct ReportRequest {
    /// The account being reported (a brand or creator; `Deal.brand.id` /
    /// `Deal.creator.id`).
    #[serde(default)]
    #[schema(required = true, value_type = Uuid)]
    pub target_user_id: Option<String>,
    /// A deal between the caller and the target that the report is about.
    #[serde(default)]
    #[schema(value_type = Option<Uuid>)]
    pub deal_id: Option<String>,
    #[serde(default)]
    #[schema(required = true, value_type = ReportReason)]
    pub reason: Option<String>,
    /// What happened, 10-2000 characters; line breaks are kept.
    #[serde(default)]
    #[schema(required = true, value_type = String, min_length = 10, max_length = 2000, example = "The brand approved my reel three weeks ago and has not paid.")]
    pub details: Option<String>,
}

/// An id field: blank is missing; anything else must be a UUID.
fn parse_id(
    raw: Option<&str>,
    field: &str,
    required: bool,
    errors: &mut ValidationErrors,
) -> Option<Uuid> {
    match raw.map(str::trim).filter(|raw| !raw.is_empty()) {
        None => {
            if required {
                errors.push(field, "This field is required.");
            }
            None
        }
        Some(raw) => Uuid::parse_str(raw)
            .map_err(|_| errors.push(field, "Must be a valid id."))
            .ok(),
    }
}

/// Report an account (brands and creators).
///
/// The target must be another brand or creator. With `deal_id`, the deal must be one of
/// the caller's deals with the target. One open report per target and deal; 10 reports
/// per day per user. Admins review reports at `/admin/reports`.
#[utoipa::path(
    post,
    path = "/api/v1/reports",
    tag = "reports",
    security(("session" = [])),
    request_body = ReportRequest,
    responses(
        (status = 201, description = "Report filed", body = Report),
        (status = 400, description = "Malformed JSON", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "`unauthenticated`", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "`forbidden` (admins), `account_suspended` or `bad_origin`", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "`deal_id` is not one of the caller's deals", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "`duplicate_report`: the same report is still open", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Body is not `application/json`", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "`validation_failed`: bad fields, the caller themselves, an unknown account, or a deal the target is not part of", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many reports (10/day per user)", body = Problem, content_type = "application/problem+json",
            headers(("Retry-After" = u64, description = "Seconds until the client may retry"))),
        (status = 503, description = "Session store or rate limiter unavailable", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_report(
    State(state): State<AppState>,
    DealParty(user): DealParty,
    Json(body): Json<ReportRequest>,
) -> Result<(StatusCode, Json<Report>), AppError> {
    let mut errors = ValidationErrors::new();
    let target_user_id = parse_id(
        body.target_user_id.as_deref(),
        "target_user_id",
        true,
        &mut errors,
    );
    let deal_id = parse_id(body.deal_id.as_deref(), "deal_id", false, &mut errors);
    let fields = ReportInput {
        reason: body.reason,
        details: body.details,
    }
    .validate(errors)?;
    let target_user_id =
        target_user_id.ok_or_else(|| AppError::Internal(anyhow::anyhow!("validated id")))?;
    state
        .rate_limiter
        .enforce(&rate_limit::REPORT_USER, &user.id.to_string())
        .await?;
    let row = moderation::create_report(&state, &user, target_user_id, deal_id, &fields).await?;
    Ok((StatusCode::CREATED, Json(Report::build(row)?)))
}
