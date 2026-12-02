//! Account deletion (`DELETE /me`): the anonymizing writes. Every function runs inside
//! the caller's transaction (see `crate::accounts::delete_account`).

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// The user's deals in any of `statuses`, as either party.
pub async fn count_deals_in<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    statuses: &[String],
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!"
        FROM deals
        WHERE (brand_id = $1 OR creator_id = $1) AND status = ANY($2)
        "#,
        user_id,
        statuses,
    )
    .fetch_one(db)
    .await
}

/// Closes the brand's open campaigns. Returns how many were closed.
pub async fn close_open_campaigns<'e>(
    db: impl PgExecutor<'e>,
    brand_id: Uuid,
) -> Result<u64, sqlx::Error> {
    sqlx::query!(
        "UPDATE campaigns SET status = 'closed' WHERE brand_id = $1 AND status = 'open'",
        brand_id,
    )
    .execute(db)
    .await
    .map(|done| done.rows_affected())
}

/// Marks the account deleted and drops its credentials: no email, no password, so it
/// can never sign in again. Every session created before `revoked_at` is refused.
pub async fn anonymize_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    revoked_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET deleted_at = now(),
            email = NULL,
            email_verified_at = NULL,
            password_hash = NULL,
            sessions_valid_after = GREATEST(COALESCE(sessions_valid_after, $2), $2)
        WHERE id = $1 AND deleted_at IS NULL
        "#,
        id,
        revoked_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// The name counterparties see on a deleted creator's deals.
pub const DELETED_CREATOR_NAME: &str = "Deleted account";
/// The name counterparties see on a deleted brand's deals.
pub const DELETED_BRAND_NAME: &str = "Deleted brand";

/// Replaces the creator profile's personal parts. `onboarded_at`, niche and city stay
/// (deal history still renders); the bio, rates and the Instagram-derived scores go.
pub async fn anonymize_creator_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE creator_profiles
        SET display_name = $2,
            bio = NULL,
            rate_reel_paisa = NULL,
            rate_story_paisa = NULL,
            rate_post_paisa = NULL,
            paid_only = false,
            realness = NULL,
            realness_breakdown = NULL,
            engagement_rate = NULL
        WHERE user_id = $1
        "#,
        user_id,
        DELETED_CREATOR_NAME,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Replaces the brand profile's identifying parts (name, links, about, the verified
/// badge). City and industry stay.
pub async fn anonymize_brand_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE brand_profiles
        SET brand_name = $2,
            website = NULL,
            instagram_handle = NULL,
            about = NULL,
            verified_at = NULL
        WHERE user_id = $1
        "#,
        user_id,
        DELETED_BRAND_NAME,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Deletes the user's notifications. Returns how many.
pub async fn delete_notifications<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<u64, sqlx::Error> {
    sqlx::query!("DELETE FROM notifications WHERE user_id = $1", user_id)
        .execute(db)
        .await
        .map(|done| done.rows_affected())
}

/// Deletes the user's email verification and reset tokens.
pub async fn delete_email_tokens<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM email_tokens WHERE user_id = $1", user_id)
        .execute(db)
        .await
        .map(drop)
}
