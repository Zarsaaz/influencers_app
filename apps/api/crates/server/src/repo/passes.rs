//! Brand Pass / Creator Pass (SPEC §6). A pass is active while
//! `starts_at <= now() < ends_at`.

use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// `passes.kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PassKind {
    BrandPass,
    CreatorPass,
}

impl PassKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BrandPass => "brand_pass",
            Self::CreatorPass => "creator_pass",
        }
    }
}

/// Whether the user holds an active pass of `kind` right now.
pub async fn has_active<'e>(
    db: impl PgExecutor<'e>,
    user_id: Uuid,
    kind: PassKind,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1 FROM passes
            WHERE user_id = $1 AND kind = $2 AND starts_at <= now() AND ends_at > now()
        ) AS "active!"
        "#,
        user_id,
        kind.as_str(),
    )
    .fetch_one(db)
    .await
}

/// A pass to store. `order_id` is `None` for passes granted without a purchase.
#[derive(Debug, Clone, Copy)]
pub struct NewPass {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: PassKind,
    pub starts_at: OffsetDateTime,
    pub ends_at: OffsetDateTime,
    pub order_id: Option<Uuid>,
}

pub async fn insert<'e>(db: impl PgExecutor<'e>, pass: &NewPass) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO passes (id, user_id, kind, starts_at, ends_at, order_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
        pass.id,
        pass.user_id,
        pass.kind.as_str(),
        pass.starts_at,
        pass.ends_at,
        pass.order_id,
    )
    .execute(db)
    .await
    .map(drop)
}
