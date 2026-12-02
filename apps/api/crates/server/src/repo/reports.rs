//! `reports` (SPEC §3, §9): what users report, and how admins close the reports. A user
//! only ever writes their own reports; the admin reads go through [`list`].

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

/// A new report.
#[derive(Debug, Clone, Copy)]
pub struct NewReport<'a> {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_user_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub reason: &'a str,
    pub details: &'a str,
}

/// A stored report as its author sees it.
#[derive(Debug, Clone)]
pub struct ReportRow {
    pub id: Uuid,
    pub target_user_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub reason: String,
    pub details: String,
    pub status: String,
    pub created_at: OffsetDateTime,
}

/// Inserts an `open` report. `None` (nothing inserted) when the reporter already has an
/// open report about this account and deal (`reports_one_open_key`).
pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    report: &NewReport<'_>,
) -> Result<Option<ReportRow>, sqlx::Error> {
    sqlx::query_as!(
        ReportRow,
        r#"
        INSERT INTO reports (id, reporter_id, target_user_id, deal_id, reason, details)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (reporter_id, target_user_id, deal_id) WHERE status = 'open' DO NOTHING
        RETURNING id, target_user_id, deal_id, reason, details, status, created_at
        "#,
        report.id,
        report.reporter_id,
        report.target_user_id,
        report.deal_id,
        report.reason,
        report.details,
    )
    .fetch_optional(db)
    .await
}

/// Which reports an admin list shows. `None` fields don't filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReportFilter<'a> {
    pub status: Option<&'a str>,
    pub reporter_id: Option<Uuid>,
    pub target_user_id: Option<Uuid>,
    pub deal_id: Option<Uuid>,
    pub id: Option<Uuid>,
}

/// A report with its deal's title and status (admin lists).
#[derive(Debug, Clone)]
pub struct AdminReportRow {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_user_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub reason: String,
    pub details: String,
    pub status: String,
    pub resolution_note: Option<String>,
    pub resolved_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub deal_title: Option<String>,
    pub deal_status: Option<String>,
}

/// Reports matching `filter`, newest first.
pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    filter: &ReportFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminReportRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminReportRow,
        r#"
        SELECT r.id, r.reporter_id, r.target_user_id, r.deal_id, r.reason, r.details, r.status,
               r.resolution_note, r.resolved_by, r.created_at, r.updated_at,
               d.title AS "deal_title?", d.status AS "deal_status?"
        FROM reports r
        LEFT JOIN deals d ON d.id = r.deal_id
        WHERE ($1::text IS NULL OR r.status = $1)
          AND ($2::uuid IS NULL OR r.reporter_id = $2)
          AND ($3::uuid IS NULL OR r.target_user_id = $3)
          AND ($4::uuid IS NULL OR r.deal_id = $4)
          AND ($5::uuid IS NULL OR r.id = $5)
        ORDER BY r.created_at DESC, r.id DESC
        LIMIT $6 OFFSET $7
        "#,
        filter.status,
        filter.reporter_id,
        filter.target_user_id,
        filter.deal_id,
        filter.id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count<'e>(
    db: impl PgExecutor<'e>,
    filter: &ReportFilter<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM reports r
        WHERE ($1::text IS NULL OR r.status = $1)
          AND ($2::uuid IS NULL OR r.reporter_id = $2)
          AND ($3::uuid IS NULL OR r.target_user_id = $3)
          AND ($4::uuid IS NULL OR r.deal_id = $4)
          AND ($5::uuid IS NULL OR r.id = $5)
        "#,
        filter.status,
        filter.reporter_id,
        filter.target_user_id,
        filter.deal_id,
        filter.id,
    )
    .fetch_one(db)
    .await
}

/// A report locked for an admin decision.
#[derive(Debug, Clone)]
pub struct LockedReport {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_user_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub status: String,
}

pub async fn lock(conn: &mut PgConnection, id: Uuid) -> Result<Option<LockedReport>, sqlx::Error> {
    sqlx::query_as!(
        LockedReport,
        r#"
        SELECT id, reporter_id, target_user_id, deal_id, status
        FROM reports WHERE id = $1
        FOR UPDATE
        "#,
        id,
    )
    .fetch_optional(conn)
    .await
}

/// Closes a locked `open` report.
pub async fn close(
    conn: &mut PgConnection,
    id: Uuid,
    status: &str,
    note: &str,
    resolved_by: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE reports SET status = $2, resolution_note = $3, resolved_by = $4
        WHERE id = $1 AND status = 'open'
        "#,
        id,
        status,
        note,
        resolved_by,
    )
    .execute(conn)
    .await
    .map(drop)
}
