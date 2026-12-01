//! `deals` (SPEC §3, §4). Every read a participant makes filters by the session user as
//! `brand_id` or `creator_id` (a user has one role, so `brand_id = $me OR creator_id =
//! $me` is exactly "my deals"); non-participants see nothing and get 404.

use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A creator an offer can go to: active, onboarded, not deleted.
#[derive(Debug, Clone)]
pub struct OfferTarget {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub paid_only: bool,
}

pub async fn offer_target<'e>(
    db: impl PgExecutor<'e>,
    username: &str,
) -> Result<Option<OfferTarget>, sqlx::Error> {
    sqlx::query_as!(
        OfferTarget,
        r#"
        SELECT u.id AS user_id, i.username::text AS "username!", c.display_name, c.paid_only
        FROM instagram_accounts i
        JOIN users u ON u.id = i.user_id
        JOIN creator_profiles c ON c.user_id = u.id
        WHERE i.username = $1::text::citext
          AND u.role = 'creator'
          AND u.status = 'active'
          AND u.deleted_at IS NULL
          AND c.onboarded_at IS NOT NULL
        "#,
        username,
    )
    .fetch_optional(db)
    .await
}

/// A new `offered` deal.
#[derive(Debug, Clone)]
pub struct NewDeal<'a> {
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
    pub expires_at: OffsetDateTime,
}

/// Inserts an `offered` deal. `false` (nothing inserted) when the brand already has an
/// open offer to this creator (the partial unique index `deals_one_open_offer_idx`).
pub async fn insert_offer<'e>(
    db: impl PgExecutor<'e>,
    deal: &NewDeal<'_>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO deals (id, brand_id, creator_id, title, brief, deliverables, compensation,
                           amount_paisa, product_details, deadline, payment_due, status, expires_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'offered', $12)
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
        deal.expires_at,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}

/// The fields a transition needs, read with the row locked.
#[derive(Debug, Clone)]
pub struct LockedDeal {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub status: String,
    pub title: String,
    pub expires_at: OffsetDateTime,
}

/// Locks the deal (`FOR UPDATE`) if `user_id` is its brand or creator.
pub async fn lock_for_party(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<LockedDeal>, sqlx::Error> {
    sqlx::query_as!(
        LockedDeal,
        r#"
        SELECT id, brand_id, creator_id, status, title, expires_at
        FROM deals
        WHERE id = $1 AND (brand_id = $2 OR creator_id = $2)
        FOR UPDATE
        "#,
        id,
        user_id,
    )
    .fetch_optional(conn)
    .await
}

/// Locks the deal for a chat post (`FOR SHARE`: waits for a transition in progress, and
/// a transition waits for the post) if `user_id` is its brand or creator.
pub async fn share_lock_for_party(
    conn: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<LockedDeal>, sqlx::Error> {
    sqlx::query_as!(
        LockedDeal,
        r#"
        SELECT id, brand_id, creator_id, status, title, expires_at
        FROM deals
        WHERE id = $1 AND (brand_id = $2 OR creator_id = $2)
        FOR SHARE
        "#,
        id,
        user_id,
    )
    .fetch_optional(conn)
    .await
}

/// The deal's parties and status, if `user_id` is one of them (no lock).
pub async fn find_for_party<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<LockedDeal>, sqlx::Error> {
    sqlx::query_as!(
        LockedDeal,
        r#"
        SELECT id, brand_id, creator_id, status, title, expires_at
        FROM deals
        WHERE id = $1 AND (brand_id = $2 OR creator_id = $2)
        "#,
        id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// Ids of `offered` deals past `expires_at`, oldest first.
pub async fn due_for_expiry<'e>(
    db: impl PgExecutor<'e>,
    limit: i64,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT id FROM deals
        WHERE status = 'offered' AND expires_at < now()
        ORDER BY expires_at, id
        LIMIT $1
        "#,
        limit,
    )
    .fetch_all(db)
    .await
}

/// Locks an offer that is still due for expiry. `None` if it changed meanwhile, or if
/// another transaction holds its row (an API action in progress: `SKIP LOCKED`, the
/// next run looks again).
pub async fn lock_due_for_expiry(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<LockedDeal>, sqlx::Error> {
    sqlx::query_as!(
        LockedDeal,
        r#"
        SELECT id, brand_id, creator_id, status, title, expires_at
        FROM deals
        WHERE id = $1 AND status = 'offered' AND expires_at < now()
        FOR UPDATE SKIP LOCKED
        "#,
        id,
    )
    .fetch_optional(conn)
    .await
}

/// A status change plus its side columns. `None` fields keep their current value.
#[derive(Debug, Clone, Default)]
pub struct DealUpdate<'a> {
    pub status: &'a str,
    /// Timestamp column to stamp with `now()` (`accepted_at`, `submitted_at`, …).
    pub milestone: Option<&'static str>,
    /// Stamp `closed_at`.
    pub closes: bool,
    pub decline_reason: Option<&'a str>,
    pub cancel_reason: Option<&'a str>,
    pub revision_note: Option<&'a str>,
    pub clear_revision_note: bool,
    pub post_url: Option<&'a str>,
    pub payment_reference: Option<&'a str>,
    pub dispute_reason: Option<&'a str>,
}

/// Applies `update` to the deal (call it with the row locked, after the state machine
/// allowed the transition).
pub async fn apply_update(
    conn: &mut PgConnection,
    id: Uuid,
    update: &DealUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE deals SET
            status = $2,
            accepted_at = CASE WHEN $3::text = 'accepted_at' THEN now() ELSE accepted_at END,
            submitted_at = CASE WHEN $3::text = 'submitted_at' THEN now() ELSE submitted_at END,
            approved_at = CASE WHEN $3::text = 'approved_at' THEN now() ELSE approved_at END,
            paid_marked_at = CASE WHEN $3::text = 'paid_marked_at' THEN now() ELSE paid_marked_at END,
            completed_at = CASE WHEN $3::text = 'completed_at' THEN now() ELSE completed_at END,
            closed_at = CASE WHEN $4 THEN now() ELSE closed_at END,
            decline_reason = COALESCE($5, decline_reason),
            cancel_reason = COALESCE($6, cancel_reason),
            revision_note = CASE WHEN $8 THEN NULL ELSE COALESCE($7, revision_note) END,
            post_url = COALESCE($9, post_url),
            payment_reference = COALESCE($10, payment_reference),
            dispute_reason = COALESCE($11, dispute_reason)
        WHERE id = $1
        "#,
        id,
        update.status,
        update.milestone,
        update.closes,
        update.decline_reason,
        update.cancel_reason,
        update.revision_note,
        update.clear_revision_note,
        update.post_url,
        update.payment_reference,
        update.dispute_reason,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Dev tool: makes an open offer due for expiry (`expires_at = now() - 1s`). `false`
/// when the deal is not `offered`.
pub async fn force_expire<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE deals SET expires_at = now() - interval '1 second'
        WHERE id = $1 AND status = 'offered'
        "#,
        id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// `(brand_id, creator_id, status)` of any deal (dev tools only; callers check access).
pub async fn parties<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<(Uuid, Uuid, String)>, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT brand_id, creator_id, status FROM deals WHERE id = $1",
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| (row.brand_id, row.creator_id, row.status)))
}

/// Everything `GET /deals/{id}` shows, with both parties' public details.
#[derive(Debug, Clone)]
pub struct DealRow {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub campaign_id: Option<Uuid>,
    pub title: String,
    pub brief: String,
    pub deliverables: serde_json::Value,
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub product_details: Option<String>,
    pub deadline: Date,
    pub payment_due: Date,
    pub status: String,
    pub expires_at: OffsetDateTime,
    pub post_url: Option<String>,
    pub post_verified: bool,
    pub post_metrics: Option<serde_json::Value>,
    pub revision_note: Option<String>,
    pub payment_reference: Option<String>,
    pub decline_reason: Option<String>,
    pub cancel_reason: Option<String>,
    pub dispute_reason: Option<String>,
    pub accepted_at: Option<OffsetDateTime>,
    pub submitted_at: Option<OffsetDateTime>,
    pub approved_at: Option<OffsetDateTime>,
    pub paid_marked_at: Option<OffsetDateTime>,
    pub completed_at: Option<OffsetDateTime>,
    pub closed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub brand_name: Option<String>,
    pub brand_verified_at: Option<OffsetDateTime>,
    pub brand_instagram_handle: Option<String>,
    pub brand_city: Option<String>,
    pub creator_username: Option<String>,
    pub creator_display_name: Option<String>,
    pub creator_profile_picture_url: Option<String>,
    pub creator_followers_count: Option<i32>,
    pub creator_realness: Option<i16>,
}

/// The deal if `user_id` is its brand or creator.
pub async fn find_view<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<DealRow>, sqlx::Error> {
    sqlx::query_as!(
        DealRow,
        r#"
        SELECT d.id, d.brand_id, d.creator_id, d.campaign_id, d.title, d.brief, d.deliverables,
               d.compensation, d.amount_paisa, d.product_details, d.deadline, d.payment_due,
               d.status, d.expires_at, d.post_url, d.post_verified, d.post_metrics,
               d.revision_note, d.payment_reference, d.decline_reason, d.cancel_reason,
               d.dispute_reason, d.accepted_at, d.submitted_at, d.approved_at, d.paid_marked_at,
               d.completed_at, d.closed_at, d.created_at, d.updated_at,
               b.brand_name AS "brand_name?",
               b.verified_at AS "brand_verified_at?",
               b.instagram_handle AS "brand_instagram_handle?",
               b.city AS "brand_city?",
               i.username::text AS "creator_username?",
               c.display_name AS "creator_display_name?",
               i.profile_picture_url AS "creator_profile_picture_url?",
               i.followers_count AS "creator_followers_count?",
               c.realness AS "creator_realness?"
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN creator_profiles c ON c.user_id = d.creator_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        WHERE d.id = $1 AND (d.brand_id = $2 OR d.creator_id = $2)
        "#,
        id,
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// A deal in a list.
#[derive(Debug, Clone)]
pub struct SummaryRow {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub status: String,
    pub title: String,
    pub deliverables: serde_json::Value,
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub deadline: Date,
    pub payment_due: Date,
    pub expires_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
    pub last_activity_at: OffsetDateTime,
    pub brand_name: Option<String>,
    pub brand_verified_at: Option<OffsetDateTime>,
    pub creator_username: Option<String>,
    pub creator_display_name: Option<String>,
    pub creator_profile_picture_url: Option<String>,
}

/// Deals where `user_id` is the brand or the creator, optionally only with one of
/// `statuses` (empty = all), newest activity (status change or message) first.
pub async fn list_for_party<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    statuses: &[String],
    limit: i64,
    offset: i64,
) -> Result<Vec<SummaryRow>, sqlx::Error> {
    sqlx::query_as!(
        SummaryRow,
        r#"
        SELECT d.id, d.brand_id, d.creator_id, d.status, d.title, d.deliverables,
               d.compensation, d.amount_paisa, d.deadline, d.payment_due, d.expires_at,
               d.created_at,
               GREATEST(d.updated_at, COALESCE(m.last_message_at, d.updated_at))
                   AS "last_activity_at!",
               b.brand_name AS "brand_name?",
               b.verified_at AS "brand_verified_at?",
               i.username::text AS "creator_username?",
               c.display_name AS "creator_display_name?",
               i.profile_picture_url AS "creator_profile_picture_url?"
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN creator_profiles c ON c.user_id = d.creator_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        LEFT JOIN LATERAL (
            SELECT max(created_at) AS last_message_at FROM messages WHERE deal_id = d.id
        ) m ON true
        WHERE (d.brand_id = $1 OR d.creator_id = $1)
          AND (cardinality($2::text[]) = 0 OR d.status = ANY($2))
        ORDER BY GREATEST(d.updated_at, COALESCE(m.last_message_at, d.updated_at)) DESC,
                 d.id DESC
        LIMIT $3 OFFSET $4
        "#,
        user_id,
        statuses,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_for_party<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    statuses: &[String],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM deals
        WHERE (brand_id = $1 OR creator_id = $1)
          AND (cardinality($2::text[]) = 0 OR status = ANY($2))
        "#,
        user_id,
        statuses,
    )
    .fetch_one(db)
    .await
}

/// `(paid, on_time)` over the brand's last `window` paid deals: marked paid on or
/// before `payment_due` (Asia/Karachi date) counts as on time.
pub async fn paid_on_time_counts<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
    window: i64,
) -> Result<(i64, i64), sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT count(*) AS "paid!",
               count(*) FILTER (
                   WHERE (paid_marked_at AT TIME ZONE 'Asia/Karachi')::date <= payment_due
               ) AS "on_time!"
        FROM (
            SELECT paid_marked_at, payment_due FROM deals
            WHERE brand_id = $1 AND paid_marked_at IS NOT NULL
            ORDER BY paid_marked_at DESC
            LIMIT $2
        ) recent
        "#,
        brand_id,
        window,
    )
    .fetch_one(db)
    .await?;
    Ok((row.paid, row.on_time))
}
