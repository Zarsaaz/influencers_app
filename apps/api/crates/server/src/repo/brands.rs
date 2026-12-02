//! Brand profiles: editing (`PATCH /me/brand-profile`), the admin verified badge and
//! the profile signed-in users see (`GET /brands/{id}`).

use domain::brand::BrandProfileFields;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// The editable fields, locked for this transaction.
pub async fn editable_profile_for_update<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<BrandProfileFields>, sqlx::Error> {
    sqlx::query_as!(
        BrandProfileFields,
        r#"
        SELECT brand_name, website, instagram_handle, city, industry, about
        FROM brand_profiles
        WHERE user_id = $1
        FOR UPDATE
        "#,
        user_id,
    )
    .fetch_optional(db)
    .await
}

pub async fn update_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    fields: &BrandProfileFields,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE brand_profiles SET
            brand_name = $2, website = $3, instagram_handle = $4, city = $5,
            industry = $6, about = $7
        WHERE user_id = $1
        "#,
        user_id,
        fields.brand_name,
        fields.website,
        fields.instagram_handle,
        fields.city,
        fields.industry,
        fields.about,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Sets the verified badge (keeps the first verification time).
pub async fn mark_verified<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE brand_profiles SET verified_at = COALESCE(verified_at, now()) WHERE user_id = $1",
        user_id,
    )
    .execute(db)
    .await
    .map(drop)
}

/// An active brand as signed-in creators and brands see it, with its track record.
#[derive(Debug, Clone)]
pub struct PublicBrandRow {
    pub id: Uuid,
    pub brand_name: String,
    pub verified_at: Option<OffsetDateTime>,
    pub city: Option<String>,
    pub industry: Option<String>,
    pub website: Option<String>,
    pub instagram_handle: Option<String>,
    pub about: Option<String>,
    pub member_since: OffsetDateTime,
    pub completed_deals: i64,
    pub rating_count: i64,
    pub rating_sum: i64,
}

/// The brand `id` if it is an active (not suspended, not deleted) brand.
pub async fn public_brand<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<PublicBrandRow>, sqlx::Error> {
    sqlx::query_as!(
        PublicBrandRow,
        r#"
        SELECT u.id, b.brand_name, b.verified_at, b.city, b.industry, b.website,
               b.instagram_handle, b.about, u.created_at AS member_since,
               (SELECT count(*) FROM deals d
                WHERE d.brand_id = u.id AND d.status = 'completed') AS "completed_deals!",
               r.n AS "rating_count!",
               r.total AS "rating_sum!"
        FROM users u
        JOIN brand_profiles b ON b.user_id = u.id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = u.id
        ) r
        WHERE u.id = $1 AND u.role = 'brand' AND u.status = 'active' AND u.deleted_at IS NULL
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}
