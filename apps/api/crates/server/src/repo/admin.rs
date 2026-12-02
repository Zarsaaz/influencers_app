//! Admin reads and writes (SPEC §9 Admin): user, order, deal and audit lists across all
//! accounts, platform totals, and the account changes only admins make. Callers are
//! `AdminUser`s; nothing here is scoped to a session user.

use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

// ---------------------------------------------------------------- user summaries

/// Who someone is, for the parties shown in admin lists.
#[derive(Debug, Clone)]
pub struct UserRefRow {
    pub id: Uuid,
    pub role: String,
    pub status: String,
    pub email: Option<String>,
    pub username: Option<String>,
    /// Brand name, Instagram username or email.
    pub display: Option<String>,
    pub deleted_at: Option<OffsetDateTime>,
}

/// Summaries of `ids` (unknown ids are absent).
pub async fn user_refs<'e>(
    db: impl PgExecutor<'e>,
    ids: &[Uuid],
) -> Result<Vec<UserRefRow>, sqlx::Error> {
    sqlx::query_as!(
        UserRefRow,
        r#"
        SELECT u.id AS "id!", u.role AS "role!", u.status AS "status!",
               u.email::text AS "email?",
               i.username::text AS "username?",
               COALESCE(b.brand_name, i.username::text, u.email::text) AS "display?",
               u.deleted_at
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        WHERE u.id = ANY($1)
        "#,
        ids,
    )
    .fetch_all(db)
    .await
}

// ---------------------------------------------------------------- users

/// Which users `GET /admin/users` shows. `None` fields don't filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct UserFilter<'a> {
    pub id: Option<Uuid>,
    pub role: Option<&'a str>,
    pub status: Option<&'a str>,
    pub verified: Option<bool>,
    /// An `ILIKE` pattern (escaped with `\`).
    pub pattern: Option<&'a str>,
}

/// A user as admins see them in lists.
#[derive(Debug, Clone)]
pub struct AdminUserRow {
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
    pub sparks: Option<i32>,
}

/// Users matching `filter`, newest first. `q` matches the email, brand name, Instagram
/// username or creator display name.
pub async fn list_users<'e>(
    db: impl PgExecutor<'e>,
    filter: &UserFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminUserRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminUserRow,
        r#"
        SELECT u.id, u.role, u.email::text AS "email?", u.status, u.suspended_reason,
               u.email_verified_at, u.last_login_at, u.created_at, u.deleted_at,
               b.brand_name AS "brand_name?", b.verified_at AS "brand_verified_at?",
               i.username::text AS "username?", c.display_name AS "creator_display_name?",
               w.sparks AS "sparks?"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        LEFT JOIN wallets w ON w.user_id = u.id
        WHERE ($1::uuid IS NULL OR u.id = $1)
          AND ($2::text IS NULL OR u.role = $2)
          AND ($3::text IS NULL OR u.status = $3)
          AND ($4::bool IS NULL OR (b.verified_at IS NOT NULL) = $4)
          AND ($5::text IS NULL
               OR u.email::text ILIKE $5 ESCAPE '\'
               OR b.brand_name ILIKE $5 ESCAPE '\'
               OR i.username::text ILIKE $5 ESCAPE '\'
               OR c.display_name ILIKE $5 ESCAPE '\')
        ORDER BY u.created_at DESC, u.id DESC
        LIMIT $6 OFFSET $7
        "#,
        filter.id,
        filter.role,
        filter.status,
        filter.verified,
        filter.pattern,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_users<'e>(
    db: impl PgExecutor<'e>,
    filter: &UserFilter<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        LEFT JOIN instagram_accounts i ON i.user_id = u.id
        WHERE ($1::uuid IS NULL OR u.id = $1)
          AND ($2::text IS NULL OR u.role = $2)
          AND ($3::text IS NULL OR u.status = $3)
          AND ($4::bool IS NULL OR (b.verified_at IS NOT NULL) = $4)
          AND ($5::text IS NULL
               OR u.email::text ILIKE $5 ESCAPE '\'
               OR b.brand_name ILIKE $5 ESCAPE '\'
               OR i.username::text ILIKE $5 ESCAPE '\'
               OR c.display_name ILIKE $5 ESCAPE '\')
        "#,
        filter.id,
        filter.role,
        filter.status,
        filter.verified,
        filter.pattern,
    )
    .fetch_one(db)
    .await
}

/// The user `id` as admins see them.
pub async fn admin_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<AdminUserRow>, sqlx::Error> {
    let filter = UserFilter {
        id: Some(id),
        ..UserFilter::default()
    };
    Ok(list_users(db, &filter, 1, 0).await?.into_iter().next())
}

/// An account locked for an admin change.
#[derive(Debug, Clone)]
pub struct LockedUser {
    pub id: Uuid,
    pub role: String,
    pub status: String,
    pub deleted_at: Option<OffsetDateTime>,
}

pub async fn lock_user(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<LockedUser>, sqlx::Error> {
    sqlx::query_as!(
        LockedUser,
        "SELECT id, role, status, deleted_at FROM users WHERE id = $1 FOR UPDATE",
        id,
    )
    .fetch_optional(conn)
    .await
}

/// Suspends an active account with `reason`.
pub async fn suspend(conn: &mut PgConnection, id: Uuid, reason: &str) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users SET status = 'suspended', suspended_reason = $2
        WHERE id = $1 AND status = 'active'
        "#,
        id,
        reason,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Makes a suspended account active again (the reason is cleared).
pub async fn unsuspend(conn: &mut PgConnection, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users SET status = 'active', suspended_reason = NULL
        WHERE id = $1 AND status = 'suspended'
        "#,
        id,
    )
    .execute(conn)
    .await
    .map(drop)
}

/// A brand's verified badge, locked (`None` when `id` is not a live brand).
pub async fn lock_brand_badge(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<Option<OffsetDateTime>>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT b.verified_at
        FROM brand_profiles b
        JOIN users u ON u.id = b.user_id
        WHERE b.user_id = $1 AND u.role = 'brand' AND u.deleted_at IS NULL
        FOR UPDATE OF b
        "#,
        id,
    )
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|row| row.verified_at))
}

/// Removes the verified badge.
pub async fn clear_brand_badge(conn: &mut PgConnection, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE brand_profiles SET verified_at = NULL WHERE user_id = $1",
        id
    )
    .execute(conn)
    .await
    .map(drop)
}

/// A user's deals per group (as brand or creator).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserDealCounts {
    pub total: i64,
    pub offers: i64,
    pub active: i64,
    pub closed: i64,
    pub disputed: i64,
    pub completed: i64,
}

pub async fn user_deal_counts<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    active: &[String],
    closed: &[String],
) -> Result<UserDealCounts, sqlx::Error> {
    sqlx::query_as!(
        UserDealCounts,
        r#"
        SELECT count(*) AS "total!",
               count(*) FILTER (WHERE status = 'offered') AS "offers!",
               count(*) FILTER (WHERE status = ANY($2)) AS "active!",
               count(*) FILTER (WHERE status = ANY($3)) AS "closed!",
               count(*) FILTER (WHERE status = 'disputed') AS "disputed!",
               count(*) FILTER (WHERE status = 'completed') AS "completed!"
        FROM deals
        WHERE brand_id = $1 OR creator_id = $1
        "#,
        user_id,
        active,
        closed,
    )
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- orders

/// An order with its buyer's id.
#[derive(Debug, Clone)]
pub struct AdminOrderRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub product: String,
    pub amount_paisa: i64,
    pub method: String,
    pub provider: String,
    pub status: String,
    pub provider_txn_id: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub paid_at: Option<OffsetDateTime>,
}

/// Orders (optionally one status, one buyer), newest first.
pub async fn list_orders<'e>(
    db: impl PgExecutor<'e>,
    status: Option<&str>,
    user_id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminOrderRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminOrderRow,
        r#"
        SELECT id, user_id, product, amount_paisa, method, provider, status, provider_txn_id,
               failure_reason, created_at, paid_at
        FROM orders
        WHERE ($1::text IS NULL OR status = $1) AND ($2::uuid IS NULL OR user_id = $2)
        ORDER BY created_at DESC, id DESC
        LIMIT $3 OFFSET $4
        "#,
        status,
        user_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_orders<'e>(
    db: impl PgExecutor<'e>,
    status: Option<&str>,
    user_id: Option<Uuid>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM orders
        WHERE ($1::text IS NULL OR status = $1) AND ($2::uuid IS NULL OR user_id = $2)
        "#,
        status,
        user_id,
    )
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- deals

/// Which deals `GET /admin/deals` shows.
#[derive(Debug, Clone, Copy, Default)]
pub struct DealFilter<'a> {
    /// Empty: every status.
    pub statuses: &'a [String],
    /// An `ILIKE` pattern (escaped with `\`) for the title, brand name or creator
    /// username.
    pub pattern: Option<&'a str>,
    /// Deals where this user is the brand or the creator.
    pub user_id: Option<Uuid>,
}

/// A deal in the admin list.
#[derive(Debug, Clone)]
pub struct AdminDealRow {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub creator_id: Uuid,
    pub campaign_id: Option<Uuid>,
    pub title: String,
    pub status: String,
    pub compensation: String,
    pub amount_paisa: Option<i64>,
    pub deadline: Date,
    pub payment_due: Date,
    pub dispute_reason: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub disputed_at: Option<OffsetDateTime>,
    pub closed_at: Option<OffsetDateTime>,
}

/// Deals matching `filter`, most recently changed first.
pub async fn list_deals<'e>(
    db: impl PgExecutor<'e>,
    filter: &DealFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminDealRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminDealRow,
        r#"
        SELECT d.id, d.brand_id, d.creator_id, d.campaign_id, d.title, d.status, d.compensation,
               d.amount_paisa, d.deadline, d.payment_due, d.dispute_reason, d.created_at,
               d.updated_at, d.disputed_at, d.closed_at
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        WHERE (cardinality($1::text[]) = 0 OR d.status = ANY($1))
          AND ($2::text IS NULL
               OR d.title ILIKE $2 ESCAPE '\'
               OR b.brand_name ILIKE $2 ESCAPE '\'
               OR i.username::text ILIKE $2 ESCAPE '\')
          AND ($3::uuid IS NULL OR d.brand_id = $3 OR d.creator_id = $3)
        ORDER BY d.updated_at DESC, d.id DESC
        LIMIT $4 OFFSET $5
        "#,
        filter.statuses,
        filter.pattern,
        filter.user_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_deals<'e>(
    db: impl PgExecutor<'e>,
    filter: &DealFilter<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM deals d
        LEFT JOIN brand_profiles b ON b.user_id = d.brand_id
        LEFT JOIN instagram_accounts i ON i.user_id = d.creator_id
        WHERE (cardinality($1::text[]) = 0 OR d.status = ANY($1))
          AND ($2::text IS NULL
               OR d.title ILIKE $2 ESCAPE '\'
               OR b.brand_name ILIKE $2 ESCAPE '\'
               OR i.username::text ILIKE $2 ESCAPE '\')
          AND ($3::uuid IS NULL OR d.brand_id = $3 OR d.creator_id = $3)
        "#,
        filter.statuses,
        filter.pattern,
        filter.user_id,
    )
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- audit log

/// Which audit entries `GET /admin/audit` shows.
#[derive(Debug, Clone, Copy, Default)]
pub struct AuditFilter<'a> {
    pub actor_id: Option<Uuid>,
    /// An action (`report.create`) or a prefix of whole segments (`report`).
    pub action: Option<&'a str>,
    pub target_type: Option<&'a str>,
    pub target_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct AuditRow {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub meta: serde_json::Value,
    pub created_at: OffsetDateTime,
}

/// Audit entries matching `filter`, newest first.
pub async fn list_audit<'e>(
    db: impl PgExecutor<'e>,
    filter: &AuditFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<AuditRow>, sqlx::Error> {
    sqlx::query_as!(
        AuditRow,
        r#"
        SELECT id, actor_id, action, target_type, target_id, meta, created_at
        FROM audit_log
        WHERE ($1::uuid IS NULL OR actor_id = $1)
          AND ($2::text IS NULL OR action = $2 OR starts_with(action, $2 || '.'))
          AND ($3::text IS NULL OR target_type = $3)
          AND ($4::uuid IS NULL OR target_id = $4)
        ORDER BY created_at DESC, id DESC
        LIMIT $5 OFFSET $6
        "#,
        filter.actor_id,
        filter.action,
        filter.target_type,
        filter.target_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_audit<'e>(
    db: impl PgExecutor<'e>,
    filter: &AuditFilter<'_>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM audit_log
        WHERE ($1::uuid IS NULL OR actor_id = $1)
          AND ($2::text IS NULL OR action = $2 OR starts_with(action, $2 || '.'))
          AND ($3::text IS NULL OR target_type = $3)
          AND ($4::uuid IS NULL OR target_id = $4)
        "#,
        filter.actor_id,
        filter.action,
        filter.target_type,
        filter.target_id,
    )
    .fetch_one(db)
    .await
}

// ---------------------------------------------------------------- stats

/// Platform totals for `GET /admin/stats` (deleted accounts are not counted as users).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsRow {
    pub users_total: i64,
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    pub active: i64,
    pub suspended: i64,
    pub deleted: i64,
    pub new_users_7d: i64,
    pub new_users_30d: i64,
    pub verified_brands: i64,
    pub unverified_brands: i64,
    pub open_reports: i64,
    pub reports_total: i64,
    pub orders_paid_30d: i64,
    pub orders_pending: i64,
    pub revenue_paisa_30d: i64,
    pub revenue_paisa_all_time: i64,
    pub sparks_in_circulation: i64,
}

/// One round trip of cheap aggregates.
pub async fn stats<'e>(db: impl PgExecutor<'e>) -> Result<StatsRow, sqlx::Error> {
    sqlx::query_as!(
        StatsRow,
        r#"
        SELECT u.total AS "users_total!", u.creators AS "creators!", u.brands AS "brands!",
               u.admins AS "admins!", u.active AS "active!", u.suspended AS "suspended!",
               u.deleted AS "deleted!", u.new_7d AS "new_users_7d!",
               u.new_30d AS "new_users_30d!",
               b.verified AS "verified_brands!", b.unverified AS "unverified_brands!",
               r.open AS "open_reports!", r.total AS "reports_total!",
               o.paid_30d AS "orders_paid_30d!", o.pending AS "orders_pending!",
               o.revenue_30d AS "revenue_paisa_30d!", o.revenue_all AS "revenue_paisa_all_time!",
               w.sparks AS "sparks_in_circulation!"
        FROM (
            SELECT count(*) FILTER (WHERE deleted_at IS NULL) AS total,
                   count(*) FILTER (WHERE deleted_at IS NULL AND role = 'creator') AS creators,
                   count(*) FILTER (WHERE deleted_at IS NULL AND role = 'brand') AS brands,
                   count(*) FILTER (WHERE deleted_at IS NULL AND role = 'admin') AS admins,
                   count(*) FILTER (WHERE deleted_at IS NULL AND status = 'active') AS active,
                   count(*) FILTER (WHERE deleted_at IS NULL AND status = 'suspended')
                       AS suspended,
                   count(*) FILTER (WHERE deleted_at IS NOT NULL) AS deleted,
                   count(*) FILTER (
                       WHERE deleted_at IS NULL AND created_at >= now() - interval '7 days'
                   ) AS new_7d,
                   count(*) FILTER (
                       WHERE deleted_at IS NULL AND created_at >= now() - interval '30 days'
                   ) AS new_30d
            FROM users
        ) u
        CROSS JOIN (
            SELECT count(*) FILTER (WHERE bp.verified_at IS NOT NULL) AS verified,
                   count(*) FILTER (WHERE bp.verified_at IS NULL) AS unverified
            FROM brand_profiles bp
            JOIN users bu ON bu.id = bp.user_id
            WHERE bu.deleted_at IS NULL
        ) b
        CROSS JOIN (
            SELECT count(*) FILTER (WHERE status = 'open') AS open, count(*) AS total
            FROM reports
        ) r
        CROSS JOIN (
            SELECT count(*) FILTER (
                       WHERE status = 'paid' AND paid_at >= now() - interval '30 days'
                   ) AS paid_30d,
                   count(*) FILTER (WHERE status = 'pending') AS pending,
                   COALESCE(sum(amount_paisa) FILTER (
                       WHERE status = 'paid' AND paid_at >= now() - interval '30 days'
                   ), 0)::bigint AS revenue_30d,
                   COALESCE(sum(amount_paisa) FILTER (WHERE status = 'paid'), 0)::bigint
                       AS revenue_all
            FROM orders
        ) o
        CROSS JOIN (SELECT COALESCE(sum(sparks), 0)::bigint AS sparks FROM wallets) w
        "#,
    )
    .fetch_one(db)
    .await
}

/// `(status, count)` for every deal status in use.
pub async fn deals_by_status<'e>(
    db: impl PgExecutor<'e>,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    let rows = sqlx::query!(r#"SELECT status, count(*) AS "count!" FROM deals GROUP BY status"#)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.status, row.count))
        .collect())
}
