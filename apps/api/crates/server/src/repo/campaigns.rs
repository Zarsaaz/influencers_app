//! `campaigns` (SPEC §3, §9). Brands read and change only their own campaigns
//! (`brand_id = $me`); creators see open campaigns of active brands, and the ones they
//! applied to.

use domain::campaign::{CampaignFilter, CampaignStatus};
use domain::text::like_contains_pattern;
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A new campaign (status `open`).
#[derive(Debug, Clone)]
pub struct NewCampaign<'a> {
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
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    campaign: &NewCampaign<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO campaigns (id, brand_id, title, description, niche, city, compensation,
                               budget_per_creator_paisa, deliverables, deadline, status,
                               product_details)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'open', $11)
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
        campaign.product_details,
    )
    .execute(db)
    .await
    .map(drop)
}

/// A campaign's stored content and status (what `PATCH` starts from).
#[derive(Debug, Clone)]
pub struct CampaignState {
    pub id: Uuid,
    pub title: String,
    pub description: String,
    pub niche: String,
    pub city: Option<String>,
    pub compensation: String,
    pub budget_per_creator_paisa: Option<i64>,
    pub product_details: Option<String>,
    pub deliverables: serde_json::Value,
    pub deadline: Date,
    pub status: String,
}

/// Locks the campaign (`FOR UPDATE`) if `brand_id` owns it.
pub async fn lock_for_owner(
    conn: &mut PgConnection,
    id: Uuid,
    brand_id: Uuid,
) -> Result<Option<CampaignState>, sqlx::Error> {
    sqlx::query_as!(
        CampaignState,
        r#"
        SELECT id, title, description, niche, city, compensation, budget_per_creator_paisa,
               product_details, deliverables, deadline, status
        FROM campaigns
        WHERE id = $1 AND brand_id = $2
        FOR UPDATE
        "#,
        id,
        brand_id,
    )
    .fetch_optional(conn)
    .await
}

/// The new content and status of a campaign.
#[derive(Debug, Clone)]
pub struct CampaignUpdate<'a> {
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
}

pub async fn update<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    campaign: &CampaignUpdate<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE campaigns SET
            title = $2, description = $3, niche = $4, city = $5, compensation = $6,
            budget_per_creator_paisa = $7, deliverables = $8, deadline = $9, status = $10,
            product_details = $11
        WHERE id = $1
        "#,
        id,
        campaign.title,
        campaign.description,
        campaign.niche,
        campaign.city,
        campaign.compensation,
        campaign.budget_per_creator_paisa,
        campaign.deliverables,
        campaign.deadline,
        campaign.status,
        campaign.product_details,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Whether `brand_id` owns the campaign.
pub async fn is_owner<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    brand_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM campaigns WHERE id = $1 AND brand_id = $2) AS "owned!""#,
        id,
        brand_id,
    )
    .fetch_one(db)
    .await
}

/// A campaign as the API shows it, with its brand, the owner's applicant counts and the
/// viewing creator's application (each only filled where it applies).
#[derive(Debug, Clone)]
pub struct CampaignRow {
    pub id: Uuid,
    pub brand_id: Uuid,
    pub title: String,
    pub description: String,
    pub niche: String,
    pub city: Option<String>,
    pub compensation: String,
    pub budget_per_creator_paisa: Option<i64>,
    pub product_details: Option<String>,
    pub deliverables: serde_json::Value,
    pub deadline: Date,
    pub status: String,
    pub created_at: OffsetDateTime,
    pub brand_name: String,
    pub brand_verified_at: Option<OffsetDateTime>,
    /// Reviews the brand received and the sum of their stars.
    pub brand_rating_count: i64,
    pub brand_rating_sum: i64,
    pub pending_count: i64,
    pub shortlisted_count: i64,
    pub rejected_count: i64,
    pub converted_count: i64,
    pub my_application_id: Option<Uuid>,
    pub my_application_status: Option<String>,
    pub my_application_pitch: Option<String>,
    pub my_application_created_at: Option<OffsetDateTime>,
    pub my_application_deal_id: Option<Uuid>,
}

/// The campaign if `viewer_id` may see it: its brand, or (`viewer_is_creator`) a
/// creator while it takes applications on `today` or once they applied. The brand must
/// be active for creators.
pub async fn find_view<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    viewer_id: Uuid,
    viewer_is_creator: bool,
    today: Date,
) -> Result<Option<CampaignRow>, sqlx::Error> {
    sqlx::query_as!(
        CampaignRow,
        r#"
        SELECT c.id, c.brand_id, c.title, c.description, c.niche, c.city, c.compensation,
               c.budget_per_creator_paisa, c.product_details, c.deliverables, c.deadline,
               c.status, c.created_at,
               b.brand_name AS "brand_name!",
               b.verified_at AS "brand_verified_at?",
               r.n AS "brand_rating_count!",
               r.total AS "brand_rating_sum!",
               n.pending AS "pending_count!",
               n.shortlisted AS "shortlisted_count!",
               n.rejected AS "rejected_count!",
               n.converted AS "converted_count!",
               a.id AS "my_application_id?",
               a.status AS "my_application_status?",
               a.pitch AS "my_application_pitch?",
               a.created_at AS "my_application_created_at?",
               a.deal_id AS "my_application_deal_id?"
        FROM campaigns c
        JOIN users u ON u.id = c.brand_id
        JOIN brand_profiles b ON b.user_id = c.brand_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = c.brand_id
        ) r
        CROSS JOIN LATERAL (
            SELECT count(*) FILTER (WHERE status = 'pending') AS pending,
                   count(*) FILTER (WHERE status = 'shortlisted') AS shortlisted,
                   count(*) FILTER (WHERE status = 'rejected') AS rejected,
                   count(*) FILTER (WHERE status = 'converted') AS converted
            FROM applications WHERE campaign_id = c.id
        ) n
        LEFT JOIN applications a ON a.campaign_id = c.id AND a.creator_id = $2
        WHERE c.id = $1
          AND (
              c.brand_id = $2
              OR ($3::bool
                  AND u.status = 'active' AND u.deleted_at IS NULL
                  AND ((c.status = 'open' AND c.deadline >= $4) OR a.id IS NOT NULL))
          )
        "#,
        id,
        viewer_id,
        viewer_is_creator,
        today,
    )
    .fetch_optional(db)
    .await
}

/// One page of the campaigns creators can apply to on `today` (open, deadline not
/// passed, active brand) matching `filter`, with `creator_id`'s application. A `city`
/// filter also matches campaigns for any city.
pub async fn list_open<'e>(
    db: impl PgExecutor<'e>,
    creator_id: Uuid,
    today: Date,
    filter: &CampaignFilter,
) -> Result<Vec<CampaignRow>, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_as!(
        CampaignRow,
        r#"
        SELECT c.id, c.brand_id, c.title, c.description, c.niche, c.city, c.compensation,
               c.budget_per_creator_paisa, c.product_details, c.deliverables, c.deadline,
               c.status, c.created_at,
               b.brand_name AS "brand_name!",
               b.verified_at AS "brand_verified_at?",
               r.n AS "brand_rating_count!",
               r.total AS "brand_rating_sum!",
               0::int8 AS "pending_count!",
               0::int8 AS "shortlisted_count!",
               0::int8 AS "rejected_count!",
               0::int8 AS "converted_count!",
               a.id AS "my_application_id?",
               a.status AS "my_application_status?",
               a.pitch AS "my_application_pitch?",
               a.created_at AS "my_application_created_at?",
               a.deal_id AS "my_application_deal_id?"
        FROM campaigns c
        JOIN users u ON u.id = c.brand_id
        JOIN brand_profiles b ON b.user_id = c.brand_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = c.brand_id
        ) r
        LEFT JOIN applications a ON a.campaign_id = c.id AND a.creator_id = $1
        WHERE c.status = 'open' AND c.deadline >= $2
          AND u.status = 'active' AND u.deleted_at IS NULL
          AND ($3::text IS NULL OR c.niche = $3)
          AND ($4::text IS NULL OR c.city = $4 OR c.city IS NULL)
          AND ($5::text IS NULL
               OR c.title ILIKE $5 ESCAPE '\'
               OR c.description ILIKE $5 ESCAPE '\'
               OR b.brand_name ILIKE $5 ESCAPE '\')
        ORDER BY
            CASE WHEN $6::text = 'deadline' THEN c.deadline END ASC NULLS LAST,
            c.created_at DESC,
            c.id DESC
        LIMIT $7 OFFSET $8
        "#,
        creator_id,
        today,
        filter.niche,
        filter.city,
        q,
        filter.sort.as_str(),
        filter.page.limit(),
        filter.page.offset(),
    )
    .fetch_all(db)
    .await
}

/// How many campaigns [`list_open`] finds (ignoring paging).
pub async fn count_open<'e>(
    db: impl PgExecutor<'e>,
    today: Date,
    filter: &CampaignFilter,
) -> Result<i64, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "total!"
        FROM campaigns c
        JOIN users u ON u.id = c.brand_id
        JOIN brand_profiles b ON b.user_id = c.brand_id
        WHERE c.status = 'open' AND c.deadline >= $1
          AND u.status = 'active' AND u.deleted_at IS NULL
          AND ($2::text IS NULL OR c.niche = $2)
          AND ($3::text IS NULL OR c.city = $3 OR c.city IS NULL)
          AND ($4::text IS NULL
               OR c.title ILIKE $4 ESCAPE '\'
               OR c.description ILIKE $4 ESCAPE '\'
               OR b.brand_name ILIKE $4 ESCAPE '\')
        "#,
        today,
        filter.niche,
        filter.city,
        q,
    )
    .fetch_one(db)
    .await
}

/// One page of `brand_id`'s own campaigns (any status unless `filter.status`) with
/// their applicant counts.
pub async fn list_for_brand<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
    filter: &CampaignFilter,
) -> Result<Vec<CampaignRow>, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_as!(
        CampaignRow,
        r#"
        SELECT c.id, c.brand_id, c.title, c.description, c.niche, c.city, c.compensation,
               c.budget_per_creator_paisa, c.product_details, c.deliverables, c.deadline,
               c.status, c.created_at,
               b.brand_name AS "brand_name!",
               b.verified_at AS "brand_verified_at?",
               r.n AS "brand_rating_count!",
               r.total AS "brand_rating_sum!",
               n.pending AS "pending_count!",
               n.shortlisted AS "shortlisted_count!",
               n.rejected AS "rejected_count!",
               n.converted AS "converted_count!",
               NULL::uuid AS "my_application_id?",
               NULL::text AS "my_application_status?",
               NULL::text AS "my_application_pitch?",
               NULL::timestamptz AS "my_application_created_at?",
               NULL::uuid AS "my_application_deal_id?"
        FROM campaigns c
        JOIN brand_profiles b ON b.user_id = c.brand_id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = c.brand_id
        ) r
        CROSS JOIN LATERAL (
            SELECT count(*) FILTER (WHERE status = 'pending') AS pending,
                   count(*) FILTER (WHERE status = 'shortlisted') AS shortlisted,
                   count(*) FILTER (WHERE status = 'rejected') AS rejected,
                   count(*) FILTER (WHERE status = 'converted') AS converted
            FROM applications WHERE campaign_id = c.id
        ) n
        WHERE c.brand_id = $1
          AND ($2::text IS NULL OR c.status = $2)
          AND ($3::text IS NULL OR c.niche = $3)
          AND ($4::text IS NULL OR c.city = $4 OR c.city IS NULL)
          AND ($5::text IS NULL
               OR c.title ILIKE $5 ESCAPE '\'
               OR c.description ILIKE $5 ESCAPE '\')
        ORDER BY
            CASE WHEN $6::text = 'deadline' THEN c.deadline END ASC NULLS LAST,
            c.created_at DESC,
            c.id DESC
        LIMIT $7 OFFSET $8
        "#,
        brand_id,
        filter.status.map(CampaignStatus::as_str),
        filter.niche,
        filter.city,
        q,
        filter.sort.as_str(),
        filter.page.limit(),
        filter.page.offset(),
    )
    .fetch_all(db)
    .await
}

/// How many campaigns [`list_for_brand`] finds (ignoring paging).
pub async fn count_for_brand<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
    filter: &CampaignFilter,
) -> Result<i64, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "total!"
        FROM campaigns c
        WHERE c.brand_id = $1
          AND ($2::text IS NULL OR c.status = $2)
          AND ($3::text IS NULL OR c.niche = $3)
          AND ($4::text IS NULL OR c.city = $4 OR c.city IS NULL)
          AND ($5::text IS NULL
               OR c.title ILIKE $5 ESCAPE '\'
               OR c.description ILIKE $5 ESCAPE '\')
        "#,
        brand_id,
        filter.status.map(CampaignStatus::as_str),
        filter.niche,
        filter.city,
        q,
    )
    .fetch_one(db)
    .await
}
