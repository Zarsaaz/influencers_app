//! `payment_reminders` (hourly): `approved` deals whose `payment_due` (an Asia/Karachi
//! date) has passed get a late-payment reminder: a notification and an email to the
//! brand, and a notification to the creator that the brand was reminded.
//!
//! At most one reminder per deal per day: each deal is claimed by setting
//! `deals.last_late_reminder_on` to today in its own transaction (via
//! [`deals::send_payment_reminder`]), so running the job again the same day, or on two
//! instances, sends nothing new. Paid, disputed and cancelled deals are skipped.

use super::JobReport;
use crate::deals;
use crate::state::AppState;

/// Deals per run (the rest wait for the next hour).
pub const BATCH: i64 = 500;

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let today = deals::karachi_today();
    let due = crate::repo::deals::due_for_payment_reminder(&state.db, today, BATCH).await?;
    for deal_id in due {
        report.processed += 1;
        match deals::send_payment_reminder(state, deal_id, today).await {
            Ok(true) => report.succeeded += 1,
            // Paid or reminded meanwhile.
            Ok(false) => {}
            Err(error) => {
                report.failed += 1;
                tracing::warn!(deal_id = %deal_id, %error, "payment reminder failed");
            }
        }
    }
    Ok(())
}
