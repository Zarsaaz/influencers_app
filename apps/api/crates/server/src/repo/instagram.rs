//! Instagram data: `instagram_accounts`, `ig_media` and `ig_snapshots`, plus the rows
//! created with a creator account. Usernames are `citext` (bound as `$n::text::citext`).

use integrations::{InstagramMedia, InstagramProfile};
use sqlx::{PgConnection, PgExecutor};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// A count from Instagram as a Postgres `integer` (clamped).
pub fn count(n: u64) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The user an Instagram account already belongs to.
#[derive(Debug, Clone)]
pub struct LinkedAccount {
    pub user_id: Uuid,
    pub role: String,
    pub status: String,
    pub deleted_at: Option<OffsetDateTime>,
}

pub async fn linked_account<'e>(
    db: impl PgExecutor<'e>,
    ig_user_id: &str,
) -> Result<Option<LinkedAccount>, sqlx::Error> {
    sqlx::query_as!(
        LinkedAccount,
        r#"
        SELECT u.id AS user_id, u.role, u.status, u.deleted_at
        FROM instagram_accounts i
        JOIN users u ON u.id = i.user_id
        WHERE i.ig_user_id = $1
        FOR UPDATE OF i
        "#,
        ig_user_id,
    )
    .fetch_optional(db)
    .await
}

/// Inserts a creator user (no email, no password).
pub async fn insert_creator_user<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO users (id, role, last_login_at) VALUES ($1, 'creator', now())",
        id
    )
    .execute(db)
    .await
    .map(drop)
}

pub async fn insert_creator_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    display_name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO creator_profiles (user_id, display_name) VALUES ($1, $2)",
        user_id,
        display_name,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Removes the Instagram data of an anonymized account, so the Instagram account can
/// start over as a new creator.
pub async fn detach_account<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        WITH media AS (DELETE FROM ig_media WHERE user_id = $1),
             snapshots AS (DELETE FROM ig_snapshots WHERE user_id = $1)
        DELETE FROM instagram_accounts WHERE user_id = $1
        "#,
        user_id
    )
    .execute(db)
    .await
    .map(drop)
}

/// If another Instagram account still holds `username` here (it was renamed on
/// Instagram and the name reused), park it under a placeholder until its next sync.
pub async fn release_username<'e>(
    db: impl PgExecutor<'e>,
    username: &str,
    ig_user_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE instagram_accounts
        SET username = left('_' || regexp_replace(ig_user_id, '[^A-Za-z0-9]', '', 'g'), 30)::citext
        WHERE username = $1::text::citext AND ig_user_id <> $2
        "#,
        username,
        ig_user_id,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Creates or replaces the user's Instagram account, including the encrypted token.
pub async fn upsert_account<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    profile: &InstagramProfile,
    access_token_enc: &[u8],
    token_expires_at: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO instagram_accounts (
            user_id, ig_user_id, username, name, account_type, profile_picture_url, biography,
            followers_count, follows_count, media_count, access_token_enc, token_expires_at
        )
        VALUES ($1, $2, $3::text::citext, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        ON CONFLICT (user_id) DO UPDATE SET
            ig_user_id = EXCLUDED.ig_user_id,
            username = EXCLUDED.username,
            name = EXCLUDED.name,
            account_type = EXCLUDED.account_type,
            profile_picture_url = EXCLUDED.profile_picture_url,
            biography = EXCLUDED.biography,
            followers_count = EXCLUDED.followers_count,
            follows_count = EXCLUDED.follows_count,
            media_count = EXCLUDED.media_count,
            access_token_enc = EXCLUDED.access_token_enc,
            token_expires_at = EXCLUDED.token_expires_at
        "#,
        user_id,
        profile.user_id,
        profile.username,
        profile.name,
        profile.account_type.as_str(),
        profile.profile_picture_url,
        profile.biography,
        count(profile.followers_count),
        count(profile.follows_count),
        count(profile.media_count),
        access_token_enc,
        token_expires_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Updates the public profile fields from a sync (the token is untouched).
pub async fn update_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    profile: &InstagramProfile,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE instagram_accounts SET
            username = $2::text::citext,
            name = $3,
            account_type = $4,
            profile_picture_url = $5,
            biography = $6,
            followers_count = $7,
            follows_count = $8,
            media_count = $9
        WHERE user_id = $1
        "#,
        user_id,
        profile.username,
        profile.name,
        profile.account_type.as_str(),
        profile.profile_picture_url,
        profile.biography,
        count(profile.followers_count),
        count(profile.follows_count),
        count(profile.media_count),
    )
    .execute(db)
    .await
    .map(drop)
}

pub async fn set_token<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    access_token_enc: &[u8],
    token_expires_at: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE instagram_accounts SET access_token_enc = $2, token_expires_at = $3 WHERE user_id = $1",
        user_id,
        access_token_enc,
        token_expires_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Marks a sync as done now, with the error to show (or `None` on full success).
pub async fn finish_sync<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    sync_error: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE instagram_accounts SET last_synced_at = now(), sync_error = $2 WHERE user_id = $1",
        user_id,
        sync_error.map(|e| e.chars().take(1000).collect::<String>()),
    )
    .execute(db)
    .await
    .map(drop)
}

/// Records why a sync failed without touching `last_synced_at`.
pub async fn record_sync_error<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    sync_error: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE instagram_accounts SET sync_error = $2 WHERE user_id = $1",
        user_id,
        sync_error.chars().take(1000).collect::<String>(),
    )
    .execute(db)
    .await
    .map(drop)
}

/// The stored (encrypted) token of an account.
#[derive(Clone)]
pub struct StoredToken {
    pub access_token_enc: Option<Vec<u8>>,
    pub token_expires_at: Option<OffsetDateTime>,
}

impl std::fmt::Debug for StoredToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredToken")
            .field("token_expires_at", &self.token_expires_at)
            .finish_non_exhaustive()
    }
}

pub async fn stored_token<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<StoredToken>, sqlx::Error> {
    sqlx::query_as!(
        StoredToken,
        "SELECT access_token_enc, token_expires_at FROM instagram_accounts WHERE user_id = $1",
        user_id,
    )
    .fetch_optional(db)
    .await
}

/// Active creators whose account was last synced before `before` (or never), oldest
/// first.
pub async fn due_for_sync<'e>(
    db: impl PgExecutor<'e>,
    before: OffsetDateTime,
    limit: i64,
) -> Result<Vec<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT i.user_id
        FROM instagram_accounts i
        JOIN users u ON u.id = i.user_id
        WHERE (i.last_synced_at IS NULL OR i.last_synced_at < $1)
          AND i.access_token_enc IS NOT NULL
          AND u.role = 'creator' AND u.status = 'active' AND u.deleted_at IS NULL
        ORDER BY i.last_synced_at NULLS FIRST
        LIMIT $2
        "#,
        before,
        limit,
    )
    .fetch_all(db)
    .await
}

/// Replaces the user's stored posts with `media` (the newest posts on Instagram).
pub async fn replace_media(
    conn: &mut PgConnection,
    user_id: Uuid,
    media: &[InstagramMedia],
) -> Result<(), sqlx::Error> {
    let ids: Vec<String> = media.iter().map(|m| m.id.clone()).collect();
    let permalinks: Vec<String> = media.iter().map(|m| m.permalink.clone()).collect();
    let types: Vec<String> = media
        .iter()
        .map(|m| m.media_type.as_str().to_owned())
        .collect();
    let thumbnails: Vec<Option<String>> = media.iter().map(|m| m.thumbnail_url.clone()).collect();
    let captions: Vec<Option<String>> = media.iter().map(|m| m.caption.clone()).collect();
    let posted: Vec<OffsetDateTime> = media.iter().map(|m| m.posted_at).collect();
    let likes: Vec<i32> = media.iter().map(|m| count(m.like_count)).collect();
    let comments: Vec<i32> = media.iter().map(|m| count(m.comments_count)).collect();

    sqlx::query!(
        "DELETE FROM ig_media WHERE user_id = $1 AND NOT (id = ANY($2))",
        user_id,
        &ids,
    )
    .execute(&mut *conn)
    .await?;
    // `WHERE` keeps another user's row (same id) from being taken over.
    sqlx::query!(
        r#"
        INSERT INTO ig_media (id, user_id, permalink, media_type, thumbnail_url, caption,
                              posted_at, like_count, comments_count, fetched_at)
        SELECT m.id, $1, m.permalink, m.media_type, m.thumbnail_url, m.caption,
               m.posted_at, m.like_count, m.comments_count, now()
        FROM UNNEST($2::text[], $3::text[], $4::text[], $5::text[], $6::text[],
                    $7::timestamptz[], $8::int4[], $9::int4[])
             AS m(id, permalink, media_type, thumbnail_url, caption, posted_at, like_count, comments_count)
        ON CONFLICT (id) DO UPDATE SET
            permalink = EXCLUDED.permalink,
            media_type = EXCLUDED.media_type,
            thumbnail_url = EXCLUDED.thumbnail_url,
            caption = EXCLUDED.caption,
            posted_at = EXCLUDED.posted_at,
            like_count = EXCLUDED.like_count,
            comments_count = EXCLUDED.comments_count,
            fetched_at = now()
        WHERE ig_media.user_id = EXCLUDED.user_id
        "#,
        user_id,
        &ids,
        &permalinks,
        &types,
        &thumbnails as &[Option<String>],
        &captions as &[Option<String>],
        &posted,
        &likes,
        &comments,
    )
    .execute(&mut *conn)
    .await
    .map(drop)
}

/// A stored post's numbers (for Real-ness).
#[derive(Debug, Clone, Copy)]
pub struct PostStats {
    pub like_count: i32,
    pub comments_count: i32,
    pub posted_at: OffsetDateTime,
}

pub async fn post_stats<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Vec<PostStats>, sqlx::Error> {
    sqlx::query_as!(
        PostStats,
        r#"
        SELECT like_count, comments_count, posted_at
        FROM ig_media
        WHERE user_id = $1
        ORDER BY posted_at DESC
        LIMIT 50
        "#,
        user_id,
    )
    .fetch_all(db)
    .await
}

/// `(taken_on, followers_count)` since `since`, oldest first.
pub async fn follower_history<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    since: Date,
) -> Result<Vec<(Date, i32)>, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT taken_on, followers_count
        FROM ig_snapshots
        WHERE user_id = $1 AND taken_on >= $2
        ORDER BY taken_on
        "#,
        user_id,
        since,
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.taken_on, row.followers_count))
        .collect())
}

/// A day's numbers.
#[derive(Debug, Clone, Copy)]
pub struct SnapshotWrite {
    pub taken_on: Date,
    pub followers_count: i32,
    pub follows_count: i32,
    pub media_count: i32,
    pub avg_likes: f64,
    pub avg_comments: f64,
    pub engagement_rate: f64,
    pub realness: i16,
}

/// Inserts or replaces the user's snapshot for `snapshot.taken_on`.
pub async fn upsert_snapshot<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    snapshot: &SnapshotWrite,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO ig_snapshots (user_id, taken_on, followers_count, follows_count, media_count,
                                  avg_likes, avg_comments, engagement_rate, realness)
        VALUES ($1, $2, $3, $4, $5, $6::float8, $7::float8, $8::float8, $9)
        ON CONFLICT (user_id, taken_on) DO UPDATE SET
            followers_count = EXCLUDED.followers_count,
            follows_count = EXCLUDED.follows_count,
            media_count = EXCLUDED.media_count,
            avg_likes = EXCLUDED.avg_likes,
            avg_comments = EXCLUDED.avg_comments,
            engagement_rate = EXCLUDED.engagement_rate,
            realness = EXCLUDED.realness
        "#,
        user_id,
        snapshot.taken_on,
        snapshot.followers_count,
        snapshot.follows_count,
        snapshot.media_count,
        snapshot.avg_likes,
        snapshot.avg_comments,
        snapshot.engagement_rate,
        snapshot.realness,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Stores the latest Real-ness on the creator profile.
pub async fn set_realness<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    realness: i16,
    breakdown: &serde_json::Value,
    engagement_rate: f64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE creator_profiles
        SET realness = $2, realness_breakdown = $3, engagement_rate = $4::float8
        WHERE user_id = $1
        "#,
        user_id,
        realness,
        breakdown,
        engagement_rate,
    )
    .execute(db)
    .await
    .map(drop)
}
