//! Brand Pass / Creator Pass (SPEC §6). A pass is active while
//! `starts_at <= now() < ends_at`.

use sqlx::{PgConnection, PgExecutor};
use time::OffsetDateTime;
use uuid::Uuid;

/// `passes.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PassKind {
    BrandPass,
    CreatorPass,
}

impl PassKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BrandPass => "brand_pass",
            Self::CreatorPass => "creator_pass",
        }
    }
}

/// Whether the user holds an active pass of `kind` right now.
pub async fn has_active<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    kind: PassKind,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM passes
            WHERE user_id = $1 AND kind = $2 AND starts_at <= now() AND ends_at > now()
        ) AS "active!"
        "#,
        user_id,
        kind.as_str(),
    )
    .fetch_one(db)
    .await
}

/// A pass to store. `order_id` is `None` for passes granted without a purchase.
#[derive(Debug, Clone, Copy)]
pub struct NewPass {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: PassKind,
    pub starts_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    pub order_id: Option<Uuid>,
}

pub async fn insert<'e>(db: impl PgExecutor<'e>, pass: &NewPass) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO passes (id, user_id, kind, starts_at, ends_at, order_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
        pass.id,
        pass.user_id,
        pass.kind.as_str(),
        pass.starts_at,
        pass.ends_at,
        pass.order_id,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A pass's id and (new) end.
#[derive(Debug, Clone, Copy)]
pub struct PassPeriod {
    pub id: Uuid,
    pub ends_at: OffsetDateTime,
}

/// Extends the user's active pass of `kind` by `days` from its current end, or starts a
/// new one now (linked to `order_id`). Extending clears `reminded_at`, so the new end
/// date gets its own reminder. Call inside the transaction that marks the order paid.
pub async fn extend_or_start(
    conn: &mut PgConnection,
    user_id: Uuid,
    kind: PassKind,
    days: i32,
    order_id: Uuid,
) -> Result<PassPeriod, sqlx::Error> {
    // Two purchases of the same user must not both see "no active pass" and start two.
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('passes:' || $1::text, 0))",
        user_id.to_string(),
    )
    .execute(&mut *conn)
    .await?;
    let extended = sqlx::query_as!(
        PassPeriod,
        r#"
        UPDATE passes
        SET ends_at = ends_at + make_interval(days => $3), reminded_at = NULL
        WHERE id = (
            SELECT id FROM passes
            WHERE user_id = $1 AND kind = $2 AND starts_at <= now() AND ends_at > now()
            ORDER BY ends_at DESC
            LIMIT 1
        )
        RETURNING id, ends_at
        "#,
        user_id,
        kind.as_str(),
        days,
    )
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(period) = extended {
        return Ok(period);
    }
    sqlx::query_as!(
        PassPeriod,
        r#"
        INSERT INTO passes (id, user_id, kind, starts_at, ends_at, order_id)
        VALUES ($1, $2, $3, now(), now() + make_interval(days => $4), $5)
        RETURNING id, ends_at
        "#,
        Uuid::now_v7(),
        user_id,
        kind.as_str(),
        days,
        order_id,
    )
    .fetch_one(&mut *conn)
    .await
}

/// An active pass ending soon whose owner has not been reminded yet.
#[derive(Debug, Clone)]
pub struct DueReminder {
    pub pass_id: Uuid,
    pub user_id: Uuid,
    pub role: String,
    pub kind: String,
    pub ends_at: OffsetDateTime,
}

/// Active passes of active accounts ending within `within_days`, not yet reminded,
/// soonest first.
pub async fn due_for_reminder<'e>(
    db: impl PgExecutor<'e>,
    within_days: i32,
    limit: i64,
) -> Result<Vec<DueReminder>, sqlx::Error> {
    sqlx::query_as!(
        DueReminder,
        r#"
        SELECT p.id AS pass_id, p.user_id, u.role, p.kind, p.ends_at
        FROM passes p
        JOIN users u ON u.id = p.user_id
        WHERE p.reminded_at IS NULL
          AND p.ends_at > now()
          AND p.ends_at <= now() + make_interval(days => $1)
          AND u.status = 'active'
          AND u.deleted_at IS NULL
        ORDER BY p.ends_at
        LIMIT $2
        "#,
        within_days,
        limit,
    )
    .fetch_all(db)
    .await
}

/// Claims the reminder for `pass_id`; `false` if it was already sent.
pub async fn mark_reminded(conn: &mut PgConnection, pass_id: Uuid) -> Result<bool, sqlx::Error> {
    let claimed = sqlx::query_scalar!(
        "UPDATE passes SET reminded_at = now() WHERE id = $1 AND reminded_at IS NULL RETURNING id",
        pass_id,
    )
    .fetch_optional(conn)
    .await?;
    Ok(claimed.is_some())
}
