//! `audit_log`: who did what to which record.

use serde_json::Value;
use sqlx::PgExecutor;
use uuid::Uuid;

/// Appends an audit entry. `actor_id` is `None` for the CLI and background jobs.
pub async fn record<'e>(
    db: impl PgExecutor<'e>,
    actor_id: Option<Uuid>,
    action: &str,
    target: Option<(&str, Uuid)>,
    meta: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO audit_log (id, actor_id, action, target_type, target_id, meta)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
        Uuid::now_v7(),
        actor_id,
        action,
        target.map(|(kind, _)| kind),
        target.map(|(_, id)| id),
        meta,
    )
    .execute(db)
    .await
    .map(drop)
}
