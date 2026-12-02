//! Applying verified payment outcomes (SPEC §6, §7). Shared by every provider (the mock
//! checkout and the JazzCash return), so the rules live in one place:
//!
//! - One DB transaction per outcome, with the order row locked (`FOR UPDATE`): concurrent
//!   or replayed callbacks for an order run one after another, and the second sees the
//!   first one's result.
//! - An order that is already `paid` never changes (replays are no-ops).
//! - A `Paid` outcome credits only when its amount equals the order's (from the catalog);
//!   otherwise the order is marked `failed` and nothing is credited.
//! - Crediting happens in the same transaction that marks the order paid: Spark packs →
//!   ledger `purchase`; Brand Pass → pass (extended by 30 days if one is active) plus
//!   10 Sparks as `pass_grant`; Creator Pass → pass only. The buyer gets an
//!   `order_paid` notification.
//! - Unique `provider_txn_id` and the ledger's per-order unique index back this up in
//!   the database.

use std::fmt::Write as _;

use anyhow::Context as _;
use domain::billing::OrderStatus;
use domain::calendar::display_karachi_date;
use domain::catalog::{self, Product, ProductKind};
use integrations::{Outcome, OutcomeStatus, ProviderName};
use sqlx::PgPool;
use uuid::Uuid;

use crate::config::Config;
use crate::error::AppError;
use crate::repo;
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::orders::OrderWithBuyer;
use crate::repo::passes::PassKind;
use crate::repo::sparks::{LedgerEntry, LedgerReason};

/// Longest stored failure reason (the column allows 500).
const MAX_FAILURE_REASON_CHARS: usize = 500;

/// What applying an outcome did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// The order is now paid and its Sparks / pass are credited.
    Paid,
    /// It was paid before; nothing changed.
    AlreadyPaid,
    /// The payment failed; the order is (or stays) `failed`.
    Failed,
    /// A paid outcome for a different amount: nothing credited, the order is `failed`.
    AmountMismatch,
    /// The outcome does not apply to this order (another provider's order, a cancelled
    /// order, or a transaction id another order already used). Nothing changed.
    Ignored,
}

/// The result of [`apply_outcome`] for an existing order.
#[derive(Debug, Clone)]
pub struct AppliedOutcome {
    pub applied: Applied,
    pub order: OrderWithBuyer,
}

/// The pass a product grants, if any.
pub fn pass_kind(product: &Product) -> Option<PassKind> {
    match product.id {
        "brand_pass" => Some(PassKind::BrandPass),
        "creator_pass" => Some(PassKind::CreatorPass),
        _ => None,
    }
}

/// Where the buyer lands after paying: `{APP_BASE_URL}/{role}/billing?order={id}`.
pub fn billing_url(config: &Config, role: &str, order_id: Uuid) -> String {
    config.app_url(&billing_path(role, order_id))
}

fn truncate_chars(raw: &str, max: usize) -> String {
    raw.chars().take(max).collect()
}

/// Applies a verified `outcome` from `provider`. `Ok(None)` when the order does not
/// exist.
pub async fn apply_outcome(
    db: &PgPool,
    provider: ProviderName,
    outcome: &Outcome,
) -> Result<Option<AppliedOutcome>, AppError> {
    let mut tx = db.begin().await?;
    let Some(order) = repo::orders::lock(&mut tx, outcome.order_id).await? else {
        tracing::warn!(order_id = %outcome.order_id, "payment outcome for an unknown order");
        return Ok(None);
    };
    let done = |applied| {
        Ok(Some(AppliedOutcome {
            applied,
            order: order.clone(),
        }))
    };

    if order.provider != provider.as_str() {
        tracing::warn!(
            order_id = %order.id,
            order_provider = %order.provider,
            provider = provider.as_str(),
            "payment outcome from another provider; ignored"
        );
        return done(Applied::Ignored);
    }
    let status = OrderStatus::parse(&order.status)
        .with_context(|| format!("order {} has unknown status {}", order.id, order.status))?;
    let applied = match (status, &outcome.status) {
        (OrderStatus::Paid, _) => Applied::AlreadyPaid,
        (OrderStatus::Cancelled, _) => Applied::Ignored,
        (OrderStatus::Failed, OutcomeStatus::Failed { .. }) => Applied::Failed,
        (OrderStatus::Pending, OutcomeStatus::Failed { reason }) => {
            let reason = truncate_chars(reason, MAX_FAILURE_REASON_CHARS);
            repo::orders::mark_failed(&mut tx, order.id, &reason).await?;
            tracing::info!(order_id = %order.id, "payment failed");
            Applied::Failed
        }
        // A verified payment wins over an earlier failure (e.g. the buyer pressed Fail,
        // went back and paid).
        (OrderStatus::Pending | OrderStatus::Failed, OutcomeStatus::Paid) => {
            if outcome.amount.as_i64() != order.amount_paisa {
                tracing::warn!(
                    order_id = %order.id,
                    expected = order.amount_paisa,
                    received = outcome.amount.as_i64(),
                    "paid amount does not match the order; nothing credited"
                );
                repo::orders::mark_failed(
                    &mut tx,
                    order.id,
                    "The paid amount did not match the order. Contact support.",
                )
                .await?;
                Applied::AmountMismatch
            } else if repo::orders::txn_id_used_elsewhere(
                &mut tx,
                order.id,
                &outcome.provider_txn_id,
            )
            .await?
            {
                tracing::warn!(
                    order_id = %order.id,
                    "provider transaction already paid another order; ignored"
                );
                Applied::Ignored
            } else {
                credit(&mut tx, &order, &outcome.provider_txn_id).await?;
                Applied::Paid
            }
        }
    };
    tx.commit().await?;
    done(applied)
}

/// Marks `order` paid and credits what it bought (inside the caller's transaction).
async fn credit(
    conn: &mut sqlx::PgConnection,
    order: &OrderWithBuyer,
    provider_txn_id: &str,
) -> Result<(), AppError> {
    let product = catalog::product(&order.product)
        .with_context(|| format!("order {} has unknown product {}", order.id, order.product))?;
    repo::orders::mark_paid(&mut *conn, order.id, provider_txn_id).await?;
    let reference = Some(("order", order.id));

    let (title, body) = match product.kind {
        ProductKind::Sparks => {
            repo::sparks::record(
                &mut *conn,
                &LedgerEntry {
                    user_id: order.user_id,
                    delta: product.sparks,
                    reason: LedgerReason::Purchase,
                    reference,
                    note: Some(product.label_en),
                },
            )
            .await?;
            (
                "Sparks added".to_owned(),
                format!(
                    "Payment received: {} are in your wallet now.",
                    product.label_en
                ),
            )
        }
        ProductKind::Pass => {
            let kind = pass_kind(product)
                .with_context(|| format!("product {} grants no pass", product.id))?;
            let days = product
                .days
                .with_context(|| format!("pass product {} has no length", product.id))?;
            let period =
                repo::passes::extend_or_start(&mut *conn, order.user_id, kind, days, order.id)
                    .await?;
            let name = pass_name(kind);
            let mut body = format!(
                "Payment received: your {name} is active until {}.",
                display_karachi_date(period.ends_at)
            );
            if product.sparks > 0 {
                repo::sparks::record(
                    &mut *conn,
                    &LedgerEntry {
                        user_id: order.user_id,
                        delta: product.sparks,
                        reason: LedgerReason::PassGrant,
                        reference,
                        note: Some(product.label_en),
                    },
                )
                .await?;
                let _ = write!(
                    body,
                    " {} Sparks were added to your wallet.",
                    product.sparks
                );
            }
            (format!("{name} active"), body)
        }
    };
    let link = billing_path(&order.role, order.id);
    let params = NotificationParams {
        amount_paisa: Some(order.amount_paisa),
        product: Some(order.product.clone()),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *conn,
        &NewNotification {
            user_id: order.user_id,
            kind: "order_paid",
            title: &title,
            body: &body,
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    tracing::info!(order_id = %order.id, product = product.id, "order paid and credited");
    Ok(())
}

/// `/brand/billing?order=…` or `/creator/billing?order=…`.
fn billing_path(role: &str, order_id: Uuid) -> String {
    let area = if role == "creator" {
        "creator"
    } else {
        "brand"
    };
    format!("/{area}/billing?order={order_id}")
}

/// Display name of a pass kind.
pub const fn pass_name(kind: PassKind) -> &'static str {
    match kind {
        PassKind::BrandPass => "Brand Pass",
        PassKind::CreatorPass => "Creator Pass",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passes_by_product() {
        assert_eq!(
            pass_kind(catalog::product("brand_pass").unwrap()),
            Some(PassKind::BrandPass)
        );
        assert_eq!(
            pass_kind(catalog::product("creator_pass").unwrap()),
            Some(PassKind::CreatorPass)
        );
        assert_eq!(pass_kind(catalog::product("spark_5").unwrap()), None);
        // Every pass product maps to a pass kind.
        for product in catalog::PRODUCTS {
            assert_eq!(
                pass_kind(&product).is_some(),
                product.kind == ProductKind::Pass
            );
        }
    }

    #[test]
    fn billing_paths_follow_the_role() {
        let id = Uuid::nil();
        assert_eq!(
            billing_path("creator", id),
            format!("/creator/billing?order={id}")
        );
        assert_eq!(
            billing_path("brand", id),
            format!("/brand/billing?order={id}")
        );
        assert_eq!(truncate_chars("abcdef", 3), "abc");
    }
}
