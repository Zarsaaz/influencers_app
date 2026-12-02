//! The owner console's people pages (C11): brands and creators with their rating,
//! reports and last activity, one person's deals, orders and reviews, the per-person
//! activity timeline, and the admin list. Nothing here is scoped to a session user:
//! callers are the platform owner.

use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// Which people `GET /platform/people` shows. `None` fields don't filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct PeopleQuery<'a> {
    pub id: Option<Uuid>,
    /// `brand` or `creator` (admins never match).
    pub role: Option<&'a str>,
    /// `active`, `suspended`, `deleted`, or `all` (deleted ones too); `None` is every
    /// live (not deleted) account.
    pub status: Option<&'a str>,
    pub verified: Option<bool>,
    /// An `ILIKE` pattern (escaped with `\`).
    pub pattern: Option<&'a str>,
    /// `newest` (default), `rating`, `reports` or `active`.
    pub sort: &'a str,
}

/// A brand or creator as the owner sees them in lists.
#[derive(Debug, Clone)]
pub struct PersonRow {
    pub id: Uuid,
    pub role: String,
    pub email: Option<String>,
    pub status: String,
    pub suspended_reason: Option<String>,
    pub email_verified_at: Option<OffsetDateTime>,
    pub last_login_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub deleted_at: Option<OffsetDateTime>,
    pub brand_name: Option<String>,
    pub brand_verified_at: Option<OffsetDateTime>,
    pub username: Option<String>,
    pub creator_display_name: Option<String>,
    pub profile_picture_url: Option<String>,
    pub followers_count: Option<i32>,
    pub sparks: Option<i32>,
    pub rating_count: i64,
    pub rating_sum: i64,
    pub open_reports: i64,
    pub reports_total: i64,
    pub last_active_at: Option<OffsetDateTime>,
}

/// People matching `query`: newest first, or by lowest rating (unrated last), most open
/// reports, or most recent activity. Activity is the latest of the last sign-in, a
/// change on one of their deals and a chat message they sent.
pub async fn list<'e>(
    db: impl PgExecutor<'e>,
    query: &PeopleQuery<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<PersonRow>, sqlx::Error> {
    sqlx::query_as!(
        PersonRow,
        r#"
        SELECT u.id, u.role, u.email::text AS "email?", u.status, u.suspended_reason,
               u.email_verified_at, u.last_login_at, u.created_at, u.deleted_at,
               b.brand_name AS "brand_name?", b.verified_at AS "brand_verified_at?",
               i.username::text AS "username?", c.display_name AS "creator_display_name?",
               i.profile_picture_url AS "profile_picture_url?",
               i.followers_count AS "followers_count?",
               w.sparks AS "sparks?",
               rv.count AS "rating_count!", rv.sum AS "rating_sum!",
               rp.open AS "open_reports!", rp.total AS "reports_total!",
               GREATEST(u.last_login_at, act.at) AS "last_active_at?"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        LEFT JOIN wallets w ON w.user_id = u.id
        CROSS JOIN LATERAL (
            SELECT count(*) AS count, COALESCE(sum(r.rating), 0)::bigint AS sum
            FROM reviews r WHERE r.reviewee_id = u.id
        ) rv
        CROSS JOIN LATERAL (
            SELECT count(*) FILTER (WHERE r.status = 'open') AS open, count(*) AS total
            FROM reports r WHERE r.target_user_id = u.id
        ) rp
        CROSS JOIN LATERAL (
            SELECT GREATEST(
                (SELECT max(d.updated_at) FROM deals d WHERE d.brand_id = u.id),
                (SELECT max(d.updated_at) FROM deals d WHERE d.creator_id = u.id),
                (SELECT max(m.created_at) FROM messages m WHERE m.sender_id = u.id)
            ) AS at
        ) act
        WHERE u.role IN ('brand', 'creator')
          AND ($1::uuid IS NULL OR u.id = $1)
          AND ($2::text IS NULL OR u.role = $2)
          AND (CASE $3::text
                   WHEN 'all' THEN true
                   WHEN 'deleted' THEN u.deleted_at IS NOT NULL
                   WHEN 'active' THEN u.deleted_at IS NULL AND u.status = 'active'
                   WHEN 'suspended' THEN u.deleted_at IS NULL AND u.status = 'suspended'
                   ELSE u.deleted_at IS NULL
               END)
          AND ($4::bool IS NULL OR (u.role = 'brand' AND (b.verified_at IS NOT NULL) = $4))
          AND ($5::text IS NULL
               OR u.email::text ILIKE $5 ESCAPE '\'
               OR b.brand_name ILIKE $5 ESCAPE '\'
               OR i.username::text ILIKE $5 ESCAPE '\'
               OR c.display_name ILIKE $5 ESCAPE '\')
        ORDER BY
            CASE WHEN $6 = 'rating' AND rv.count > 0
                 THEN rv.sum::numeric / rv.count END ASC NULLS LAST,
            CASE WHEN $6 = 'reports' THEN rp.open END DESC NULLS LAST,
            CASE WHEN $6 = 'reports' THEN rp.total END DESC NULLS LAST,
            CASE WHEN $6 = 'active' THEN GREATEST(u.last_login_at, act.at) END DESC NULLS LAST,
            u.created_at DESC, u.id DESC
        LIMIT $7 OFFSET $8
        "#,
        query.id,
        query.role,
        query.status,
        query.verified,
        query.pattern,
        query.sort,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count<'e>(
    db: impl PgExecutor<'e>,
    query: &PeopleQuery<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        WHERE u.role IN ('brand', 'creator')
          AND ($1::uuid IS NULL OR u.id = $1)
          AND ($2::text IS NULL OR u.role = $2)
          AND (CASE $3::text
                   WHEN 'all' THEN true
                   WHEN 'deleted' THEN u.deleted_at IS NOT NULL
                   WHEN 'active' THEN u.deleted_at IS NULL AND u.status = 'active'
                   WHEN 'suspended' THEN u.deleted_at IS NULL AND u.status = 'suspended'
                   ELSE u.deleted_at IS NULL
               END)
          AND ($4::bool IS NULL OR (u.role = 'brand' AND (b.verified_at IS NOT NULL) = $4))
          AND ($5::text IS NULL
               OR u.email::text ILIKE $5 ESCAPE '\'
               OR b.brand_name ILIKE $5 ESCAPE '\'
               OR i.username::text ILIKE $5 ESCAPE '\'
               OR c.display_name ILIKE $5 ESCAPE '\')
        "#,
        query.id,
        query.role,
        query.status,
        query.verified,
        query.pattern,
    )
    .fetch_one(db)
    .await
}

/// One brand or creator (deleted ones too), or `None` (unknown id or an admin).
pub async fn person<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<PersonRow>, sqlx::Error> {
    let query = PeopleQuery {
        id: Some(id),
        status: Some("all"),
        sort: "newest",
        ..PeopleQuery::default()
    };
    Ok(list(db, &query, 1, 0).await?.into_iter().next())
}

// ---------------------------------------------------------------- deals

/// `(status, count)` of the person's deals (either side).
pub async fn deal_counts<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT status, count(*) AS "count!"
        FROM deals
        WHERE brand_id = $1 OR creator_id = $1
        GROUP BY status
        "#,
        user_id,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.status, row.count))
        .collect())
}

/// One of the person's deals with its chat counts.
#[derive(Debug, Clone)]
pub struct PersonDealRow {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub title: String,
    pub status: String,
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub deadline: Date,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub messages: i64,
    pub messages_sent: i64,
}

/// The person's deals (either side), most recently changed first.
pub async fn deals<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<PersonDealRow>, sqlx::Error> {
    sqlx::query_as!(
        PersonDealRow,
        r#"
        SELECT d.id, d.brand_id, d.creator_id, d.title, d.status, d.compensation,
               d.amount_paisa, d.deadline, d.created_at, d.updated_at,
               mc.total AS "messages!", mc.sent AS "messages_sent!"
        FROM deals d
        CROSS JOIN LATERAL (
            SELECT count(*) AS total, count(*) FILTER (WHERE m.sender_id = $1) AS sent
            FROM messages m WHERE m.deal_id = d.id
        ) mc
        WHERE d.brand_id = $1 OR d.creator_id = $1
        ORDER BY d.updated_at DESC, d.id DESC
        LIMIT $2 OFFSET $3
        "#,
        user_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

// ---------------------------------------------------------------- reviews and orders

/// A review the person received.
#[derive(Debug, Clone)]
pub struct ReceivedReviewRow {
    pub id: Uuid,
    pub rating: i16,
    pub comment: Option<String>,
    pub created_at: OffsetDateTime,
    pub reviewer_id: Uuid,
    pub deal_id: Uuid,
    pub deal_title: String,
}

/// The newest `limit` reviews the person received.
pub async fn received_reviews<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<ReceivedReviewRow>, sqlx::Error> {
    sqlx::query_as!(
        ReceivedReviewRow,
        r#"
        SELECT r.id, r.rating, r.comment, r.created_at, r.reviewer_id, r.deal_id,
               d.title AS deal_title
        FROM reviews r
        JOIN deals d ON d.id = r.deal_id
        WHERE r.reviewee_id = $1
        ORDER BY r.created_at DESC, r.id DESC
        LIMIT $2
        "#,
        user_id,
        limit,
    )
    .fetch_all(db)
    .await
}

/// The person's orders, summed up. Money is integer paisa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderTotalsRow {
    pub paid: i64,
    pub paid_paisa: i64,
    pub failed: i64,
    pub pending: i64,
    pub total: i64,
}

pub async fn order_totals<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<OrderTotalsRow, sqlx::Error> {
    sqlx::query_as!(
        OrderTotalsRow,
        r#"
        SELECT count(*) FILTER (WHERE status = 'paid') AS "paid!",
               COALESCE(sum(amount_paisa) FILTER (WHERE status = 'paid'), 0)::bigint
                   AS "paid_paisa!",
               count(*) FILTER (WHERE status = 'failed') AS "failed!",
               count(*) FILTER (WHERE status = 'pending') AS "pending!",
               count(*) AS "total!"
        FROM orders
        WHERE user_id = $1
        "#,
        user_id,
    )
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- activity

/// One event in a person's timeline, before it is turned into a sentence.
#[derive(Debug, Clone)]
pub struct EventRow {
    pub at: OffsetDateTime,
    /// `account`, `deal`, `message`, `review`, `order`, `report`, `moderation` or
    /// `owner_message`.
    pub kind: String,
    /// What happened (per kind; for `moderation` the audit action).
    pub action: String,
    /// Unique per event; orders events with the same time (the cursor's second part).
    pub sort_key: String,
    /// Deal title, product, report reason or message subject.
    pub title: Option<String>,
    /// The other person (counterpart, reviewer, reporter, the admin who acted).
    pub other_id: Option<Uuid>,
    pub amount_paisa: Option<i64>,
    /// Messages sent, review stars or a Sparks delta.
    pub count: Option<i64>,
    /// The person's side (`brand`/`creator`), payment method, report status, or
    /// whether an owner message was delivered.
    pub detail: Option<String>,
    /// Audit `meta` (`moderation` events).
    pub meta: Option<serde_json::Value>,
}

/// The person's events older than the cursor `(before, before_key)`, newest first.
///
/// One `UNION ALL` of small per-source queries, each scoped to the person through an
/// indexed column and limited to `limit` rows, so a page costs at most `limit` rows per
/// source. Messages are counted per deal (bodies are never read); deal milestones come
/// from the deal's timestamps; owner messages are their own events, so their audit
/// entries (`user.message`) are left out.
#[expect(clippy::too_many_lines, reason = "one UNION query over eight sources")]
pub async fn activity<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    before: Option<(OffsetDateTime, &str)>,
    limit: i64,
) -> Result<Vec<EventRow>, sqlx::Error> {
    let (before_at, before_key) = before.map_or((None, None), |(at, key)| (Some(at), Some(key)));
    sqlx::query_as!(
        EventRow,
        r#"
        SELECT feed.at AS "at!", feed.kind AS "kind!", feed.action AS "action!",
               feed.sort_key AS "sort_key!", feed.title AS "title?",
               feed.other_id AS "other_id?", feed.amount_paisa AS "amount_paisa?",
               feed.count AS "count?", feed.detail AS "detail?", feed.meta AS "meta?"
        FROM (
            (SELECT a.at, 'account'::text AS kind, a.action, ('account:' || a.action) AS sort_key,
                    NULL::text AS title, NULL::uuid AS other_id, NULL::bigint AS amount_paisa,
                    NULL::bigint AS count, u.role AS detail, NULL::jsonb AS meta
             FROM users u
             CROSS JOIN LATERAL (VALUES
                 ('signed_up'::text, u.created_at),
                 ('last_sign_in'::text, u.last_login_at)
             ) AS a(action, at)
             WHERE u.id = $1 AND a.at IS NOT NULL
               AND ($2::timestamptz IS NULL OR (a.at, 'account:' || a.action) < ($2, $3::text))
             ORDER BY a.at DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT m.at, 'deal'::text, m.action,
                    ('deal:' || d.id::text || ':' || m.action),
                    d.title,
                    CASE WHEN d.brand_id = $1 THEN d.creator_id ELSE d.brand_id END,
                    d.amount_paisa, NULL::bigint,
                    CASE WHEN d.brand_id = $1 THEN 'brand' ELSE 'creator' END,
                    NULL::jsonb
             FROM deals d
             CROSS JOIN LATERAL (VALUES
                 ('offered'::text, d.created_at),
                 ('accepted'::text, d.accepted_at),
                 ('submitted'::text, d.submitted_at),
                 ('approved'::text, d.approved_at),
                 ('paid'::text, d.paid_marked_at),
                 ('completed'::text, d.completed_at),
                 ('disputed'::text, d.disputed_at),
                 (d.status, CASE WHEN d.status IN ('declined', 'withdrawn', 'cancelled', 'expired')
                                 THEN d.closed_at END)
             ) AS m(action, at)
             WHERE (d.brand_id = $1 OR d.creator_id = $1) AND m.at IS NOT NULL
               AND ($2::timestamptz IS NULL
                    OR (m.at, 'deal:' || d.id::text || ':' || m.action) < ($2, $3::text))
             ORDER BY m.at DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT max(m.created_at), 'message'::text, 'sent'::text,
                    ('message:' || d.id::text),
                    d.title,
                    CASE WHEN d.brand_id = $1 THEN d.creator_id ELSE d.brand_id END,
                    NULL::bigint, count(*),
                    CASE WHEN d.brand_id = $1 THEN 'brand' ELSE 'creator' END,
                    NULL::jsonb
             FROM messages m
             JOIN deals d ON d.id = m.deal_id
             WHERE m.sender_id = $1
             GROUP BY d.id, d.title, d.brand_id, d.creator_id
             HAVING $2::timestamptz IS NULL
                 OR (max(m.created_at), 'message:' || d.id::text) < ($2, $3::text)
             ORDER BY 1 DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT r.created_at, 'review'::text,
                    CASE WHEN r.reviewer_id = $1 THEN 'given' ELSE 'received' END,
                    ('review:' || r.id::text),
                    d.title,
                    CASE WHEN r.reviewer_id = $1 THEN r.reviewee_id ELSE r.reviewer_id END,
                    NULL::bigint, r.rating::bigint, r.comment, NULL::jsonb
             FROM reviews r
             JOIN deals d ON d.id = r.deal_id
             WHERE (r.reviewer_id = $1 OR r.reviewee_id = $1)
               AND ($2::timestamptz IS NULL
                    OR (r.created_at, 'review:' || r.id::text) < ($2, $3::text))
             ORDER BY r.created_at DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT COALESCE(o.paid_at, o.updated_at), 'order'::text, o.status,
                    ('order:' || o.id::text),
                    o.product, NULL::uuid, o.amount_paisa, NULL::bigint, o.method, NULL::jsonb
             FROM orders o
             WHERE o.user_id = $1 AND o.status IN ('paid', 'failed')
               AND ($2::timestamptz IS NULL
                    OR (COALESCE(o.paid_at, o.updated_at), 'order:' || o.id::text) < ($2, $3::text))
             ORDER BY COALESCE(o.paid_at, o.updated_at) DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT r.created_at, 'report'::text,
                    CASE WHEN r.reporter_id = $1 THEN 'filed' ELSE 'received' END,
                    ('report:' || r.id::text),
                    r.reason,
                    CASE WHEN r.reporter_id = $1 THEN r.target_user_id ELSE r.reporter_id END,
                    NULL::bigint, NULL::bigint, r.status, NULL::jsonb
             FROM reports r
             WHERE (r.reporter_id = $1 OR r.target_user_id = $1)
               AND ($2::timestamptz IS NULL
                    OR (r.created_at, 'report:' || r.id::text) < ($2, $3::text))
             ORDER BY r.created_at DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT a.created_at, 'moderation'::text, a.action,
                    ('audit:' || a.id::text),
                    NULL::text, a.actor_id, NULL::bigint, NULL::bigint, NULL::text, a.meta
             FROM audit_log a
             WHERE a.target_type = 'user' AND a.target_id = $1 AND a.action <> 'user.message'
               AND ($2::timestamptz IS NULL
                    OR (a.created_at, 'audit:' || a.id::text) < ($2, $3::text))
             ORDER BY a.created_at DESC, 4 DESC
             LIMIT $4)
            UNION ALL
            (SELECT om.created_at, 'owner_message'::text, om.kind,
                    ('owner_message:' || om.id::text),
                    om.subject, NULL::uuid, NULL::bigint, NULL::bigint,
                    CASE WHEN om.delivered THEN 'delivered' ELSE 'not_delivered' END,
                    NULL::jsonb
             FROM owner_messages om
             WHERE om.user_id = $1
               AND ($2::timestamptz IS NULL
                    OR (om.created_at, 'owner_message:' || om.id::text) < ($2, $3::text))
             ORDER BY om.created_at DESC, 4 DESC
             LIMIT $4)
        ) feed
        ORDER BY feed.at DESC, feed.sort_key DESC
        LIMIT $4
        "#,
        user_id,
        before_at,
        before_key,
        limit,
    )
    .fetch_all(db)
    .await
}

// ---------------------------------------------------------------- admins

/// An admin account (live ones only).
#[derive(Debug, Clone)]
pub struct AdminRow {
    pub id: Uuid,
    pub email: Option<String>,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub last_login_at: Option<OffsetDateTime>,
}

/// Every live admin, newest first.
pub async fn admins<'e>(db: impl PgExecutor<'e>) -> Result<Vec<AdminRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminRow,
        r#"
        SELECT id, email::text AS "email?", status, created_at, last_login_at
        FROM users
        WHERE role = 'admin' AND deleted_at IS NULL
        ORDER BY created_at DESC, id DESC
        "#,
    )
    .fetch_all(db)
    .await
}

/// The live admin `id`, or `None`.
pub async fn admin<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<Option<AdminRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminRow,
        r#"
        SELECT id, email::text AS "email?", status, created_at, last_login_at
        FROM users
        WHERE id = $1 AND role = 'admin' AND deleted_at IS NULL
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Removes an admin (locked by the caller): no email, no password, marked deleted and
/// suspended, and every session from before `revoked_at` refused. Returns `false` when
/// `id` is not a live admin.
pub async fn remove_admin<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    revoked_at: OffsetDateTime,
) -> Result<bool, sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET deleted_at = now(),
            status = 'suspended',
            suspended_reason = 'Admin access removed by the platform owner',
            email = NULL,
            email_verified_at = NULL,
            password_hash = NULL,
            sessions_valid_after = GREATEST(COALESCE(sessions_valid_after, $2), $2)
        WHERE id = $1 AND role = 'admin' AND deleted_at IS NULL
        "#,
        id,
        revoked_at,
    )
    .execute(db)
    .await
    .map(|done| done.rows_affected() == 1)
}
