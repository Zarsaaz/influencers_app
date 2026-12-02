//! `payment_reconcile` (every 10 min, SPEC §7): orders still `pending` 5 minutes after
//! checkout are asked about with their provider's status API (server to server), so a
//! buyer who paid and closed the tab before JazzCash's redirect is still credited, and
//! a "paid" whose confirmation failed on the return is retried.
//!
//! - A final answer is applied like any verified outcome ([`billing::apply_outcome`]:
//!   paid credits once, failed marks the order failed).
//! - No final answer yet (or no provider configured for the order any more, e.g. mock
//!   orders after switching to live): after 24 hours the order is `cancelled` (the
//!   hosted checkout itself expires after 1 hour).
//! - The provider could not be asked (timeout, HTTP error, untrusted answer): the order
//!   stays pending and is asked about again on the next run.
//! - `PAYMENT_PROVIDER=off`: the job does nothing. Orders left pending from before stay
//!   pending (one may have been paid), and are settled once payments are back on.
//!
//! **Needs sandbox verification** together with the JazzCash Status Inquiry itself.

use time::{Duration, OffsetDateTime};

use super::JobReport;
use crate::billing;
use crate::repo;
use crate::routes::payments::{Confirmation, confirm};
use crate::state::AppState;

/// Orders younger than this are left to the buyer's own return.
pub const CONFIRM_AFTER: Duration = Duration::minutes(5);
/// Pending orders older than this without a final answer are cancelled.
pub const CANCEL_AFTER: Duration = Duration::hours(24);
/// Orders looked at per run (oldest first).
const BATCH: i64 = 100;
pub const CANCEL_REASON: &str = "The payment was not completed within 24 hours.";

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    if !state.payments.purchases_enabled() {
        report.note = Some("Payments are switched off (PAYMENT_PROVIDER=off).".to_owned());
        return Ok(());
    }
    let now = OffsetDateTime::now_utc();
    let orders = repo::orders::pending_before(&state.db, now - CONFIRM_AFTER, BATCH).await?;
    let (mut settled, mut cancelled, mut waiting, mut unknown) = (0_u32, 0_u32, 0_u32, 0_u32);
    for order in orders {
        report.processed += 1;
        let provider = state.payments.by_name(&order.provider);
        let answer = match &provider {
            Some(provider) => confirm(provider.as_ref(), &order).await,
            None => Confirmation::NotYet,
        };
        match (answer, &provider) {
            (Confirmation::Settled(outcome), Some(provider)) => {
                match billing::apply_outcome(&state.db, provider.name(), &outcome).await {
                    Ok(_) => {
                        settled += 1;
                        report.succeeded += 1;
                    }
                    Err(error) => {
                        tracing::warn!(order_id = %order.id, %error, "could not apply a confirmed payment");
                        report.failed += 1;
                    }
                }
            }
            (Confirmation::Unknown, _) => {
                unknown += 1;
                report.failed += 1;
            }
            _ if order.created_at < now - CANCEL_AFTER => {
                if repo::orders::cancel_if_pending(&state.db, order.id, CANCEL_REASON).await? {
                    tracing::info!(order_id = %order.id, "pending order cancelled after 24 hours");
                    cancelled += 1;
                }
                report.succeeded += 1;
            }
            _ => {
                waiting += 1;
                report.succeeded += 1;
            }
        }
    }
    report.note = Some(format!(
        "{settled} settled by the provider, {cancelled} cancelled after 24 h, {waiting} still \
         pending, {unknown} could not be checked"
    ));
    Ok(())
}
