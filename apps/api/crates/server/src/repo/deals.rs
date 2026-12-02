//! `deals` (SPEC §3, §4). Every read a participant makes filters by the session user as
//! `brand_id` or `creator_id` (a user has one role, so `brand_id = $me OR creator_id =
//! $me` is exactly "my deals"); non-participants see nothing and get 404.

use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A creator an offer can go to: active, onboarded, not deleted. The lookups below lock
/// the creator's `users` row (`FOR SHARE`) for the caller's transaction, so a
/// concurrent account deletion (which locks it `FOR UPDATE` and then checks for open
/// deals) either waits for the offer and sees it, or wins and the offer finds no one.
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
        FOR SHARE OF u
        "#,
        username,
    )
    .fetch_optional(db)
    .await
}

/// [`offer_target`] by user id (an applicant an offer goes to).
pub async fn offer_target_by_id<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<OfferTarget>, sqlx::Error> {
    sqlx::query_as!(
        OfferTarget,
        r#"
        SELECT u.id AS user_id, i.username::text AS "username!", c.display_name, c.paid_only
        FROM users u
        JOIN instagram_accounts i ON i.user_id = u.id
        JOIN creator_profiles c ON c.user_id = u.id
        WHERE u.id = $1
          AND u.role = 'creator'
          AND u.status = 'active'
          AND u.deleted_at IS NULL
          AND c.onboarded_at IS NOT NULL
        FOR SHARE OF u
        "#,
        user_id,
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
    /// The campaign the offer comes from (an application turned into an offer).
    pub campaign_id: Option<Uuid>,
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
                           amount_paisa, product_details, deadline, payment_due, status, expires_at,
                           campaign_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'offered', $12, $13)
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
        deal.campaign_id,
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
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub payment_due: Date,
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
        SELECT id, brand_id, creator_id, status, title, expires_at, compensation,
               amount_paisa, payment_due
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

/// Locks any deal (`FOR UPDATE`) for an admin decision.
pub async fn lock_unscoped(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<LockedDeal>, sqlx::Error> {
    sqlx::query_as!(
        LockedDeal,
        r#"
        SELECT id, brand_id, creator_id, status, title, expires_at, compensation,
               amount_paisa, payment_due
        FROM deals
        WHERE id = $1
        FOR UPDATE
        "#,
        id,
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
        SELECT id, brand_id, creator_id, status, title, expires_at, compensation,
               amount_paisa, payment_due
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
        SELECT id, brand_id, creator_id, status, title, expires_at, compensation,
               amount_paisa, payment_due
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
        SELECT id, brand_id, creator_id, status, title, expires_at, compensation,
               amount_paisa, payment_due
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
    /// Set with `post_url` when the post was verified on Instagram.
    pub post_verified: Option<bool>,
    /// Replaces `post_metrics` when set.
    pub post_metrics: Option<serde_json::Value>,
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
            disputed_at = CASE WHEN $3::text = 'disputed_at' THEN now() ELSE disputed_at END,
            closed_at = CASE WHEN $4 THEN now() ELSE closed_at END,
            decline_reason = COALESCE($5, decline_reason),
            cancel_reason = COALESCE($6, cancel_reason),
            revision_note = CASE WHEN $8 THEN NULL ELSE COALESCE($7, revision_note) END,
            post_url = COALESCE($9, post_url),
            payment_reference = COALESCE($10, payment_reference),
            dispute_reason = COALESCE($11, dispute_reason),
            post_verified = COALESCE($12, post_verified),
            post_metrics = COALESCE($13, post_metrics)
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
        update.post_verified,
        update.post_metrics,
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
    pub disputed_at: Option<OffsetDateTime>,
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
    /// Reviews the brand received and the sum of their stars.
    pub brand_rating_count: i64,
    pub brand_rating_sum: i64,
    /// Reviews the creator received and the sum of their stars.
    pub creator_rating_count: i64,
    pub creator_rating_sum: i64,
}

/// The deal if `user_id` is its brand or creator.
pub async fn find_view<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    user_id: Uuid,
) -> Result<Option<DealRow>, sqlx::Error> {
    find_view_scoped(db, id, Some(user_id)).await
}

/// Any deal, whoever its parties are (admins only).
pub async fn find_view_unscoped<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<DealRow>, sqlx::Error> {
    find_view_scoped(db, id, None).await
}

/// The deal if `user_id` is its brand or creator; any deal for `None`.
async fn find_view_scoped<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    user_id: Option<Uuid>,
) -> Result<Option<DealRow>, sqlx::Error> {
    sqlx::query_as!(
        DealRow,
        r#"
        SELECT d.id, d.brand_id, d.creator_id, d.campaign_id, d.title, d.brief, d.deliverables,
               d.compensation, d.amount_paisa, d.product_details, d.deadline, d.payment_due,
               d.status, d.expires_at, d.post_url, d.post_verified, d.post_metrics,
               d.revision_note, d.payment_reference, d.decline_reason, d.cancel_reason,
               d.dispute_reason, d.accepted_at, d.submitted_at, d.approved_at, d.paid_marked_at,
               d.completed_at, d.disputed_at, d.closed_at, d.created_at, d.updated_at,
               b.brand_name AS "brand_name?",
               b.verified_at AS "brand_verified_at?",
               b.instagram_handle AS "brand_instagram_handle?",
               b.city AS "brand_city?",
               i.username::text AS "creator_username?",
               c.display_name AS "creator_display_name?",
               i.profile_picture_url AS "creator_profile_picture_url?",
               i.followers_count AS "creator_followers_count?",
               c.realness AS "creator_realness?",
               br.n AS "brand_rating_count!",
               br.total AS "brand_rating_sum!",
               cr.n AS "creator_rating_count!",
               cr.total AS "creator_rating_sum!"
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN creator_profiles c ON c.user_id = d.creator_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = d.brand_id
        ) br
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = d.creator_id
        ) cr
        WHERE d.id = $1 AND ($2::uuid IS NULL OR d.brand_id = $2 OR d.creator_id = $2)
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
    pub brand_rating_count: i64,
    pub brand_rating_sum: i64,
    pub creator_rating_count: i64,
    pub creator_rating_sum: i64,
    /// `revision_note` is set.
    pub has_revision_note: bool,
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
               i.profile_picture_url AS "creator_profile_picture_url?",
               br.n AS "brand_rating_count!",
               br.total AS "brand_rating_sum!",
               cr.n AS "creator_rating_count!",
               cr.total AS "creator_rating_sum!",
               d.revision_note IS NOT NULL AS "has_revision_note!"
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN creator_profiles c ON c.user_id = d.creator_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        LEFT JOIN LATERAL (
            SELECT max(created_at) AS last_message_at FROM messages WHERE deal_id = d.id
        ) m ON true
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = d.brand_id
        ) br
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = d.creator_id
        ) cr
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

/// A creator's earnings totals (SPEC §12 creator dashboard).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EarningsTotals {
    pub completed_deals: i64,
    /// Cash from completed `paid` / `paid_plus_product` deals.
    pub earned_paisa: i64,
    /// Cash of approved and paid (not yet confirmed) deals.
    pub pending_paisa: i64,
    pub barter_completed: i64,
}

pub async fn earnings_totals<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
) -> Result<EarningsTotals, sqlx::Error> {
    sqlx::query_as!(
        EarningsTotals,
        r#"
        SELECT count(*) FILTER (WHERE status = 'completed') AS "completed_deals!",
               COALESCE(sum(amount_paisa) FILTER (
                   WHERE status = 'completed' AND compensation <> 'barter'), 0
               )::bigint AS "earned_paisa!",
               COALESCE(sum(amount_paisa) FILTER (
                   WHERE status IN ('approved', 'paid') AND compensation <> 'barter'), 0
               )::bigint AS "pending_paisa!",
               count(*) FILTER (
                   WHERE status = 'completed' AND compensation = 'barter'
               ) AS "barter_completed!"
        FROM deals
        WHERE creator_id = $1
        "#,
        creator_id,
    )
    .fetch_one(db)
    .await
}

/// Cash earned per Asia/Karachi month (`YYYY-MM`) from deals completed since `since`;
/// months without earnings are absent.
pub async fn earnings_by_month<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
    since: OffsetDateTime,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT to_char(completed_at AT TIME ZONE 'Asia/Karachi', 'YYYY-MM') AS "month!",
               COALESCE(sum(amount_paisa), 0)::bigint AS "earned_paisa!"
        FROM deals
        WHERE creator_id = $1 AND status = 'completed' AND compensation <> 'barter'
          AND completed_at >= $2
        GROUP BY 1
        "#,
        creator_id,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.month, row.earned_paisa))
        .collect())
}

/// `(brand_id, paid, on_time)` for each of `brand_ids` with paid deals: the same
/// numbers as [`paid_on_time_counts`], for a whole page of brands in one query.
pub async fn paid_on_time_counts_for<'e>(
    db: impl PgExecutor<'e>,
    brand_ids: &[Uuid],
    window: i64,
) -> Result<Vec<(Uuid, i64, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT brand_id AS "brand_id!",
               count(*) AS "paid!",
               count(*) FILTER (
                   WHERE (paid_marked_at AT TIME ZONE 'Asia/Karachi')::date <= payment_due
               ) AS "on_time!"
        FROM (
            SELECT brand_id, paid_marked_at, payment_due,
                   row_number() OVER (PARTITION BY brand_id ORDER BY paid_marked_at DESC) AS n
            FROM deals
            WHERE brand_id = ANY($1) AND paid_marked_at IS NOT NULL
        ) recent
        WHERE n <= $2
        GROUP BY brand_id
        "#,
        brand_ids,
        window,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.brand_id, row.paid, row.on_time))
        .collect())
}

/// The caller's deals per list tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TabCounts {
    pub offers: i64,
    pub active: i64,
    pub closed: i64,
}

/// How many of `user_id`'s deals (as brand or creator) are in each tab's statuses: one
/// pass over the user's deals.
pub async fn tab_counts<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    offers: &[&str],
    active: &[&str],
    closed: &[&str],
) -> Result<TabCounts, sqlx::Error> {
    let owned = |statuses: &[&str]| statuses.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    sqlx::query_as!(
        TabCounts,
        r#"
        SELECT count(*) FILTER (WHERE status = ANY($2)) AS "offers!",
               count(*) FILTER (WHERE status = ANY($3)) AS "active!",
               count(*) FILTER (WHERE status = ANY($4)) AS "closed!"
        FROM deals
        WHERE brand_id = $1 OR creator_id = $1
        "#,
        user_id,
        &owned(offers),
        &owned(active),
        &owned(closed),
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

/// An `approved` deal whose payment is overdue, claimed for today's reminder.
#[derive(Debug, Clone)]
pub struct LateDeal {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub title: String,
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub payment_due: Date,
}

/// Ids of `approved` deals with `payment_due` before `today` that have not been
/// reminded today, oldest due first.
pub async fn due_for_payment_reminder<'e>(
    db: impl PgExecutor<'e>,
    today: Date,
    limit: i64,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT id FROM deals
        WHERE status = 'approved' AND payment_due < $1
          AND (last_late_reminder_on IS NULL OR last_late_reminder_on < $1)
        ORDER BY payment_due, id
        LIMIT $2
        "#,
        today,
        limit,
    )
    .fetch_all(db)
    .await
}

/// Marks today's late-payment reminder as sent (`last_late_reminder_on = today`) if the
/// deal is still approved, overdue and not yet reminded today. `None` otherwise (paid,
/// disputed or reminded meanwhile): at most one reminder per deal per day.
pub async fn claim_payment_reminder(
    conn: &mut PgConnection,
    id: Uuid,
    today: Date,
) -> Result<Option<LateDeal>, sqlx::Error> {
    sqlx::query_as!(
        LateDeal,
        r#"
        UPDATE deals SET last_late_reminder_on = $2
        WHERE id = $1 AND status = 'approved' AND payment_due < $2
          AND (last_late_reminder_on IS NULL OR last_late_reminder_on < $2)
        RETURNING id, brand_id, creator_id, title, compensation, amount_paisa, payment_due
        "#,
        id,
        today,
    )
    .fetch_optional(conn)
    .await
}

/// Dev tool: makes payment due on `due` (pulling `deadline` back too when needed, to
/// keep `payment_due >= deadline`) for a deal that is not paid yet. `false` for any
/// other status.
pub async fn backdate_payment_due<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    due: Date,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE deals SET payment_due = $2, deadline = LEAST(deadline, $2)
        WHERE id = $1 AND status IN ('accepted', 'submitted', 'approved')
        "#,
        id,
        due,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}
