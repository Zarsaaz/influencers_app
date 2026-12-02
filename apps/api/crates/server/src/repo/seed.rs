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
    pub submitted_at: Option<OffsetDateTime>,
    pub approved_at: Option<OffsetDateTime>,
    pub paid_marked_at: Option<OffsetDateTime>,
    pub completed_at: Option<OffsetDateTime>,
    pub disputed_at: Option<OffsetDateTime>,
    pub closed_at: Option<OffsetDateTime>,
    pub post_url: Option<&'a str>,
    pub post_metrics: Option<serde_json::Value>,
    pub payment_reference: Option<&'a str>,
    pub dispute_reason: Option<&'a str>,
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
                           created_at, updated_at, submitted_at, approved_at, paid_marked_at,
                           completed_at, disputed_at, post_url, post_verified, post_metrics,
                           payment_reference, dispute_reason)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17,
                $18, $19, $20, $21, $22, $23, $24, $25, $26::jsonb IS NOT NULL, $26, $27, $28)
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
        deal.submitted_at,
        deal.approved_at,
        deal.paid_marked_at,
        deal.completed_at,
        deal.disputed_at,
        deal.post_url,
        deal.post_metrics,
        deal.payment_reference,
        deal.dispute_reason,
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
#[derive(Debug, Clone)]
pub struct SeedNotification<'a> {
    pub user_id: Uuid,
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub link: &'a str,
    pub params: Option<serde_json::Value>,
    pub read_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

pub async fn insert_notification<'e>(
    db: impl PgExecutor<'e>,
    notification: &SeedNotification<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO notifications (id, user_id, kind, title, body, link, params, read_at,
                                   created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)
        "#,
        Uuid::now_v7(),
        notification.user_id,
        notification.kind,
        notification.title,
        notification.body,
        notification.link,
        notification.params,
        notification.read_at,
        notification.created_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A back-dated review.
#[derive(Debug, Clone, Copy)]
pub struct SeedReview<'a> {
    pub deal_id: Uuid,
    pub reviewer_id: Uuid,
    pub reviewee_id: Uuid,
    pub rating: i16,
    pub comment: Option<&'a str>,
    pub created_at: OffsetDateTime,
}

pub async fn insert_review<'e>(
    db: impl PgExecutor<'e>,
    review: &SeedReview<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO reviews (id, deal_id, reviewer_id, reviewee_id, rating, comment, created_at,
                             updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
        "#,
        Uuid::now_v7(),
        review.deal_id,
        review.reviewer_id,
        review.reviewee_id,
        review.rating,
        review.comment,
        review.created_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A creator's stored post, to stand in as a demo deliverable.
#[derive(Debug, Clone)]
pub struct SeedPost {
    pub id: String,
    pub permalink: String,
    pub media_type: String,
    pub thumbnail_url: Option<String>,
    pub like_count: i32,
    pub comments_count: i32,
    pub posted_at: OffsetDateTime,
}

/// The creator's newest stored post from before `before` (else their oldest one).
pub async fn post_before<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    before: OffsetDateTime,
) -> Result<Option<SeedPost>, sqlx::Error> {
    sqlx::query_as!(
        SeedPost,
        r#"
        SELECT id, permalink, media_type, thumbnail_url, like_count, comments_count, posted_at
        FROM ig_media
        WHERE user_id = $1
        ORDER BY posted_at <= $2 DESC,
                 CASE WHEN posted_at <= $2 THEN posted_at END DESC,
                 posted_at ASC
        LIMIT 1
        "#,
        user_id,
        before,
    )
    .fetch_optional(db)
    .await
}

/// The id of the brand's campaign with this title, if it exists.
pub async fn find_campaign<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
    title: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        "SELECT id FROM campaigns WHERE brand_id = $1 AND title = $2",
        brand_id,
        title,
    )
    .fetch_optional(db)
    .await
}

/// A back-dated demo campaign in either status.
#[derive(Debug, Clone)]
pub struct SeedCampaign<'a> {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub title: &'a str,
    pub description: &'a str,
    pub niche: &'a str,
    pub city: Option<&'a str>,
    pub compensation: &'a str,
    pub budget_per_creator_paisa: Option<i64>,
    pub deliverables: serde_json::Value,
    pub deadline: Date,
    pub status: &'a str,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

pub async fn insert_campaign<'e>(
    db: impl PgExecutor<'e>,
    campaign: &SeedCampaign<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO campaigns (id, brand_id, title, description, niche, city, compensation,
                               budget_per_creator_paisa, deliverables, deadline, status,
                               created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
        "#,
        campaign.id,
        campaign.brand_id,
        campaign.title,
        campaign.description,
        campaign.niche,
        campaign.city,
        campaign.compensation,
        campaign.budget_per_creator_paisa,
        campaign.deliverables,
        campaign.deadline,
        campaign.status,
        campaign.created_at,
        campaign.updated_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A back-dated demo application (not `converted`: that goes through the offer path).
#[derive(Debug, Clone, Copy)]
pub struct SeedApplication<'a> {
    pub id: Uuid,
    pub campaign_id: Uuid,
    pub creator_id: Uuid,
    pub pitch: &'a str,
    pub status: &'a str,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// Inserts the application; `false` if the creator already applied to the campaign.
pub async fn insert_application<'e>(
    db: impl PgExecutor<'e>,
    application: &SeedApplication<'_>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO applications (id, campaign_id, creator_id, pitch, status, created_at,
                                  updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT ON CONSTRAINT applications_campaign_id_creator_id_key DO NOTHING
        RETURNING id
        "#,
        application.id,
        application.campaign_id,
        application.creator_id,
        application.pitch,
        application.status,
        application.created_at,
        application.updated_at,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}
