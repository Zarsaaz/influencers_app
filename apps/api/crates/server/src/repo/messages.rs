//! Deal chat `messages` (SPEC §4). Callers check that the reader/sender is a participant
//! of the deal first.

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct MessageRow {
    pub id: Uuid,
    pub sender_id: Uuid,
    pub body: String,
    pub created_at: OffsetDateTime,
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
    sender_id: Uuid,
    body: &str,
) -> Result<MessageRow, sqlx::Error> {
    sqlx::query_as!(
        MessageRow,
        r#"
        INSERT INTO messages (id, deal_id, sender_id, body)
        VALUES ($1, $2, $3, $4)
        RETURNING id, sender_id, body, created_at
        "#,
        Uuid::now_v7(),
        deal_id,
        sender_id,
        body,
    )
    .fetch_one(db)
    .await
}

/// Where a page of messages starts (exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    /// From the first message.
    Start,
    /// After this message id (UUIDv7 ids are time-ordered).
    Id(Uuid),
    /// After this instant.
    Time(OffsetDateTime),
}

/// Up to `limit` messages of the deal after `after`, oldest first.
pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
    after: After,
    limit: i64,
) -> Result<Vec<MessageRow>, sqlx::Error> {
    let (after_id, after_time) = match after {
        After::Start => (None, None),
        After::Id(id) => (Some(id), None),
        After::Time(at) => (None, Some(at)),
    };
    sqlx::query_as!(
        MessageRow,
        r#"
        SELECT id, sender_id, body, created_at
        FROM messages
        WHERE deal_id = $1
          AND ($2::uuid IS NULL OR id > $2)
          AND ($3::timestamptz IS NULL OR created_at > $3)
        ORDER BY id
        LIMIT $4
        "#,
        deal_id,
        after_id,
        after_time,
        limit,
    )
    .fetch_all(db)
    .await
}

/// How many messages the deal's chat has (admin deal view).
pub async fn count_for_deal<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM messages WHERE deal_id = $1"#,
        deal_id
    )
    .fetch_one(db)
    .await
}
