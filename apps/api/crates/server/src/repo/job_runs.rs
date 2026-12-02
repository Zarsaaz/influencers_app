//! `job_runs`: one row per background job run (owner console, SPEC §17).

use serde_json::Value;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// Records that `job` started; returns the run id.
pub async fn start<'e>(
    db: impl PgExecutor<'e>,
    job: &str,
    started_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO job_runs (id, job, started_at) VALUES ($1, $2, $3)",
        id,
        job,
        started_at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Records how run `id` ended.
pub async fn finish<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    ok: bool,
    report: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE job_runs
        SET finished_at = GREATEST(now(), started_at), ok = $2, report = $3
        WHERE id = $1
        "#,
        id,
        ok,
        report,
    )
    .execute(db)
    .await
    .map(drop)
}

/// The latest run of each job.
#[derive(Debug, Clone)]
pub struct JobRunRow {
    pub job: String,
    pub started_at: OffsetDateTime,
    pub finished_at: Option<OffsetDateTime>,
    pub ok: Option<bool>,
    pub report: Option<Value>,
}

pub async fn latest_per_job<'e>(db: impl PgExecutor<'e>) -> Result<Vec<JobRunRow>, sqlx::Error> {
    sqlx::query_as!(
        JobRunRow,
        r#"
        SELECT DISTINCT ON (job) job, started_at, finished_at, ok, report
        FROM job_runs
        ORDER BY job, started_at DESC
        "#,
    )
    .fetch_all(db)
    .await
}

/// `(runs, failed runs)` per job since `since`.
pub async fn failures_since<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<Vec<(String, i64, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT job, count(*) AS "runs!", count(*) FILTER (WHERE ok = false) AS "failed!"
        FROM job_runs
        WHERE started_at >= $1
        GROUP BY job
        "#,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.job, row.runs, row.failed))
        .collect())
}

/// Deletes runs that started before `cutoff`; returns how many.
pub async fn delete_older_than<'e>(
    db: impl PgExecutor<'e>,
    cutoff: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    sqlx::query!("DELETE FROM job_runs WHERE started_at < $1", cutoff)
        .execute(db)
        .await
        .map(|done| done.rows_affected())
}
