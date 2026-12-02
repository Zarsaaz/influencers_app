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

/// Fills `params` on deal-room and order notifications stored without them (rows from
/// before notifications carried params), from their deal or order, so the web app can
/// show them in Roman Urdu. Returns how many rows changed.
pub async fn backfill_notification_params<'e>(db: impl PgExecutor<'e>) -> Result<u64, sqlx::Error> {
    let deals = sqlx::query!(
        r#"
        WITH linked AS (
            SELECT n.id AS notification_id,
                   jsonb_strip_nulls(jsonb_build_object(
                       'deal_title', d.title,
                       'other_party', CASE WHEN n.user_id = d.brand_id
                                          THEN COALESCE(cp.display_name, i.username::text)
                                          ELSE bp.brand_name END,
                       'amount_paisa', d.amount_paisa,
                       'compensation', d.compensation,
                       'date', CASE
                           WHEN n.kind = 'offer_received'
                               THEN ((d.expires_at AT TIME ZONE 'Asia/Karachi')::date)::text
                           WHEN n.kind IN ('deliverable_approved', 'payment_late',
                                           'payment_reminder_sent')
                               THEN d.payment_due::text
                       END,
                       'text', CASE n.kind
                           WHEN 'offer_declined' THEN d.decline_reason
                           WHEN 'deal_cancelled' THEN d.cancel_reason
                           WHEN 'deal_disputed' THEN d.dispute_reason
                           WHEN 'revision_requested' THEN d.revision_note
                           WHEN 'new_message' THEN CASE
                               WHEN starts_with(n.body, d.title || ': ')
                                   THEN substr(n.body, char_length(d.title) + 3)
                           END
                       END,
                       'reference', CASE WHEN n.kind = 'payment_marked'
                                         THEN d.payment_reference END,
                       'campaign_title', CASE WHEN n.kind = 'offer_received' THEN c.title END
                   )) AS params
            FROM notifications n
            JOIN deals d ON d.id::text = split_part(n.link, '/', 4)
            LEFT JOIN brand_profiles bp ON bp.user_id = d.brand_id
            LEFT JOIN creator_profiles cp ON cp.user_id = d.creator_id
            LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
            LEFT JOIN campaigns c ON c.id = d.campaign_id
            WHERE n.params IS NULL
              AND n.link ~ '^/(brand|creator)/deals/[0-9a-f-]{36}$'
              AND n.user_id IN (d.brand_id, d.creator_id)
        )
        UPDATE notifications n SET params = linked.params
        FROM linked
        WHERE n.id = linked.notification_id
        "#,
    )
    .execute(db)
    .await?;
    Ok(deals.rows_affected())
}

/// [`backfill_notification_params`] for `order_paid` notifications (amount and product
/// from the order they link to).
pub async fn backfill_order_notification_params<'e>(
    db: impl PgExecutor<'e>,
) -> Result<u64, sqlx::Error> {
    let orders = sqlx::query!(
        r#"
        UPDATE notifications n
        SET params = jsonb_build_object('amount_paisa', o.amount_paisa, 'product', o.product)
        FROM orders o
        WHERE n.params IS NULL
          AND n.kind = 'order_paid'
          AND n.link ~ '^/(brand|creator)/billing\?order=[0-9a-f-]{36}$'
          AND o.id::text = split_part(n.link, '=', 2)
          AND o.user_id = n.user_id
        "#,
    )
    .execute(db)
    .await?;
    Ok(orders.rows_affected())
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
    pub product_details: Option<&'a str>,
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
                               created_at, updated_at, product_details)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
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
        campaign.product_details,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Sets a demo campaign's `product_details` if it still holds the migration's
/// placeholder (its description). `true` when it changed.
pub async fn replace_placeholder_product<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    details: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE campaigns SET product_details = $2
        WHERE id = $1 AND compensation <> 'paid' AND product_details = left(description, 500)
        "#,
        id,
        details,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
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

/// A demo report in any status (closed ones carry their resolver).
#[derive(Debug, Clone)]
pub struct SeedUserReport<'a> {
    pub id: Uuid,
    pub reporter_id: Uuid,
    pub target_user_id: Uuid,
    pub deal_id: Option<Uuid>,
    pub reason: &'a str,
    pub details: &'a str,
    pub status: &'a str,
    pub resolution_note: Option<&'a str>,
    pub resolved_by: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

/// A demo report by its natural key (reporter, target, details).
pub async fn find_report<'e>(
    db: impl PgExecutor<'e>,
    reporter_id: Uuid,
    target_user_id: Uuid,
    details: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT id FROM reports
        WHERE reporter_id = $1 AND target_user_id = $2 AND details = $3
        "#,
        reporter_id,
        target_user_id,
        details,
    )
    .fetch_optional(db)
    .await
}

/// Inserts a demo report. `false` when an open report with the same key already exists
/// (one filed by hand while testing).
pub async fn insert_report<'e>(
    db: impl PgExecutor<'e>,
    report: &SeedUserReport<'_>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO reports (id, reporter_id, target_user_id, deal_id, reason, details, status,
                             resolution_note, resolved_by, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        ON CONFLICT (reporter_id, target_user_id, deal_id) WHERE status = 'open' DO NOTHING
        RETURNING id
        "#,
        report.id,
        report.reporter_id,
        report.target_user_id,
        report.deal_id,
        report.reason,
        report.details,
        report.status,
        report.resolution_note,
        report.resolved_by,
        report.created_at,
        report.updated_at,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}

/// A back-dated audit entry (what the seeded action would have written then).
pub async fn insert_audit<'e>(
    db: impl PgExecutor<'e>,
    actor_id: Option<Uuid>,
    action: &str,
    target: (&str, Uuid),
    meta: &serde_json::Value,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO audit_log (id, actor_id, action, target_type, target_id, meta, created_at,
                               updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $7)
        "#,
        Uuid::now_v7(),
        actor_id,
        action,
        target.0,
        target.1,
        meta,
        at,
    )
    .execute(db)
    .await
    .map(drop)
}
