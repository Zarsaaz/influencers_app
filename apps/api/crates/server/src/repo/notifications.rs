//! In-app notifications (SPEC §3, §11). Every email event also writes one; the
//! notifications API reads them. Every query is scoped to the owner (`user_id`).

use domain::offer::Compensation;
use serde::{Deserialize, Serialize};
use sqlx::PgExecutor;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

/// The values a notification's text was built from, so the web app can render it in
/// Roman Urdu (`title` and `body` stay the English fallback). Only the keys that apply
/// to the `kind` are present.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct NotificationParams {
    /// The deal's title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "Winter lawn launch")]
    pub deal_title: Option<String>,
    /// The other party: the brand name (to creators) or the creator's name (to brands).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "Noor Threads")]
    pub other_party: Option<String>,
    /// Integer paisa: the deal's cash amount, or a paid order's amount.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount_paisa: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compensation: Option<Compensation>,
    /// `YYYY-MM-DD` (Asia/Karachi): when an offer expires, payment is due or a pass
    /// ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(format = Date, example = "2026-12-30")]
    pub date: Option<String>,
    /// Free text from the other party: a decline, cancel or dispute reason, a revision
    /// note, a message preview or a review comment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The payment reference given with `mark-paid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// Review stars (1-5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<i16>,
    /// Days a payment is overdue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days_late: Option<i64>,
    /// Product id (`spark_5`, `brand_pass`, …) of an order or pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
    /// The campaign's title (application notifications, and offers made from an
    /// application).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(example = "Winter shawl styling")]
    pub campaign_title: Option<String>,
    /// How serious a message from the platform owner is (`platform_message`; the
    /// owner's subject and text are the notification's `title` and `body`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_kind: Option<domain::owner::OwnerMessageKind>,
}

impl NotificationParams {
    /// For storing (`None` when empty).
    pub fn to_json(&self) -> Option<serde_json::Value> {
        if *self == Self::default() {
            return None;
        }
        serde_json::to_value(self).ok()
    }
}

/// A notification to store. `kind` is lowercase with underscores (e.g. `order_paid`);
/// `link` is a web app path such as `/brand/billing`.
#[derive(Debug, Clone, Copy)]
pub struct NewNotification<'a> {
    pub user_id: Uuid,
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub link: Option<&'a str>,
    pub params: Option<&'a NotificationParams>,
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    notification: &NewNotification<'_>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO notifications (id, user_id, kind, title, body, link, params)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
        id,
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
        notification.params.and_then(NotificationParams::to_json),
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
        INSERT INTO notifications (id, user_id, kind, title, body, link, params)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (user_id, link) WHERE kind = 'new_message' AND read_at IS NULL
        DO UPDATE SET title = EXCLUDED.title, body = EXCLUDED.body, params = EXCLUDED.params,
                      created_at = now()
        "#,
        Uuid::now_v7(),
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
        notification.params.and_then(NotificationParams::to_json),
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
    /// The values `title`/`body` were built from, for localized rendering; `null` for
    /// older notifications.
    #[schema(required = true, value_type = Option<NotificationParams>)]
    pub params: Option<serde_json::Value>,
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
        SELECT id, kind, title, body, link, params, read_at, created_at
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
