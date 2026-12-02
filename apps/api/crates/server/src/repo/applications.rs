//! `applications` (SPEC §3, §9): a creator's pitch for a campaign, once per campaign.
//! Creators read their own (`creator_id = $me`); brands read and change the ones on
//! their campaigns (`campaigns.brand_id = $me`).

use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// The campaign a creator applies to, locked against a concurrent close (`FOR SHARE`).
#[derive(Debug, Clone)]
pub struct ApplyTarget {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub title: String,
    pub status: String,
    pub deadline: Date,
}

/// The campaign if it exists and its brand is active (`FOR SHARE`, so closing it waits
/// for this application and vice versa).
pub async fn lock_campaign_for_apply(
    conn: &mut PgConnection,
    campaign_id: Uuid,
) -> Result<Option<ApplyTarget>, sqlx::Error> {
    sqlx::query_as!(
        ApplyTarget,
        r#"
        SELECT c.id, c.brand_id, c.title, c.status, c.deadline
        FROM campaigns c
        JOIN users u ON u.id = c.brand_id
        WHERE c.id = $1 AND u.status = 'active' AND u.deleted_at IS NULL
        FOR SHARE OF c
        "#,
        campaign_id,
    )
    .fetch_optional(conn)
    .await
}

/// Serializes one creator's applications for this transaction, so two at once can't
/// both pass the monthly quota check.
pub async fn lock_creator(conn: &mut PgConnection, creator_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtextextended('applications:' || $1::text, 0))",
        creator_id.to_string(),
    )
    .execute(conn)
    .await
    .map(drop)
}

/// Whether the creator already applied to the campaign.
pub async fn exists<'e>(
    db: impl PgExecutor<'e>,
    campaign_id: Uuid,
    creator_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM applications WHERE campaign_id = $1 AND creator_id = $2
        ) AS "exists!"
        "#,
        campaign_id,
        creator_id,
    )
    .fetch_one(db)
    .await
}

/// Applications the creator sent in `[from, until)` (the monthly quota window).
pub async fn count_created_between<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
    from: OffsetDateTime,
    until: OffsetDateTime,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM applications
        WHERE creator_id = $1 AND created_at >= $2 AND created_at < $3
        "#,
        creator_id,
        from,
        until,
    )
    .fetch_one(db)
    .await
}

/// Inserts a `pending` application; `false` (nothing inserted) if the creator already
/// applied to this campaign.
pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    campaign_id: Uuid,
    creator_id: Uuid,
    pitch: &str,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO applications (id, campaign_id, creator_id, pitch, status)
        VALUES ($1, $2, $3, $4, 'pending')
        ON CONFLICT ON CONSTRAINT applications_campaign_id_creator_id_key DO NOTHING
        RETURNING id
        "#,
        id,
        campaign_id,
        creator_id,
        pitch,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}

/// An application on one of the caller's campaigns.
#[derive(Debug, Clone)]
pub struct OwnedApplication {
    pub id: Uuid,
    pub campaign_id: Uuid,
    pub campaign_title: String,
    pub creator_id: Uuid,
    /// `None` only if the creator's Instagram account is gone.
    pub creator_username: Option<String>,
    pub status: String,
}

/// The application if it is on one of `brand_id`'s campaigns (no lock).
pub async fn find_for_owner<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    brand_id: Uuid,
) -> Result<Option<OwnedApplication>, sqlx::Error> {
    sqlx::query_as!(
        OwnedApplication,
        r#"
        SELECT a.id, a.campaign_id, c.title AS campaign_title, a.creator_id,
               i.username::text AS "creator_username?", a.status
        FROM applications a
        JOIN campaigns c ON c.id = a.campaign_id
        LEFT JOIN instagram_accounts i ON i.user_id = a.creator_id
        WHERE a.id = $1 AND c.brand_id = $2
        "#,
        id,
        brand_id,
    )
    .fetch_optional(db)
    .await
}

/// [`find_for_owner`] with the application row locked (`FOR UPDATE`).
pub async fn lock_for_owner(
    conn: &mut PgConnection,
    id: Uuid,
    brand_id: Uuid,
) -> Result<Option<OwnedApplication>, sqlx::Error> {
    sqlx::query_as!(
        OwnedApplication,
        r#"
        SELECT a.id, a.campaign_id, c.title AS campaign_title, a.creator_id,
               i.username::text AS "creator_username?", a.status
        FROM applications a
        JOIN campaigns c ON c.id = a.campaign_id
        LEFT JOIN instagram_accounts i ON i.user_id = a.creator_id
        WHERE a.id = $1 AND c.brand_id = $2
        FOR UPDATE OF a
        "#,
        id,
        brand_id,
    )
    .fetch_optional(conn)
    .await
}

/// Moves the application to `status` (and links the offer made from it).
pub async fn set_status<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    status: &str,
    deal_id: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE applications SET status = $2, deal_id = COALESCE($3, deal_id) WHERE id = $1",
        id,
        status,
        deal_id,
    )
    .execute(db)
    .await
    .map(drop)
}

/// An application with the applicant's card details (what the brand reviews).
#[derive(Debug, Clone)]
pub struct ApplicationRow {
    pub id: Uuid,
    pub campaign_id: Uuid,
    pub creator_id: Uuid,
    pub pitch: String,
    pub status: String,
    pub deal_id: Option<Uuid>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub username: Option<String>,
    pub display_name: Option<String>,
    pub profile_picture_url: Option<String>,
    pub followers_count: Option<i32>,
    pub engagement_rate: Option<f64>,
    pub realness: Option<i16>,
    pub niche: Option<String>,
    pub city: Option<String>,
    pub paid_only: Option<bool>,
    pub rate_reel_paisa: Option<i64>,
    pub rate_story_paisa: Option<i64>,
    pub rate_post_paisa: Option<i64>,
    /// Reviews the creator received and the sum of their stars.
    pub rating_count: i64,
    pub rating_sum: i64,
}

/// One application with its applicant (callers checked access).
pub async fn find_view<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<ApplicationRow>, sqlx::Error> {
    sqlx::query_as!(
        ApplicationRow,
        r#"
        SELECT a.id, a.campaign_id, a.creator_id, a.pitch, a.status, a.deal_id,
               a.created_at, a.updated_at,
               i.username::text AS "username?",
               p.display_name AS "display_name?",
               i.profile_picture_url AS "profile_picture_url?",
               i.followers_count AS "followers_count?",
               p.engagement_rate::float8 AS "engagement_rate?",
               p.realness AS "realness?",
               p.niche AS "niche?",
               p.city AS "city?",
               p.paid_only AS "paid_only?",
               p.rate_reel_paisa AS "rate_reel_paisa?",
               p.rate_story_paisa AS "rate_story_paisa?",
               p.rate_post_paisa AS "rate_post_paisa?",
               r.n AS "rating_count!",
               r.total AS "rating_sum!"
        FROM applications a
        LEFT JOIN instagram_accounts i ON i.user_id = a.creator_id
        LEFT JOIN creator_profiles p ON p.user_id = a.creator_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = a.creator_id
        ) r
        WHERE a.id = $1
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// One page of a campaign's applications (only `statuses`, empty = all), newest first.
pub async fn list_for_campaign<'e>(
    db: impl PgExecutor<'e>,
    campaign_id: Uuid,
    statuses: &[String],
    limit: i64,
    offset: i64,
) -> Result<Vec<ApplicationRow>, sqlx::Error> {
    sqlx::query_as!(
        ApplicationRow,
        r#"
        SELECT a.id, a.campaign_id, a.creator_id, a.pitch, a.status, a.deal_id,
               a.created_at, a.updated_at,
               i.username::text AS "username?",
               p.display_name AS "display_name?",
               i.profile_picture_url AS "profile_picture_url?",
               i.followers_count AS "followers_count?",
               p.engagement_rate::float8 AS "engagement_rate?",
               p.realness AS "realness?",
               p.niche AS "niche?",
               p.city AS "city?",
               p.paid_only AS "paid_only?",
               p.rate_reel_paisa AS "rate_reel_paisa?",
               p.rate_story_paisa AS "rate_story_paisa?",
               p.rate_post_paisa AS "rate_post_paisa?",
               r.n AS "rating_count!",
               r.total AS "rating_sum!"
        FROM applications a
        LEFT JOIN instagram_accounts i ON i.user_id = a.creator_id
        LEFT JOIN creator_profiles p ON p.user_id = a.creator_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = a.creator_id
        ) r
        WHERE a.campaign_id = $1
          AND (cardinality($2::text[]) = 0 OR a.status = ANY($2))
        ORDER BY a.created_at DESC, a.id DESC
        LIMIT $3 OFFSET $4
        "#,
        campaign_id,
        statuses,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_for_campaign<'e>(
    db: impl PgExecutor<'e>,
    campaign_id: Uuid,
    statuses: &[String],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM applications
        WHERE campaign_id = $1 AND (cardinality($2::text[]) = 0 OR status = ANY($2))
        "#,
        campaign_id,
        statuses,
    )
    .fetch_one(db)
    .await
}

/// One of the creator's applications with its campaign (`GET /me/applications`).
#[derive(Debug, Clone)]
pub struct MyApplicationRow {
    pub id: Uuid,
    pub status: String,
    pub pitch: String,
    pub created_at: OffsetDateTime,
    pub deal_id: Option<Uuid>,
    pub campaign_id: Uuid,
    pub campaign_title: String,
    pub campaign_niche: String,
    pub campaign_city: Option<String>,
    pub campaign_compensation: String,
    pub campaign_budget_per_creator_paisa: Option<i64>,
    pub campaign_deadline: Date,
    pub campaign_status: String,
    pub brand_id: Uuid,
    pub brand_name: String,
    pub brand_verified_at: Option<OffsetDateTime>,
}

/// One page of the creator's applications, newest first.
pub async fn list_for_creator<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
    limit: i64,
    offset: i64,
) -> Result<Vec<MyApplicationRow>, sqlx::Error> {
    sqlx::query_as!(
        MyApplicationRow,
        r#"
        SELECT a.id, a.status, a.pitch, a.created_at, a.deal_id,
               c.id AS campaign_id, c.title AS campaign_title, c.niche AS campaign_niche,
               c.city AS campaign_city, c.compensation AS campaign_compensation,
               c.budget_per_creator_paisa AS campaign_budget_per_creator_paisa,
               c.deadline AS campaign_deadline, c.status AS campaign_status,
               c.brand_id, b.brand_name AS "brand_name!",
               b.verified_at AS "brand_verified_at?"
        FROM applications a
        JOIN campaigns c ON c.id = a.campaign_id
        JOIN brand_profiles b ON b.user_id = c.brand_id
        WHERE a.creator_id = $1
        ORDER BY a.created_at DESC, a.id DESC
        LIMIT $2 OFFSET $3
        "#,
        creator_id,
        limit,
        offset,
    )
    .fetch_all(db)
    .await
}

pub async fn count_for_creator<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM applications WHERE creator_id = $1"#,
        creator_id,
    )
    .fetch_one(db)
    .await
}
