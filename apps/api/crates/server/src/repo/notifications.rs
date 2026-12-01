//! In-app notifications (SPEC §3, §11). Every email event also writes one; the
//! notifications API reads them. Every query is scoped to the owner (`user_id`).

use serde::Serialize;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// A notification to store. `kind` is lowercase with underscores (e.g. `order_paid`);
/// `link` is a web app path such as `/brand/billing`.
#[derive(Debug, Clone, Copy)]
pub struct NewNotification<'a> {
    pub user_id: Uuid,
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub link: Option<&'a str>,
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    notification: &NewNotification<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO notifications (id, user_id, kind, title, body, link)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
        id,
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Stores a `new_message` notification, coalesced: if the recipient still has an unread
/// one for the same deal (`link`), it is updated (newest text, moved to the top)
/// instead of adding another row.
pub async fn upsert_unread<'e>(
    db: impl PgExecutor<'e>,
    notification: &NewNotification<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO notifications (id, user_id, kind, title, body, link)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (user_id, link) WHERE kind = 'new_message' AND read_at IS NULL
        DO UPDATE SET title = EXCLUDED.title, body = EXCLUDED.body, created_at = now()
        "#,
        Uuid::now_v7(),
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A notification as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Notification {
    pub id: Uuid,
    /// What happened, e.g. `offer_received`, `offer_accepted`, `new_message`,
    /// `order_paid`. The web app localizes known kinds and falls back to `title`/`body`.
    #[schema(example = "offer_received")]
    pub kind: String,
    /// English.
    #[schema(example = "New offer from Noor Threads")]
    pub title: String,
    /// English.
    pub body: String,
    /// Web app path to open, e.g. `/creator/deals/{id}`.
    #[schema(
        required = true,
        example = "/creator/deals/019ad3c2-7b1e-7c4d-9f00-5b2f0c1d2e3f"
    )]
    pub link: Option<String>,
    /// `null` while unread.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub read_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

/// The user's notifications (all, or unread only), newest first.
pub async fn list_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    unread_only: bool,
    limit: i64,
    offset: i64,
) -> Result<Vec<Notification>, sqlx::Error> {
    sqlx::query_as!(
        Notification,
        r#"
        SELECT id, kind, title, body, link, read_at, created_at
        FROM notifications
        WHERE user_id = $1 AND (NOT $2 OR read_at IS NULL)
        ORDER BY created_at DESC, id DESC
        LIMIT $3 OFFSET $4
        "#,
        user_id,
        unread_only,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_for_user<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    unread_only: bool,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM notifications
        WHERE user_id = $1 AND (NOT $2 OR read_at IS NULL)
        "#,
        user_id,
        unread_only,
    )
    .fetch_one(db)
    .await
}

/// Marks the user's notifications with these ids read (other users' ids are ignored).
pub async fn mark_read<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    ids: &[Uuid],
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE notifications SET read_at = now()
        WHERE user_id = $1 AND id = ANY($2) AND read_at IS NULL
        "#,
        user_id,
        ids,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}

/// Marks every notification of the user read.
pub async fn mark_all_read<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<u64, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE notifications SET read_at = now() WHERE user_id = $1 AND read_at IS NULL",
        user_id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected())
}
