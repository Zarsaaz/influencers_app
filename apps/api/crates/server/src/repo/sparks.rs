//! Sparks: the `spark_ledger` plus the cached `wallets.sparks` balance (SPEC §3).
//!
//! Invariant: `wallets.sparks = SUM(spark_ledger.delta)` per user. [`record`] writes the
//! ledger row and moves the balance in one statement, so they can never drift apart; a
//! debit that would make the balance negative fails the wallet `CHECK` and writes
//! nothing.

use serde::Serialize;
use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use utoipa::ToSchema;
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

/// Ledger reason (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "snake_case")]
pub enum LedgerReasonSchema {
    Purchase,
    PassGrant,
    OfferHold,
    OfferRefund,
    AdminAdjust,
}

/// Ledger reference type (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum LedgerRefTypeSchema {
    Order,
    Deal,
    Pass,
}

/// One Sparks ledger row as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = LedgerEntry)]
pub struct LedgerItem {
    pub id: Uuid,
    /// Sparks added (positive) or spent (negative).
    #[schema(example = 5)]
    pub delta: i32,
    #[schema(value_type = LedgerReasonSchema)]
    pub reason: String,
    #[schema(required = true)]
    pub note: Option<String>,
    /// What caused it: an order, a deal or a pass.
    #[schema(required = true, value_type = Option<LedgerRefTypeSchema>)]
    pub ref_type: Option<String>,
    #[schema(required = true)]
    pub ref_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

pub async fn count_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM spark_ledger WHERE user_id = $1"#,
        user_id
    )
    .fetch_one(db)
    .await
}

/// The user's ledger, newest first.
pub async fn list_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<LedgerItem>, sqlx::Error> {
    sqlx::query_as!(
        LedgerItem,
        r#"
        SELECT id, delta, reason, note, ref_type, ref_id, created_at
        FROM spark_ledger
        WHERE user_id = $1
        ORDER BY created_at DESC, id DESC
        LIMIT $2 OFFSET $3
        "#,
        user_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}
