//! Sparks: the `spark_ledger` plus the cached `wallets.sparks` balance (SPEC §3).
//!
//! Invariant: `wallets.sparks = SUM(spark_ledger.delta)` per user. [`record`] writes the
//! ledger row and moves the balance in one statement, so they can never drift apart; a
//! debit that would make the balance negative fails the wallet `CHECK` and writes
//! nothing.

use sqlx::PgConnection;
use uuid::Uuid;

/// `spark_ledger.reason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LedgerReason {
    Purchase,
    PassGrant,
    OfferHold,
    OfferRefund,
    AdminAdjust,
}

impl LedgerReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Purchase => "purchase",
            Self::PassGrant => "pass_grant",
            Self::OfferHold => "offer_hold",
            Self::OfferRefund => "offer_refund",
            Self::AdminAdjust => "admin_adjust",
        }
    }
}

/// One ledger entry. `reference` is `(ref_type, ref_id)` with `ref_type` one of
/// `order`, `deal`, `pass`.
#[derive(Debug, Clone, Copy)]
pub struct LedgerEntry<'a> {
    pub user_id: Uuid,
    pub delta: i32,
    pub reason: LedgerReason,
    pub reference: Option<(&'a str, Uuid)>,
    pub note: Option<&'a str>,
}

/// Appends `entry` and applies it to the wallet (created empty if missing). Returns
/// the new balance. Call it inside the transaction that caused the change.
pub async fn record(conn: &mut PgConnection, entry: &LedgerEntry<'_>) -> Result<i32, sqlx::Error> {
    // A zero-balance row always passes the CHECK (an upsert would check the proposed
    // row, so a debit could never use ON CONFLICT DO UPDATE).
    sqlx::query!(
        "INSERT INTO wallets (user_id, sparks) VALUES ($1, 0) ON CONFLICT (user_id) DO NOTHING",
        entry.user_id,
    )
    .execute(&mut *conn)
    .await?;
    // One statement: the ledger row and the balance change succeed or fail together.
    sqlx::query_scalar!(
        r#"
        WITH entry AS (
            INSERT INTO spark_ledger (id, user_id, delta, reason, ref_type, ref_id, note)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING user_id, delta
        )
        UPDATE wallets SET sparks = wallets.sparks + entry.delta
        FROM entry
        WHERE wallets.user_id = entry.user_id
        RETURNING wallets.sparks
        "#,
        Uuid::now_v7(),
        entry.user_id,
        entry.delta,
        entry.reason.as_str(),
        entry.reference.map(|(kind, _)| kind),
        entry.reference.map(|(_, id)| id),
        entry.note,
    )
    .fetch_one(&mut *conn)
    .await
}
