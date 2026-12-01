//! `instagram_sync` (every 6h): re-syncs accounts last synced more than 24h ago:
//! refreshes tokens that expire within 7 days, updates profile + media, takes today's
//! snapshot and recomputes Real-ness. Failures are recorded as `sync_error`.

use std::time::Duration;

use time::OffsetDateTime;

use super::JobReport;
use crate::instagram::{self, SyncError};
use crate::repo;
use crate::state::AppState;

/// Accounts synced more recently than this are skipped.
pub const STALE_AFTER: time::Duration = time::Duration::hours(24);
/// Accounts per run (the rest wait for the next run).
pub const BATCH: i64 = 500;
/// One account never takes longer than this.
const PER_ACCOUNT_TIMEOUT: Duration = Duration::from_secs(45);

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let due =
        repo::instagram::due_for_sync(&state.db, OffsetDateTime::now_utc() - STALE_AFTER, BATCH)
            .await?;
    for user_id in due {
        report.processed += 1;
        match tokio::time::timeout(PER_ACCOUNT_TIMEOUT, instagram::sync_user(state, user_id)).await
        {
            Ok(Ok(_)) => report.succeeded += 1,
            Ok(Err(_)) => report.failed += 1,
            Err(_) => {
                report.failed += 1;
                let error = SyncError::Timeout("sync");
                tracing::warn!(user_id = %user_id, "instagram sync timed out");
                repo::instagram::record_sync_error(&state.db, user_id, error.user_message())
                    .await?;
            }
        }
    }
    Ok(())
}
