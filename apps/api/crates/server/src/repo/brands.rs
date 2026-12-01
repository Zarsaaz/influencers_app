//! Brand profiles: editing (`PATCH /me/brand-profile`) and the admin verified badge.

use domain::brand::BrandProfileFields;
use sqlx::PgExecutor;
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
