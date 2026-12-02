//! `owner_messages`: what the platform owner sent to a brand or creator, kept as a
//! record whether or not the email went out.

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct OwnerMessageRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: String,
    pub subject: String,
    pub body: String,
    pub sent_to_email: Option<String>,
    pub delivered: bool,
    pub error: Option<String>,
    pub created_at: OffsetDateTime,
}

/// A message to store before it is sent.
#[derive(Debug, Clone, Copy)]
pub struct NewOwnerMessage<'a> {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: &'a str,
    pub subject: &'a str,
    pub body: &'a str,
    /// The verified address it goes to (`None`: in-app only).
    pub sent_to_email: Option<&'a str>,
    /// Why it won't be emailed (e.g. no verified email).
    pub error: Option<&'a str>,
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    message: &NewOwnerMessage<'_>,
) -> Result<OwnerMessageRow, sqlx::Error> {
    sqlx::query_as!(
        OwnerMessageRow,
        r#"
        INSERT INTO owner_messages (id, user_id, kind, subject, body, sent_to_email, error)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id, user_id, kind, subject, body, sent_to_email, delivered, error, created_at
        "#,
        message.id,
        message.user_id,
        message.kind,
        message.subject,
        message.body,
        message.sent_to_email,
        message.error,
    )
    .fetch_one(db)
    .await
}

/// Records the delivery outcome: `error` `None` means the mailer accepted it.
pub async fn set_outcome<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    error: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE owner_messages SET delivered = ($2::text IS NULL), error = $2 WHERE id = $1",
        id,
        error,
    )
    .execute(db)
    .await
    .map(drop)
}

/// The person's messages, newest first.
pub async fn list_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<OwnerMessageRow>, sqlx::Error> {
    sqlx::query_as!(
        OwnerMessageRow,
        r#"
        SELECT id, user_id, kind, subject, body, sent_to_email, delivered, error, created_at
        FROM owner_messages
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

pub async fn count_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM owner_messages WHERE user_id = $1"#,
        user_id,
    )
    .fetch_one(db)
    .await
}

/// Drops the address from the person's messages (account deletion); the messages stay.
pub async fn forget_address<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE owner_messages SET sent_to_email = NULL WHERE user_id = $1 AND sent_to_email IS NOT NULL",
        user_id,
    )
    .execute(db)
    .await
    .map(drop)
}
