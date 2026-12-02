//! `reviews` (SPEC §4 "Chat and reviews"): each side of a completed deal reviews the
//! other once (`UNIQUE (deal_id, reviewer_id)`). Ratings aggregate them by reviewee.

use domain::review::NewReview;
use sqlx::PgExecutor;
use time::OffsetDateTime;
use uuid::Uuid;

/// A review on a deal.
#[derive(Debug, Clone)]
pub struct ReviewRow {
    pub id: Uuid,
    pub reviewer_id: Uuid,
    pub rating: i16,
    pub comment: Option<String>,
    pub created_at: OffsetDateTime,
}

/// Stores `review` of `subject_id` by `author_id` on the deal. `None` when the author
/// already reviewed this deal (nothing is written).
pub async fn insert<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
    author_id: Uuid,
    subject_id: Uuid,
    review: &NewReview,
) -> Result<Option<ReviewRow>, sqlx::Error> {
    sqlx::query_as!(
        ReviewRow,
        r#"
        INSERT INTO reviews (id, deal_id, reviewer_id, reviewee_id, rating, comment)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (deal_id, reviewer_id) DO NOTHING
        RETURNING id, reviewer_id, rating, comment, created_at
        "#,
        Uuid::now_v7(),
        deal_id,
        author_id,
        subject_id,
        review.rating,
        review.comment,
    )
    .fetch_optional(db)
    .await
}

/// The deal's reviews (at most two), oldest first.
pub async fn for_deal<'e>(
    db: impl PgExecutor<'e>,
    deal_id: Uuid,
) -> Result<Vec<ReviewRow>, sqlx::Error> {
    sqlx::query_as!(
        ReviewRow,
        r#"
        SELECT id, reviewer_id, rating, comment, created_at
        FROM reviews
        WHERE deal_id = $1
        ORDER BY created_at, id
        "#,
        deal_id,
    )
    .fetch_all(db)
    .await
}

/// A review someone received, as shown on their public profile (no reviewer details).
#[derive(Debug, Clone)]
pub struct ReceivedReview {
    pub rating: i16,
    pub comment: Option<String>,
    pub created_at: OffsetDateTime,
}

/// The newest `limit` reviews `reviewee_id` received.
pub async fn recent_received<'e>(
    db: impl PgExecutor<'e>,
    reviewee_id: Uuid,
    limit: i64,
) -> Result<Vec<ReceivedReview>, sqlx::Error> {
    sqlx::query_as!(
        ReceivedReview,
        r#"
        SELECT rating, comment, created_at
        FROM reviews
        WHERE reviewee_id = $1
        ORDER BY created_at DESC, id DESC
        LIMIT $2
        "#,
        reviewee_id,
        limit,
    )
    .fetch_all(db)
    .await
}
