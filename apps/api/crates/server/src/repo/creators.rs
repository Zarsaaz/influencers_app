//! Creator profiles: editing, the public profile, discovery and dashboard stats.

use domain::Paisa;
use domain::creator::CreatorProfileFields;
use domain::discovery::{CREATOR_PASS_BOOST, CreatorFilter};
use domain::text::like_contains_pattern;
use sqlx::PgExecutor;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

/// The editable fields plus onboarding state, locked for this transaction.
pub async fn editable_profile_for_update<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<(CreatorProfileFields, Option<OffsetDateTime>)>, sqlx::Error> {
    let row = sqlx::query!(
        r#"
        SELECT display_name, niche, city, bio, rate_reel_paisa, rate_story_paisa,
               rate_post_paisa, paid_only, onboarded_at
        FROM creator_profiles
        WHERE user_id = $1
        FOR UPDATE
        "#,
        user_id,
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| {
        (
            CreatorProfileFields {
                display_name: row.display_name,
                niche: row.niche,
                city: row.city,
                bio: row.bio,
                rate_reel: row.rate_reel_paisa.map(Paisa::new),
                rate_story: row.rate_story_paisa.map(Paisa::new),
                rate_post: row.rate_post_paisa.map(Paisa::new),
                paid_only: row.paid_only,
            },
            row.onboarded_at,
        )
    }))
}

pub async fn update_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    fields: &CreatorProfileFields,
    onboarded_at: Option<OffsetDateTime>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE creator_profiles SET
            display_name = $2, niche = $3, city = $4, bio = $5,
            rate_reel_paisa = $6, rate_story_paisa = $7, rate_post_paisa = $8,
            paid_only = $9, onboarded_at = $10
        WHERE user_id = $1
        "#,
        user_id,
        fields.display_name,
        fields.niche,
        fields.city,
        fields.bio,
        fields.rate_reel.map(Paisa::as_i64),
        fields.rate_story.map(Paisa::as_i64),
        fields.rate_post.map(Paisa::as_i64),
        fields.paid_only,
        onboarded_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Whether the creator has finished onboarding.
pub async fn is_onboarded<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<bool, sqlx::Error> {
    let onboarded = sqlx::query_scalar!(
        "SELECT onboarded_at IS NOT NULL AS \"onboarded!\" FROM creator_profiles WHERE user_id = $1",
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(onboarded.unwrap_or(false))
}

/// A creator as shown on the public profile (active and onboarded only).
#[derive(Debug, Clone)]
pub struct PublicCreatorRow {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub niche: Option<String>,
    pub city: Option<String>,
    pub bio: Option<String>,
    pub profile_picture_url: Option<String>,
    pub followers_count: i32,
    pub follows_count: i32,
    pub media_count: i32,
    pub engagement_rate: Option<f64>,
    pub realness: Option<i16>,
    pub realness_breakdown: Option<serde_json::Value>,
    pub paid_only: bool,
    pub rate_reel_paisa: Option<i64>,
    pub rate_story_paisa: Option<i64>,
    pub rate_post_paisa: Option<i64>,
    pub member_since: OffsetDateTime,
    /// Reviews received and the sum of their stars.
    pub rating_count: i64,
    pub rating_sum: i64,
}

pub async fn public_creator<'e>(
    db: impl PgExecutor<'e>,
    username: &str,
) -> Result<Option<PublicCreatorRow>, sqlx::Error> {
    sqlx::query_as!(
        PublicCreatorRow,
        r#"
        SELECT u.id AS user_id, i.username::text AS "username!", c.display_name, c.niche,
               c.city, c.bio, i.profile_picture_url, i.followers_count, i.follows_count,
               i.media_count, c.engagement_rate::float8 AS "engagement_rate?", c.realness,
               c.realness_breakdown, c.paid_only, c.rate_reel_paisa, c.rate_story_paisa,
               c.rate_post_paisa, u.created_at AS member_since,
               r.n AS "rating_count!", r.total AS "rating_sum!"
        FROM instagram_accounts i
        JOIN users u ON u.id = i.user_id
        JOIN creator_profiles c ON c.user_id = u.id
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = u.id
        ) r
        WHERE i.username = $1::text::citext
          AND u.role = 'creator'
          AND u.status = 'active'
          AND u.deleted_at IS NULL
          AND c.onboarded_at IS NOT NULL
        "#,
        username,
    )
    .fetch_optional(db)
    .await
}

/// A stored post for display.
#[derive(Debug, Clone)]
pub struct MediaRow {
    pub id: String,
    pub permalink: String,
    pub thumbnail_url: Option<String>,
    pub caption: Option<String>,
    pub media_type: String,
    pub like_count: i32,
    pub comments_count: i32,
    pub posted_at: OffsetDateTime,
}

pub async fn recent_media<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    limit: i64,
) -> Result<Vec<MediaRow>, sqlx::Error> {
    sqlx::query_as!(
        MediaRow,
        r#"
        SELECT id, permalink, thumbnail_url, caption, media_type, like_count, comments_count,
               posted_at
        FROM ig_media
        WHERE user_id = $1
        ORDER BY posted_at DESC, id DESC
        LIMIT $2
        "#,
        user_id,
        limit,
    )
    .fetch_all(db)
    .await
}

/// One day of the stats chart.
#[derive(Debug, Clone)]
pub struct SnapshotRow {
    pub taken_on: Date,
    pub followers_count: i32,
    pub engagement_rate: Option<f64>,
    pub realness: Option<i16>,
}

pub async fn snapshots_since<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    since: Date,
) -> Result<Vec<SnapshotRow>, sqlx::Error> {
    sqlx::query_as!(
        SnapshotRow,
        r#"
        SELECT taken_on, followers_count, engagement_rate::float8 AS "engagement_rate?", realness
        FROM ig_snapshots
        WHERE user_id = $1 AND taken_on >= $2
        ORDER BY taken_on
        "#,
        user_id,
        since,
    )
    .fetch_all(db)
    .await
}

/// The stored Real-ness breakdown of a creator.
pub async fn realness_breakdown<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    let value = sqlx::query_scalar!(
        "SELECT realness_breakdown FROM creator_profiles WHERE user_id = $1",
        user_id
    )
    .fetch_optional(db)
    .await?;
    Ok(value.flatten())
}

/// One discovery result (active, onboarded creators only).
#[derive(Debug, Clone)]
pub struct CreatorCardRow {
    pub user_id: Uuid,
    pub username: String,
    pub display_name: String,
    pub niche: String,
    pub city: String,
    pub profile_picture_url: Option<String>,
    pub followers_count: i32,
    pub engagement_rate: Option<f64>,
    pub realness: Option<i16>,
    pub paid_only: bool,
    pub rate_reel_paisa: Option<i64>,
    pub rate_story_paisa: Option<i64>,
    pub rate_post_paisa: Option<i64>,
    /// The first two stored Real-ness reasons (most serious first), as JSON.
    pub top_reasons: Option<serde_json::Value>,
    /// Up to three newest posts with a thumbnail: `[{id, thumbnail_url}]` as JSON.
    pub recent_thumbnails: serde_json::Value,
    /// Holds an active Creator Pass.
    pub has_creator_pass: bool,
    /// Reviews received and the sum of their stars.
    pub rating_count: i64,
    pub rating_sum: i64,
}

/// One page of discovery results for `filter`, in `filter.sort` order. Visibility and
/// filters must match [`count_discoverable`].
pub async fn discover<'e>(
    db: impl PgExecutor<'e>,
    filter: &CreatorFilter,
) -> Result<Vec<CreatorCardRow>, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_as!(
        CreatorCardRow,
        r#"
        SELECT u.id AS user_id, i.username::text AS "username!", c.display_name,
               c.niche AS "niche!", c.city AS "city!", i.profile_picture_url,
               i.followers_count, c.engagement_rate::float8 AS "engagement_rate?",
               c.realness, c.paid_only, c.rate_reel_paisa, c.rate_story_paisa,
               c.rate_post_paisa,
               jsonb_path_query_array(c.realness_breakdown, '$.reasons[0 to 1]') AS top_reasons,
               COALESCE((
                   SELECT jsonb_agg(
                              jsonb_build_object('id', t.id, 'thumbnail_url', t.thumbnail_url)
                              ORDER BY t.posted_at DESC, t.id DESC)
                   FROM (
                       SELECT m.id, m.thumbnail_url, m.posted_at FROM ig_media m
                       WHERE m.user_id = u.id AND m.thumbnail_url IS NOT NULL
                       ORDER BY m.posted_at DESC, m.id DESC
                       LIMIT 3
                   ) t
               ), '[]'::jsonb) AS "recent_thumbnails!",
               pass.active AS "has_creator_pass!",
               r.n AS "rating_count!",
               r.total AS "rating_sum!"
        FROM users u
        JOIN creator_profiles c ON c.user_id = u.id
        JOIN instagram_accounts i ON i.user_id = u.id
        CROSS JOIN LATERAL (
            SELECT EXISTS (
                SELECT 1 FROM passes p
                WHERE p.user_id = u.id AND p.kind = 'creator_pass'
                  AND p.starts_at <= now() AND p.ends_at > now()
            ) AS active
        ) pass
        CROSS JOIN LATERAL (
            SELECT count(*) AS n, COALESCE(sum(rating), 0)::bigint AS total
            FROM reviews WHERE reviewee_id = u.id
        ) r
        WHERE u.role = 'creator' AND u.status = 'active' AND u.deleted_at IS NULL
          AND c.onboarded_at IS NOT NULL
          AND ($1::text IS NULL OR c.niche = $1)
          AND ($2::text IS NULL OR c.city = $2)
          AND ($3::int4 IS NULL OR i.followers_count >= $3)
          AND ($4::int4 IS NULL OR i.followers_count <= $4)
          AND ($5::float8 IS NULL OR c.engagement_rate >= $5::float8::numeric)
          AND ($6::int2 IS NULL OR c.realness >= $6)
          AND ($7::bool IS NULL OR c.paid_only = $7)
          AND ($8::text IS NULL
               OR i.username::text ILIKE $8 ESCAPE '\'
               OR c.display_name ILIKE $8 ESCAPE '\')
        ORDER BY
            CASE WHEN $9::text = 'realness'
                 THEN COALESCE(c.realness, 0) + CASE WHEN pass.active THEN $10::int4 ELSE 0 END
            END DESC NULLS LAST,
            CASE WHEN $9::text = 'followers' THEN i.followers_count END DESC NULLS LAST,
            CASE WHEN $9::text = 'er' THEN c.engagement_rate END DESC NULLS LAST,
            CASE WHEN $9::text = 'newest' THEN c.onboarded_at END DESC NULLS LAST,
            u.id DESC
        LIMIT $11 OFFSET $12
        "#,
        filter.niche,
        filter.city,
        filter.min_followers,
        filter.max_followers,
        filter.min_er,
        filter.min_realness,
        filter.paid_only,
        q,
        filter.sort.as_str(),
        CREATOR_PASS_BOOST,
        filter.page.limit(),
        filter.page.offset(),
    )
    .fetch_all(db)
    .await
}

/// How many creators match `filter` (ignoring paging).
pub async fn count_discoverable<'e>(
    db: impl PgExecutor<'e>,
    filter: &CreatorFilter,
) -> Result<i64, sqlx::Error> {
    let q = filter.q.as_deref().map(like_contains_pattern);
    sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "total!"
        FROM users u
        JOIN creator_profiles c ON c.user_id = u.id
        JOIN instagram_accounts i ON i.user_id = u.id
        WHERE u.role = 'creator' AND u.status = 'active' AND u.deleted_at IS NULL
          AND c.onboarded_at IS NOT NULL
          AND ($1::text IS NULL OR c.niche = $1)
          AND ($2::text IS NULL OR c.city = $2)
          AND ($3::int4 IS NULL OR i.followers_count >= $3)
          AND ($4::int4 IS NULL OR i.followers_count <= $4)
          AND ($5::float8 IS NULL OR c.engagement_rate >= $5::float8::numeric)
          AND ($6::int2 IS NULL OR c.realness >= $6)
          AND ($7::bool IS NULL OR c.paid_only = $7)
          AND ($8::text IS NULL
               OR i.username::text ILIKE $8 ESCAPE '\'
               OR c.display_name ILIKE $8 ESCAPE '\')
        "#,
        filter.niche,
        filter.city,
        filter.min_followers,
        filter.max_followers,
        filter.min_er,
        filter.min_realness,
        filter.paid_only,
        q,
    )
    .fetch_one(db)
    .await
}
