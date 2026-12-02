//! `email_tokens`: hashed, single-use verify / reset tokens.

use domain::EmailTokenPurpose;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::auth::token::TokenHash;

/// A stored token row (locked for the current transaction when read with
/// [`find_for_update`]).
#[derive(Debug, Clone)]
pub struct StoredToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub expires_at: OffsetDateTime,
    pub used_at: Option<OffsetDateTime>,
}

/// Deletes the user's unused tokens for `purpose`, so only the newest link works.
pub async fn discard_unused<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    purpose: EmailTokenPurpose,
) -> Result<u64, sqlx::Error> {
    sqlx::query!(
        "DELETE FROM email_tokens WHERE user_id = $1 AND purpose = $2 AND used_at IS NULL",
        user_id,
        purpose.as_str(),
    )
    .execute(db)
    .await
    .map(|result| result.rows_affected())
}

pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    purpose: EmailTokenPurpose,
    hash: &TokenHash,
    expires_at: OffsetDateTime,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO email_tokens (id, user_id, purpose, token_hash, expires_at)
        VALUES ($1, $2, $3, $4, $5)
        "#,
        id,
        user_id,
        purpose.as_str(),
        hash.as_slice(),
        expires_at,
    )
    .execute(db)
    .await?;
    Ok(id)
}

/// Finds a token by hash and purpose without locking it (a cheap pre-check; use
/// [`find_for_update`] to actually use it).
pub async fn find<'e>(
    db: impl PgExecutor<'e>,
    hash: &TokenHash,
    purpose: EmailTokenPurpose,
) -> Result<Option<StoredToken>, sqlx::Error> {
    sqlx::query_as!(
        StoredToken,
        r#"
        SELECT id, user_id, expires_at, used_at
        FROM email_tokens
        WHERE token_hash = $1 AND purpose = $2
        "#,
        hash.as_slice(),
        purpose.as_str(),
    )
    .fetch_optional(db)
    .await
}

/// Finds a token by hash and purpose and locks it (`FOR UPDATE`) so two concurrent
/// requests can't both use it.
pub async fn find_for_update<'e>(
    db: impl PgExecutor<'e>,
    hash: &TokenHash,
    purpose: EmailTokenPurpose,
) -> Result<Option<StoredToken>, sqlx::Error> {
    sqlx::query_as!(
        StoredToken,
        r#"
        SELECT id, user_id, expires_at, used_at
        FROM email_tokens
        WHERE token_hash = $1 AND purpose = $2
        FOR UPDATE
        "#,
        hash.as_slice(),
        purpose.as_str(),
    )
    .fetch_optional(db)
    .await
}

pub async fn mark_used<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE email_tokens SET used_at = now() WHERE id = $1", id)
        .execute(db)
        .await
        .map(drop)
}
