//! In-app notifications (SPEC §3, §11). Every email event also writes one; the
//! notifications API reads them (C5).

use sqlx::PgExecutor;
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
