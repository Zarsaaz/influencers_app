use domain::waitlist::NewWaitlistEntry;
use sqlx::PgExecutor;
use uuid::Uuid;

/// Inserts the entry unless the email is already on the list (case-insensitively).
///
/// Returns the new row's id, or `None` if the email was already registered. The
/// existing row is left untouched so a second sign-up can't overwrite the first.
pub async fn insert_if_absent<'e>(
    db: impl PgExecutor<'e>,
    entry: &NewWaitlistEntry,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO waitlist_entries (id, email, role, instagram_handle, brand_name, city)
        VALUES ($1, $2::text, $3, $4, $5, $6)
        ON CONFLICT (email) DO NOTHING
        RETURNING id
        "#,
        Uuid::now_v7(),
        entry.email.as_str(),
        entry.role.as_str(),
        entry.instagram_handle.as_deref(),
        entry.brand_name.as_deref(),
        entry.city.as_deref(),
    )
    .fetch_optional(db)
    .await
}
