//! Aggregate reads for the owner console (SPEC §17): users, money, offers, Sparks and
//! the activity feed. Read-only, across all accounts; callers are `OwnerSession`s.
//!
//! "Days" are Asia/Karachi calendar days: `((t AT TIME ZONE 'UTC') + 5 hours)::date`
//! (UTC+5 all year, like `domain::calendar`). Series are zero-filled by the caller.

use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// User totals.
#[derive(Debug, Clone)]
pub struct UserTotals {
    pub total: i64,
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    pub new_today: i64,
    pub new_7d: i64,
    pub new_30d: i64,
    pub suspended: i64,
    pub deleted: i64,
    pub verified_brands: i64,
}

/// Live accounts by role, new sign-ups since `today` (Asia/Karachi midnight), 7 and 30
/// days, suspended accounts and verified brands.
pub async fn user_totals<'e>(
    db: impl PgExecutor<'e>,
    today: OffsetDateTime,
) -> Result<UserTotals, sqlx::Error> {
    sqlx::query_as!(
        UserTotals,
        r#"
        SELECT count(*) FILTER (WHERE u.deleted_at IS NULL) AS "total!",
               count(*) FILTER (WHERE u.deleted_at IS NULL AND u.role = 'creator') AS "creators!",
               count(*) FILTER (WHERE u.deleted_at IS NULL AND u.role = 'brand') AS "brands!",
               count(*) FILTER (WHERE u.deleted_at IS NULL AND u.role = 'admin') AS "admins!",
               count(*) FILTER (WHERE u.created_at >= $1) AS "new_today!",
               count(*) FILTER (WHERE u.created_at >= now() - interval '7 days') AS "new_7d!",
               count(*) FILTER (WHERE u.created_at >= now() - interval '30 days') AS "new_30d!",
               count(*) FILTER (WHERE u.deleted_at IS NULL AND u.status = 'suspended')
                   AS "suspended!",
               count(*) FILTER (WHERE u.deleted_at IS NOT NULL) AS "deleted!",
               count(*) FILTER (
                   WHERE u.deleted_at IS NULL AND u.role = 'brand' AND b.verified_at IS NOT NULL
               ) AS "verified_brands!"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        "#,
        today,
    )
    .fetch_one(db)
    .await
}

/// Revenue (paid orders, paisa).
#[derive(Debug, Clone)]
pub struct RevenueTotals {
    pub today: i64,
    pub last_7d: i64,
    pub last_30d: i64,
    pub all_time: i64,
    pub paid_orders: i64,
}

pub async fn revenue_totals<'e>(
    db: impl PgExecutor<'e>,
    today: OffsetDateTime,
) -> Result<RevenueTotals, sqlx::Error> {
    sqlx::query_as!(
        RevenueTotals,
        r#"
        SELECT COALESCE(sum(amount_paisa) FILTER (WHERE paid_at >= $1), 0)::bigint AS "today!",
               COALESCE(sum(amount_paisa) FILTER (WHERE paid_at >= now() - interval '7 days'), 0)::bigint
                   AS "last_7d!",
               COALESCE(sum(amount_paisa) FILTER (WHERE paid_at >= now() - interval '30 days'), 0)::bigint
                   AS "last_30d!",
               COALESCE(sum(amount_paisa), 0)::bigint AS "all_time!",
               count(*) AS "paid_orders!"
        FROM orders
        WHERE status = 'paid'
        "#,
        today,
    )
    .fetch_one(db)
    .await
}

/// Offers sent and how the last 30 days' offers were answered.
#[derive(Debug, Clone)]
pub struct OfferTotals {
    pub sent_today: i64,
    pub sent_7d: i64,
    pub sent_30d: i64,
    /// Of the last 30 days' offers: accepted (whatever happened after).
    pub accepted_30d: i64,
    /// Of the last 30 days' offers: no longer open (accepted, declined, withdrawn or
    /// expired).
    pub decided_30d: i64,
}

pub async fn offer_totals<'e>(
    db: impl PgExecutor<'e>,
    today: OffsetDateTime,
) -> Result<OfferTotals, sqlx::Error> {
    sqlx::query_as!(
        OfferTotals,
        r#"
        SELECT count(*) FILTER (WHERE created_at >= $1) AS "sent_today!",
               count(*) FILTER (WHERE created_at >= now() - interval '7 days') AS "sent_7d!",
               count(*) AS "sent_30d!",
               count(*) FILTER (WHERE accepted_at IS NOT NULL) AS "accepted_30d!",
               count(*) FILTER (WHERE status <> 'offered') AS "decided_30d!"
        FROM deals
        -- `$1` (today's Asia/Karachi midnight) is always within the last 30 days.
        WHERE created_at >= now() - interval '30 days'
        "#,
        today,
    )
    .fetch_one(db)
    .await
}

/// Sparks issued and spent since `since`.
#[derive(Debug, Clone)]
pub struct SparksFlow {
    /// Purchases, pass grants and positive admin adjustments.
    pub issued: i64,
    /// Offer holds minus their refunds.
    pub spent: i64,
}

pub async fn sparks_flow<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<SparksFlow, sqlx::Error> {
    sqlx::query_as!(
        SparksFlow,
        r#"
        SELECT COALESCE(sum(delta) FILTER (
                   WHERE reason IN ('purchase', 'pass_grant')
                      OR (reason = 'admin_adjust' AND delta > 0)
               ), 0)::bigint AS "issued!",
               (COALESCE(-sum(delta) FILTER (WHERE reason = 'offer_hold'), 0)
                - COALESCE(sum(delta) FILTER (WHERE reason = 'offer_refund'), 0))::bigint
                   AS "spent!"
        FROM spark_ledger
        WHERE created_at >= $1
        "#,
        since,
    )
    .fetch_one(db)
    .await
}

/// `(Asia/Karachi day, revenue paisa, paid orders)` for paid orders since `since`.
pub async fn daily_revenue<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<Vec<(Date, i64, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT ((paid_at AT TIME ZONE 'UTC') + interval '5 hours')::date AS "day!",
               sum(amount_paisa)::bigint AS "revenue!",
               count(*) AS "orders!"
        FROM orders
        WHERE status = 'paid' AND paid_at >= $1
        GROUP BY 1
        "#,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.day, row.revenue, row.orders))
        .collect())
}

/// Revenue and paid orders since `since`, per product (`by_method = false`) or per
/// payment method.
pub async fn revenue_breakdown<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
    by_method: bool,
) -> Result<Vec<(String, i64, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT CASE WHEN $2 THEN method ELSE product END AS "key!",
               sum(amount_paisa)::bigint AS "revenue!",
               count(*) AS "orders!"
        FROM orders
        WHERE status = 'paid' AND paid_at >= $1
        GROUP BY 1
        ORDER BY 2 DESC, 1
        "#,
        since,
        by_method,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.key, row.revenue, row.orders))
        .collect())
}

/// `(status, count)` of orders created since `since`.
pub async fn order_statuses<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"SELECT status, count(*) AS "count!" FROM orders WHERE created_at >= $1 GROUP BY status"#,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.status, row.count))
        .collect())
}

/// A paid order with its buyer.
#[derive(Debug, Clone)]
pub struct PaidOrderRow {
    pub id: Uuid,
    pub buyer_id: Uuid,
    pub buyer_role: String,
    /// Brand name, Instagram username or email.
    pub buyer: Option<String>,
    pub product: String,
    pub amount_paisa: i64,
    pub method: String,
    pub provider: String,
    pub paid_at: OffsetDateTime,
}

pub async fn latest_paid_orders<'e>(
    db: impl PgExecutor<'e>,
    limit: i64,
) -> Result<Vec<PaidOrderRow>, sqlx::Error> {
    sqlx::query_as!(
        PaidOrderRow,
        r#"
        SELECT o.id, o.user_id AS buyer_id, u.role AS buyer_role,
               COALESCE(b.brand_name, i.username::text, u.email::text) AS "buyer?",
               o.product, o.amount_paisa, o.method, o.provider, o.paid_at AS "paid_at!"
        FROM orders o
        JOIN users u ON u.id = o.user_id
        LEFT JOIN brand_profiles b ON b.user_id = o.user_id
        LEFT JOIN instagram_accounts i ON i.user_id = o.user_id
        WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
        ORDER BY o.paid_at DESC, o.id DESC
        LIMIT $1
        "#,
        limit,
    )
    .fetch_all(db)
    .await
}

/// `(kind, accounts)` with an active pass right now.
pub async fn active_passes<'e>(db: impl PgExecutor<'e>) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT kind, count(DISTINCT user_id) AS "accounts!"
        FROM passes
        WHERE starts_at <= now() AND ends_at > now()
        GROUP BY kind
        "#,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.kind, row.accounts))
        .collect())
}

/// `(Asia/Karachi day, role, sign-ups)` since `since` (anonymized accounts included:
/// they did sign up).
pub async fn daily_signups<'e>(
    db: impl PgExecutor<'e>,
    since: OffsetDateTime,
) -> Result<Vec<(Date, String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT ((created_at AT TIME ZONE 'UTC') + interval '5 hours')::date AS "day!",
               role, count(*) AS "count!"
        FROM users
        WHERE created_at >= $1
        GROUP BY 1, 2
        "#,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.day, row.role, row.count))
        .collect())
}

/// A recent sign-up.
#[derive(Debug, Clone)]
pub struct SignupRow {
    pub id: Uuid,
    pub role: String,
    pub status: String,
    /// Brand name, Instagram username, creator name or email.
    pub display: Option<String>,
    pub username: Option<String>,
    pub email_verified: bool,
    pub deleted: bool,
    pub created_at: OffsetDateTime,
}

pub async fn latest_signups<'e>(
    db: impl PgExecutor<'e>,
    limit: i64,
) -> Result<Vec<SignupRow>, sqlx::Error> {
    sqlx::query_as!(
        SignupRow,
        r#"
        SELECT u.id, u.role, u.status,
               COALESCE(b.brand_name, i.username::text, c.display_name, u.email::text) AS "display?",
               i.username::text AS "username?",
               (u.email_verified_at IS NOT NULL) AS "email_verified!",
               (u.deleted_at IS NOT NULL) AS "deleted!",
               u.created_at
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        ORDER BY u.created_at DESC, u.id DESC
        LIMIT $1
        "#,
        limit,
    )
    .fetch_all(db)
    .await
}

/// One activity feed row (the summary is written by the caller).
#[derive(Debug, Clone)]
pub struct ActivityRow {
    pub at: OffsetDateTime,
    /// `audit`, `signup`, `offer`, `deal` or `payment`.
    pub kind: String,
    /// Audit action, role, deal milestone or product.
    pub sub: String,
    pub actor: Option<String>,
    pub target: Option<String>,
    /// Deal title or payment method.
    pub detail: Option<String>,
    pub amount_paisa: Option<i64>,
    pub ref_id: Option<Uuid>,
    pub username: Option<String>,
}

/// The newest `limit` events before `before` (all kinds, or only `kind`).
#[expect(clippy::too_many_lines, reason = "one UNION query over five sources")]
pub async fn activity<'e>(
    db: impl PgExecutor<'e>,
    kind: Option<&str>,
    before: Option<OffsetDateTime>,
    limit: i64,
) -> Result<Vec<ActivityRow>, sqlx::Error> {
    sqlx::query_as!(
        ActivityRow,
        r#"
        SELECT feed.at AS "at!", feed.kind AS "kind!", feed.sub AS "sub!",
               feed.actor AS "actor?", feed.target AS "target?", feed.detail AS "detail?",
               feed.amount_paisa AS "amount_paisa?", feed.ref_id AS "ref_id?",
               feed.username AS "username?"
        FROM (
            (SELECT a.created_at AS at, 'audit'::text AS kind, a.action AS sub,
                    COALESCE(ab.brand_name, ai.username::text, au.email::text,
                             CASE WHEN a.actor_id IS NULL AND a.meta->>'by' = 'owner'
                                  THEN 'Owner' END) AS actor,
                    CASE
                        WHEN a.target_type IS NULL THEN NULL
                        WHEN a.target_type = 'user'
                            THEN COALESCE(tb.brand_name, ti.username::text, tu.email::text,
                                          'user:' || a.target_id::text)
                        ELSE a.target_type || ':' || a.target_id::text
                    END AS target,
                    NULL::text AS detail, NULL::bigint AS amount_paisa,
                    a.target_id AS ref_id, NULL::text AS username
             FROM audit_log a
             LEFT JOIN users au ON au.id = a.actor_id
             LEFT JOIN brand_profiles ab ON ab.user_id = a.actor_id
             LEFT JOIN instagram_accounts ai ON ai.user_id = a.actor_id
             LEFT JOIN users tu ON a.target_type = 'user' AND tu.id = a.target_id
             LEFT JOIN brand_profiles tb ON a.target_type = 'user' AND tb.user_id = a.target_id
             LEFT JOIN instagram_accounts ti
                 ON a.target_type = 'user' AND ti.user_id = a.target_id
             WHERE ($1::text IS NULL OR $1 = 'audit')
               AND ($2::timestamptz IS NULL OR a.created_at < $2)
             ORDER BY a.created_at DESC
             LIMIT $3)
            UNION ALL
            (SELECT u.created_at, 'signup'::text, u.role,
                    NULL::text,
                    COALESCE(b.brand_name, i.username::text, c.display_name),
                    NULL::text, NULL::bigint, u.id, i.username::text
             FROM users u
             LEFT JOIN brand_profiles b ON b.user_id = u.id
             LEFT JOIN creator_profiles c ON c.user_id = u.id
             LEFT JOIN instagram_accounts i ON i.user_id = u.id
             WHERE ($1::text IS NULL OR $1 = 'signup')
               AND ($2::timestamptz IS NULL OR u.created_at < $2)
             ORDER BY u.created_at DESC
             LIMIT $3)
            UNION ALL
            (SELECT d.created_at, 'offer'::text, 'sent'::text,
                    COALESCE(b.brand_name, bu.email::text),
                    ci.username::text,
                    d.title, d.amount_paisa, d.id, ci.username::text
             FROM deals d
             JOIN users bu ON bu.id = d.brand_id
             LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
             LEFT JOIN instagram_accounts ci ON ci.user_id = d.creator_id
             WHERE ($1::text IS NULL OR $1 = 'offer')
               AND ($2::timestamptz IS NULL OR d.created_at < $2)
             ORDER BY d.created_at DESC
             LIMIT $3)
            UNION ALL
            (SELECT m.at, 'deal'::text, m.milestone,
                    COALESCE(b.brand_name, bu.email::text),
                    ci.username::text,
                    d.title, d.amount_paisa, d.id, ci.username::text
             FROM deals d
             CROSS JOIN LATERAL (VALUES
                 ('accepted'::text, d.accepted_at),
                 ('submitted'::text, d.submitted_at),
                 ('approved'::text, d.approved_at),
                 ('paid'::text, d.paid_marked_at),
                 ('completed'::text, d.completed_at),
                 ('disputed'::text, d.disputed_at),
                 (d.status, d.closed_at)
             ) AS m(milestone, at)
             JOIN users bu ON bu.id = d.brand_id
             LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
             LEFT JOIN instagram_accounts ci ON ci.user_id = d.creator_id
             WHERE m.at IS NOT NULL
               AND ($1::text IS NULL OR $1 = 'deal')
               AND ($2::timestamptz IS NULL OR m.at < $2)
             ORDER BY m.at DESC
             LIMIT $3)
            UNION ALL
            (SELECT o.paid_at, 'payment'::text, o.product,
                    COALESCE(b.brand_name, i.username::text, u.email::text),
                    NULL::text,
                    o.method, o.amount_paisa, o.id, i.username::text
             FROM orders o
             JOIN users u ON u.id = o.user_id
             LEFT JOIN brand_profiles b ON b.user_id = o.user_id
             LEFT JOIN instagram_accounts i ON i.user_id = o.user_id
             WHERE o.status = 'paid' AND o.paid_at IS NOT NULL
               AND ($1::text IS NULL OR $1 = 'payment')
               AND ($2::timestamptz IS NULL OR o.paid_at < $2)
             ORDER BY o.paid_at DESC
             LIMIT $3)
        ) feed
        ORDER BY feed.at DESC, feed.kind, feed.ref_id
        LIMIT $3
        "#,
        kind,
        before,
        limit,
    )
    .fetch_all(db)
    .await
}
