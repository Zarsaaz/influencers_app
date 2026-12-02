//! `users` plus the rows created with a brand account (`brand_profiles`, `wallets`).
//!
//! Emails are `citext`: they are bound as `$n::text::citext` (a bare `text` parameter
//! would make Postgres compare case-sensitively) and read back as `email::text`.

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// What the session extractor needs to know about an account.
#[derive(Debug, Clone)]
pub struct SessionAccount {
    pub role: String,
    pub status: String,
    pub email_verified_at: Option<OffsetDateTime>,
    pub deleted_at: Option<OffsetDateTime>,
    /// Sessions created before this are revoked (see [`revoke_sessions`]).
    pub sessions_valid_after: Option<OffsetDateTime>,
}

pub async fn session_account<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<SessionAccount>, sqlx::Error> {
    sqlx::query_as!(
        SessionAccount,
        r#"
        SELECT role, status, email_verified_at, deleted_at, sessions_valid_after
        FROM users
        WHERE id = $1
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Revokes every session of the user created before `at`, in the database (the Redis
/// session set is the fast path; this holds even if Redis lost that set). Never moves
/// the instant backwards.
pub async fn revoke_sessions<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    at: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET sessions_valid_after = GREATEST(COALESCE(sessions_valid_after, $2), $2)
        WHERE id = $1
        "#,
        id,
        at,
    )
    .execute(db)
    .await
    .map(drop)
}

/// An account looked up by email for password sign-in or reset.
#[derive(Clone)]
pub struct PasswordAccount {
    pub id: Uuid,
    pub role: String,
    pub status: String,
    pub password_hash: Option<String>,
    pub deleted_at: Option<OffsetDateTime>,
}

impl std::fmt::Debug for PasswordAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PasswordAccount")
            .field("id", &self.id)
            .field("role", &self.role)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

pub async fn password_account_by_email<'e>(
    db: impl PgExecutor<'e>,
    email: &str,
) -> Result<Option<PasswordAccount>, sqlx::Error> {
    sqlx::query_as!(
        PasswordAccount,
        r#"
        SELECT id, role, status, password_hash, deleted_at
        FROM users
        WHERE email = $1::text::citext
        "#,
        email,
    )
    .fetch_optional(db)
    .await
}

/// Inserts a brand user. Returns `false` (and changes nothing) if the email is taken.
pub async fn insert_brand<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    email: &str,
    password_hash: &str,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query_scalar!(
        r#"
        INSERT INTO users (id, role, email, password_hash, last_login_at)
        VALUES ($1, 'brand', $2::text::citext, $3, now())
        ON CONFLICT (email) DO NOTHING
        RETURNING id
        "#,
        id,
        email,
        password_hash,
    )
    .fetch_optional(db)
    .await?;
    Ok(inserted.is_some())
}

pub async fn insert_brand_profile<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    brand_name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO brand_profiles (user_id, brand_name) VALUES ($1, $2)",
        user_id,
        brand_name,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Creates the user's Sparks wallet with a zero balance.
pub async fn insert_wallet<'e>(db: impl PgExecutor<'e>, user_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO wallets (user_id, sparks) VALUES ($1, 0)",
        user_id
    )
    .execute(db)
    .await
    .map(drop)
}

pub async fn record_login<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE users SET last_login_at = now() WHERE id = $1", id)
        .execute(db)
        .await
        .map(drop)
}

pub async fn password_hash<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    let hash = sqlx::query_scalar!(
        "SELECT password_hash FROM users WHERE id = $1 AND deleted_at IS NULL",
        id
    )
    .fetch_optional(db)
    .await?;
    Ok(hash.flatten())
}

/// Replaces the password hash. With `confirm_email` (a reset link was used, which
/// proves the address works) an unverified email also becomes verified.
pub async fn set_password<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    password_hash: &str,
    confirm_email: bool,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET password_hash = $2,
            email_verified_at = CASE
                WHEN $3 AND email IS NOT NULL THEN COALESCE(email_verified_at, now())
                ELSE email_verified_at
            END
        WHERE id = $1
        "#,
        id,
        password_hash,
        confirm_email,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Marks the email verified (idempotent: keeps the first verification time).
pub async fn mark_email_verified<'e>(db: impl PgExecutor<'e>, id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET email_verified_at = COALESCE(email_verified_at, now())
        WHERE id = $1 AND email IS NOT NULL
        "#,
        id,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Where and how to email a user.
#[derive(Debug, Clone)]
pub struct Contact {
    pub email: Option<String>,
    pub email_verified_at: Option<OffsetDateTime>,
    /// Brand name or creator display name, for the greeting.
    pub name: Option<String>,
}

pub async fn contact<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
) -> Result<Option<Contact>, sqlx::Error> {
    sqlx::query_as!(
        Contact,
        r#"
        SELECT u.email::text AS "email?",
               u.email_verified_at,
               COALESCE(b.brand_name, c.display_name) AS "name?"
        FROM users u
        LEFT JOIN brand_profiles b ON b.user_id = u.id
        LEFT JOIN creator_profiles c ON c.user_id = u.id
        WHERE u.id = $1 AND u.deleted_at IS NULL
        "#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// `(id, role)` of the account owning `email`, locked for this transaction.
pub async fn find_by_email_for_update<'e>(
    db: impl PgExecutor<'e>,
    email: &str,
) -> Result<Option<(Uuid, String)>, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT id, role FROM users WHERE email = $1::text::citext FOR UPDATE",
        email
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|row| (row.id, row.role)))
}

/// Inserts an admin with a verified email.
pub async fn insert_admin<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    email: &str,
    password_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO users (id, role, email, password_hash, email_verified_at)
        VALUES ($1, 'admin', $2::text::citext, $3, now())
        "#,
        id,
        email,
        password_hash,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Resets an existing admin: new password, verified email, active again.
pub async fn reset_admin<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    password_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        UPDATE users
        SET password_hash = $2,
            email_verified_at = COALESCE(email_verified_at, now()),
            status = 'active',
            suspended_reason = NULL
        WHERE id = $1 AND role = 'admin'
        "#,
        id,
        password_hash,
    )
    .execute(db)
    .await
    .map(drop)
}

/// Gives a creator `email`. The address stays verified only if it is unchanged.
/// Returns `false` (and changes nothing) if another account already uses it.
pub async fn set_creator_email<'e>(
    db: impl PgExecutor<'e>,
    id: Uuid,
    email: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        r#"
        UPDATE users
        SET email_verified_at = CASE WHEN email = $2::text::citext THEN email_verified_at END,
            email = $2::text::citext
        WHERE id = $1 AND role = 'creator'
        "#,
        id,
        email,
    )
    .execute(db)
    .await;
    match result {
        Ok(_) => Ok(true),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => Ok(false),
        Err(e) => Err(e),
    }
}
