//! Queries only the development `seed-demo` command uses (back-dated rows).

use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Serializes concurrent `seed-demo` runs (released when the transaction ends).
pub async fn lock<'e>(db: impl PgExecutor<'e>) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtext('dealpakki.seed-demo'))")
        .execute(db)
        .await
        .map(drop)
}

/// Inserts a creator user (no email, no password) who joined at `joined_at`.
pub async fn insert_creator_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    joined_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO users (id, role, last_login_at, created_at)
        VALUES ($1, 'creator', now(), $2)
        "#,
        id,
        joined_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// What the `seed-demo` report shows about a creator.
#[derive(Debug, Clone, Copy)]
pub struct CreatorState {
    pub realness: Option<i16>,
    pub creator_pass: bool,
}

pub async fn creator_state<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<CreatorState, sqlx::Error> {
    sqlx::query_as!(
        CreatorState,
        r#"
        SELECT
            (SELECT realness FROM creator_profiles WHERE user_id = $1) AS realness,
            EXISTS (
                SELECT 1 FROM passes
                WHERE user_id = $1 AND kind = 'creator_pass'
                  AND starts_at <= now() AND ends_at > now()
            ) AS "creator_pass!"
        "#,
        user_id,
    )
    .fetch_one(db)
    .await
}

/// The id of the demo deal with this brand, creator and title, if it exists.
pub async fn find_deal<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
    creator_id: Uuid,
    title: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM deals WHERE brand_id = $1 AND creator_id = $2 AND title = $3",
        brand_id,
        creator_id,
        title,
    )
    .fetch_optional(db)
    .await
}

/// A back-dated demo deal in any status.
#[derive(Debug, Clone)]
pub struct SeedDeal<'a> {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub title: &'a str,
    pub brief: &'a str,
    pub deliverables: serde_json::Value,
    pub compensation: &'a str,
    pub amount_paisa: Option<i64>,
    pub product_details: Option<&'a str>,
    pub deadline: Date,
    pub payment_due: Date,
    pub status: &'a str,
    pub expires_at: OffsetDateTime,
    pub decline_reason: Option<&'a str>,
    pub cancel_reason: Option<&'a str>,
    pub accepted_at: Option<OffsetDateTime>,
    pub closed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Inserts the deal. `false` (nothing inserted) for an `offered` deal when the brand
/// already has another open offer to the creator.
pub async fn insert_deal<'e>(
    db: impl PgExecutor<'e>,
    deal: &SeedDeal<'_>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO deals (id, brand_id, creator_id, title, brief, deliverables, compensation,
                           amount_paisa, product_details, deadline, payment_due, status,
                           expires_at, decline_reason, cancel_reason, accepted_at, closed_at,
                           created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                $18, $19)
        ON CONFLICT (brand_id, creator_id) WHERE status = 'offered' DO NOTHING
        RETURNING id
        "#,
        deal.id,
        deal.brand_id,
        deal.creator_id,
        deal.title,
        deal.brief,
        deal.deliverables,
        deal.compensation,
        deal.amount_paisa,
        deal.product_details,
        deal.deadline,
        deal.payment_due,
        deal.status,
        deal.expires_at,
        deal.decline_reason,
        deal.cancel_reason,
        deal.accepted_at,
        deal.closed_at,
        deal.created_at,
        deal.updated_at,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}

/// A back-dated chat message.
pub async fn insert_message<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
    sender_id: Uuid,
    body: &str,
    created_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO messages (id, deal_id, sender_id, body, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $5)
        "#,
        Uuid::now_v7(),
        deal_id,
        sender_id,
        body,
        created_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A back-dated notification (`read_at` set for ones the user already saw).
#[derive(Debug, Clone, Copy)]
pub struct SeedNotification<'a> {
    pub user_id: Uuid,
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub link: &'a str,
    pub read_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

pub async fn insert_notification<'e>(
    db: impl PgExecutor<'e>,
    notification: &SeedNotification<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO notifications (id, user_id, kind, title, body, link, read_at, created_at,
                                   updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8)
        "#,
        Uuid::now_v7(),
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
        notification.read_at,
        notification.created_at,
    )
    .execute(db)
    .await
    .map(drop)
}
