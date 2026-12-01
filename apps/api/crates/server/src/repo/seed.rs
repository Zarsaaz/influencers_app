//! Queries only the development `seed-demo` command uses (back-dated rows).

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// Serializes concurrent `seed-demo` runs (released when the transaction ends).
pub async fn lock<'e>(db: impl PgExecutor<'e>) -> Result<(), sqlx::Error> {
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtext('dealpakki.seed-demo'))")
        .execute(db)
        .await
        .map(drop)
}

/// Inserts a creator user (no email, no password) who joined at `joined_at`.
pub async fn insert_creator_user<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    joined_at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO users (id, role, last_login_at, created_at)
        VALUES ($1, 'creator', now(), $2)
        "#,
        id,
        joined_at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// What the `seed-demo` report shows about a creator.
#[derive(Debug, Clone, Copy)]
pub struct CreatorState {
    pub realness: Option<i16>,
    pub creator_pass: bool,
}

pub async fn creator_state<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
) -> Result<CreatorState, sqlx::Error> {
    sqlx::query_as!(
        CreatorState,
        r#"
        SELECT
            (SELECT realness FROM creator_profiles WHERE user_id = $1) AS realness,
            EXISTS (
                SELECT 1 FROM passes
                WHERE user_id = $1 AND kind = 'creator_pass'
                  AND starts_at <= now() AND ends_at > now()
            ) AS "creator_pass!"
        "#,
        user_id,
    )
    .fetch_one(db)
    .await
}
