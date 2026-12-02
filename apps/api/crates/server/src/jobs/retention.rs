//! `retention` (daily): keeps the owner console's tables small (SPEC §17): `app_logs`
//! older than 7 days, `traffic_hourly` older than 13 months and `job_runs` older than
//! 30 days are deleted. `traffic_daily` (one row per day and kind) is kept. Payment
//! posts that failed signature verification (`payment_events.signature_ok = false`,
//! metadata only) are deleted after 30 days.

use time::{Duration, OffsetDateTime};

use super::JobReport;
use crate::repo;
use crate::state::AppState;

pub const APP_LOG_DAYS: i64 = 7;
pub const TRAFFIC_HOURLY_MONTHS: i32 = 13;
pub const JOB_RUN_DAYS: i64 = 30;
pub const UNSIGNED_PAYMENT_EVENT_DAYS: i64 = 30;

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let now = OffsetDateTime::now_utc();
    let logs =
        repo::app_logs::delete_older_than(&state.db, now - Duration::days(APP_LOG_DAYS)).await?;
    let traffic =
        repo::traffic::delete_hourly_older_than_months(&state.db, TRAFFIC_HOURLY_MONTHS).await?;
    let runs =
        repo::job_runs::delete_older_than(&state.db, now - Duration::days(JOB_RUN_DAYS)).await?;
    let unsigned = repo::orders::delete_unsigned_events_before(
        &state.db,
        now - Duration::days(UNSIGNED_PAYMENT_EVENT_DAYS),
    )
    .await?;
    let total = logs + traffic + runs + unsigned;
    report.processed = u32::try_from(total).unwrap_or(u32::MAX);
    report.succeeded = report.processed;
    report.note = Some(format!(
        "deleted {logs} app_logs, {traffic} traffic_hourly, {runs} job_runs and {unsigned} \
         unsigned payment_events rows"
    ));
    Ok(())
}
