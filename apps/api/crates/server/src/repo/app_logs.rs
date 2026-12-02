//! `app_logs`: WARN/ERROR events captured for the owner console (`crate::logs`).

use serde_json::Value;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::logs::LogEntry;

/// Inserts a batch of captured events in one statement.
pub async fn insert_batch<'e>(
    db: impl PgExecutor<'e>,
    entries: &[LogEntry],
) -> Result<(), sqlx::Error> {
    let ids: Vec<Uuid> = entries.iter().map(|e| e.id).collect();
    let ats: Vec<OffsetDateTime> = entries.iter().map(|e| e.at).collect();
    let levels: Vec<String> = entries.iter().map(|e| e.level.to_owned()).collect();
    let targets: Vec<String> = entries.iter().map(|e| e.target.clone()).collect();
    let messages: Vec<String> = entries.iter().map(|e| e.message.clone()).collect();
    let request_ids: Vec<Option<String>> = entries.iter().map(|e| e.request_id.clone()).collect();
    let fields: Vec<Value> = entries
        .iter()
        .map(|e| Value::Object(e.fields.clone()))
        .collect();
    sqlx::query!(
        r#"
        INSERT INTO app_logs (id, at, level, target, message, request_id, fields)
        SELECT * FROM UNNEST(
            $1::uuid[], $2::timestamptz[], $3::text[], $4::text[], $5::text[], $6::text[],
            $7::jsonb[]
        )
        ON CONFLICT (id) DO NOTHING
        "#,
        &ids,
        &ats,
        &levels,
        &targets,
        &messages,
        &request_ids as &[Option<String>],
        &fields,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A stored log entry.
#[derive(Debug, Clone)]
pub struct AppLogRow {
    pub id: Uuid,
    pub at: OffsetDateTime,
    pub level: String,
    pub target: String,
    pub message: String,
    pub request_id: Option<String>,
    pub fields: Value,
}

/// Newest first, before the entry `before` (exclusive). `level` filters exactly;
/// `pattern` is an escaped `ILIKE` pattern on the message.
pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    level: Option<&str>,
    pattern: Option<&str>,
    before: Option<Uuid>,
    limit: i64,
) -> Result<Vec<AppLogRow>, sqlx::Error> {
    sqlx::query_as!(
        AppLogRow,
        r#"
        SELECT id, at, level, target, message, request_id, fields
        FROM app_logs
        WHERE ($1::text IS NULL OR level = $1)
          AND ($2::text IS NULL OR message ILIKE $2 ESCAPE '\')
          AND ($3::uuid IS NULL OR id < $3)
        ORDER BY id DESC
        LIMIT $4
        "#,
        level,
        pattern,
        before,
        limit,
    )
    .fetch_all(db)
    .await
}

/// `(warn, error)` counts since `since`.
pub async fn counts_since<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<(i64, i64), sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT count(*) FILTER (WHERE level = 'warn') AS "warn!",
               count(*) FILTER (WHERE level = 'error') AS "error!"
        FROM app_logs
        WHERE at >= $1
        "#,
        since,
    )
    .fetch_one(db)
    .await?;
    Ok((row.warn, row.error))
}

/// Deletes entries older than `cutoff`; returns how many.
pub async fn delete_older_than<'e>(
    db: impl PgExecutor<'e>,
    cutoff: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    sqlx::query!("DELETE FROM app_logs WHERE at < $1", cutoff)
        .execute(db)
        .await
        .map(|done| done.rows_affected())
}
