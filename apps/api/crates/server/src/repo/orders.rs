//! `orders` and `payment_events` (SPEC §3, §7). The read type doubles as the API schema.

use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// Order status (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum OrderStatusSchema {
    Pending,
    Paid,
    Failed,
    Cancelled,
}

/// Payment method (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum PaymentMethodSchema {
    Jazzcash,
    Easypaisa,
    Card,
}

/// Payment provider (docs only).
#[derive(Debug, ToSchema)]
#[schema(rename_all = "lowercase")]
pub enum PaymentProviderSchema {
    Mock,
    Jazzcash,
    Easypaisa,
    Card,
}

/// One purchase. Amounts are integer paisa.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Order {
    pub id: Uuid,
    /// Product id from `GET /options` (`spark_5`, `spark_15`, `brand_pass`, `creator_pass`).
    #[schema(example = "spark_5")]
    pub product: String,
    #[schema(example = 49_900)]
    pub amount_paisa: i64,
    #[schema(value_type = PaymentMethodSchema)]
    pub method: String,
    /// Who processed it (`mock` in development).
    #[schema(value_type = PaymentProviderSchema)]
    pub provider: String,
    #[schema(value_type = OrderStatusSchema)]
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub paid_at: Option<OffsetDateTime>,
    /// Why the payment failed (set for `failed` orders).
    #[schema(required = true)]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct NewOrder<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub product: &'a str,
    pub amount_paisa: i64,
    pub method: &'a str,
    pub provider: &'a str,
}

/// Inserts a `pending` order.
pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    order: &NewOrder<'_>,
) -> Result<Order, sqlx::Error> {
    sqlx::query_as!(
        Order,
        r#"
        INSERT INTO orders (id, user_id, product, amount_paisa, method, provider)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, product, amount_paisa, method, provider, status, created_at, paid_at,
                  failure_reason
        "#,
        order.id,
        order.user_id,
        order.product,
        order.amount_paisa,
        order.method,
        order.provider,
    )
    .fetch_one(db)
    .await
}

/// The user's order `id` (`None` for other users' orders).
pub async fn find_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    id: Uuid,
) -> Result<Option<Order>, sqlx::Error> {
    sqlx::query_as!(
        Order,
        r#"
        SELECT id, product, amount_paisa, method, provider, status, created_at, paid_at,
               failure_reason
        FROM orders
        WHERE id = $1 AND user_id = $2
        "#,
        id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn count_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM orders WHERE user_id = $1"#,
        user_id
    )
    .fetch_one(db)
    .await
}

/// The user's orders, newest first.
pub async fn list_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<Order>, sqlx::Error> {
    sqlx::query_as!(
        Order,
        r#"
        SELECT id, product, amount_paisa, method, provider, status, created_at, paid_at,
               failure_reason
        FROM orders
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

/// An order with its buyer's role, for the mock checkout page and the post-payment
/// redirect.
#[derive(Debug, Clone)]
pub struct OrderWithBuyer {
    pub id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub product: String,
    pub amount_paisa: i64,
    pub method: String,
    pub provider: String,
    pub status: String,
    pub created_at: OffsetDateTime,
}

pub async fn with_buyer<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<OrderWithBuyer>, sqlx::Error> {
    sqlx::query_as!(
        OrderWithBuyer,
        r#"
        SELECT o.id, o.user_id, u.role, o.product, o.amount_paisa, o.method, o.provider,
               o.status, o.created_at
        FROM orders o
        JOIN users u ON u.id = o.user_id
        WHERE o.id = $1
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Locks order `id` for the rest of the transaction (payment outcomes are applied one
/// at a time per order).
pub async fn lock(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<OrderWithBuyer>, sqlx::Error> {
    sqlx::query_as!(
        OrderWithBuyer,
        r#"
        SELECT o.id, o.user_id, u.role, o.product, o.amount_paisa, o.method, o.provider,
               o.status, o.created_at
        FROM orders o
        JOIN users u ON u.id = o.user_id
        WHERE o.id = $1
        FOR UPDATE OF o
        "#,
        id,
    )
    .fetch_optional(conn)
    .await
}

/// Whether another order already used `provider_txn_id`.
pub async fn txn_id_used_elsewhere(
    conn: &mut PgConnection,
    order_id: Uuid,
    provider_txn_id: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM orders WHERE provider_txn_id = $1 AND id <> $2) AS "used!""#,
        provider_txn_id,
        order_id,
    )
    .fetch_one(conn)
    .await
}

/// Marks a locked order paid now. Returns `paid_at`.
pub async fn mark_paid(
    conn: &mut PgConnection,
    id: Uuid,
    provider_txn_id: &str,
) -> Result<OffsetDateTime, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        UPDATE orders
        SET status = 'paid', paid_at = now(), provider_txn_id = $2, failure_reason = NULL
        WHERE id = $1
        RETURNING paid_at AS "paid_at!"
        "#,
        id,
        provider_txn_id,
    )
    .fetch_one(conn)
    .await
}

/// Marks a locked, unpaid order failed.
pub async fn mark_failed(
    conn: &mut PgConnection,
    id: Uuid,
    reason: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE orders SET status = 'failed', failure_reason = $2 WHERE id = $1 AND status <> 'paid'",
        id,
        reason,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Pending orders created before `before`, oldest first (for `payment_reconcile`).
pub async fn pending_before<'e>(
    db: impl PgExecutor<'e>,
    before: OffsetDateTime,
    limit: i64,
) -> Result<Vec<OrderWithBuyer>, sqlx::Error> {
    sqlx::query_as!(
        OrderWithBuyer,
        r#"
        SELECT o.id, o.user_id, u.role, o.product, o.amount_paisa, o.method, o.provider,
               o.status, o.created_at
        FROM orders o
        JOIN users u ON u.id = o.user_id
        WHERE o.status = 'pending' AND o.created_at < $1
        ORDER BY o.created_at, o.id
        LIMIT $2
        "#,
        before,
        limit,
    )
    .fetch_all(db)
    .await
}

/// Cancels an order that is still pending. Returns whether it changed.
pub async fn cancel_if_pending<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    reason: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE orders SET status = 'cancelled', failure_reason = $2
        WHERE id = $1 AND status = 'pending'
        "#,
        id,
        reason,
    )
    .execute(db)
    .await
    .map(|result| result.rows_affected() == 1)
}

/// Records a post that failed signature verification: metadata only (provider, time
/// and a short reason), never the unauthenticated payload. `retention` deletes these
/// after 30 days.
pub async fn insert_rejected_payment_event<'e>(
    db: impl PgExecutor<'e>,
    provider: &str,
    reason: &str,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    let reason: String = reason.chars().take(200).collect();
    sqlx::query!(
        r#"
        INSERT INTO payment_events (id, provider, order_id, payload, signature_ok, reason)
        VALUES ($1, $2, NULL, NULL, false, $3)
        "#,
        id,
        provider,
        reason,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Deletes unsigned payment events received before `before`. Returns how many.
pub async fn delete_unsigned_events_before<'e>(
    db: impl PgExecutor<'e>,
    before: OffsetDateTime,
) -> Result<u64, sqlx::Error> {
    sqlx::query!(
        "DELETE FROM payment_events WHERE NOT signature_ok AND received_at < $1",
        before,
    )
    .execute(db)
    .await
    .map(|result| result.rows_affected())
}

/// Stores a raw provider payload (audit). `order_id` is kept only if that order exists;
/// pass it only for verified payloads.
pub async fn insert_payment_event<'e>(
    db: impl PgExecutor<'e>,
    provider: &str,
    order_id: Option<Uuid>,
    payload: &Value,
    signature_ok: bool,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO payment_events (id, provider, order_id, payload, signature_ok)
        VALUES ($1, $2, (SELECT id FROM orders WHERE id = $3), $4, $5)
        "#,
        id,
        provider,
        order_id,
        payload,
        signature_ok,
    )
    .execute(db)
    .await?;
    Ok(id)
}
