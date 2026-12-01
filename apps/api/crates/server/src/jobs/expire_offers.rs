//! `expire_offers` (every minute): `offered` deals past `expires_at` become `expired`.
//! Each offer is handled in its own transaction (via [`deals::expire_offer`]): the
//! brand's Spark is refunded, both sides get a notification and the brand an email.
//!
//! Safe to run twice and alongside API actions: each offer is re-checked under its row
//! lock (`FOR UPDATE SKIP LOCKED`), so an offer that was accepted, declined or
//! withdrawn meanwhile, or that an action is handling right now, is skipped; the
//! ledger's per-deal unique index backs up "refund once".

use super::JobReport;
use crate::deals;
use crate::state::AppState;

/// Offers per run (the rest wait for the next minute).
pub const BATCH: i64 = 500;

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let due = crate::repo::deals::due_for_expiry(&state.db, BATCH).await?;
    for deal_id in due {
        report.processed += 1;
        match deals::expire_offer(state, deal_id).await {
            Ok(true) => report.succeeded += 1,
            // Handled elsewhere meanwhile (accepted, withdrawn…, or locked right now).
            Ok(false) => {}
            Err(error) => {
                report.failed += 1;
                tracing::warn!(deal_id = %deal_id, %error, "offer expiry failed");
            }
        }
    }
    Ok(())
}
