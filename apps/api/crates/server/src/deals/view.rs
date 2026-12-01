//! What the API shows of a deal: [`Deal`] (one deal, for its participants) and
//! [`DealSummary`] (lists). Both are built for one viewer, whose side of the deal
//! decides `viewer_role` and `allowed_actions`.

use anyhow::Context as _;
use domain::deal::{self, Actor, ChatState, DealAction, DealStatus, PaysOnTime};
use domain::offer::{Compensation, Deliverable};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::API_ACTIONS;
use crate::error::AppError;
use crate::repo::deals::{DealRow, SummaryRow};

/// The viewer's side of a deal (also a message sender's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DealSide {
    Brand,
    Creator,
}

impl DealSide {
    /// `user_id`'s side of a deal with these parties (callers made sure they are one).
    pub fn of(user_id: Uuid, brand_id: Uuid) -> Self {
        if user_id == brand_id {
            Self::Brand
        } else {
            Self::Creator
        }
    }

    pub const fn actor(self) -> Actor {
        match self {
            Self::Brand => Actor::Brand,
            Self::Creator => Actor::Creator,
        }
    }

    /// The web app area of this side.
    pub const fn area(self) -> &'static str {
        match self {
            Self::Brand => "brand",
            Self::Creator => "creator",
        }
    }
}

/// `/brand/deals/{id}` or `/creator/deals/{id}`: the deal room link for one side.
pub fn deal_path(side: DealSide, id: Uuid) -> String {
    format!("/{}/deals/{id}", side.area())
}

/// The brand of a deal, as both sides see it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DealBrand {
    pub id: Uuid,
    #[schema(example = "Noor Threads")]
    pub brand_name: String,
    /// Admin-verified badge.
    pub verified: bool,
    /// Without the leading `@`.
    #[schema(required = true)]
    pub instagram_handle: Option<String>,
    /// City key from `GET /options`.
    #[schema(required = true)]
    pub city: Option<String>,
    pub pays_on_time: PaysOnTime,
}

/// The creator of a deal, as both sides see it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DealCreator {
    pub id: Uuid,
    /// Instagram username (`null` only if the account was deleted).
    #[schema(required = true, example = "ayesha.threads")]
    pub username: Option<String>,
    #[schema(example = "Ayesha Tariq")]
    pub display_name: String,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    #[schema(required = true)]
    pub followers_count: Option<i32>,
    /// Real-ness estimate 0-100.
    #[schema(required = true)]
    pub realness: Option<i16>,
}

/// One step of the deal's history (from its timestamp columns), oldest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct TimelineEvent {
    /// The status the deal reached.
    pub status: DealStatus,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
}

/// A deal (offer) as one of its participants sees it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Deal {
    pub id: Uuid,
    pub status: DealStatus,
    /// The caller's side of this deal.
    pub viewer_role: DealSide,
    #[schema(example = "Winter lawn launch")]
    pub title: String,
    /// Multi-line.
    pub brief: String,
    pub deliverables: Vec<Deliverable>,
    pub compensation: Compensation,
    /// Integer paisa; `null` for barter.
    #[schema(required = true, example = 2_500_000)]
    pub amount_paisa: Option<i64>,
    /// For barter and paid + product.
    #[schema(required = true)]
    pub product_details: Option<String>,
    /// Asia/Karachi date.
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    /// Asia/Karachi date (on or after `deadline`).
    #[schema(format = Date, example = "2026-12-30")]
    pub payment_due: String,
    /// When an `offered` deal expires (72h after it was sent).
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
    /// The campaign this offer came from, if any.
    #[schema(required = true)]
    pub campaign_id: Option<Uuid>,
    /// The submitted post (from `submitted`).
    #[schema(required = true)]
    pub post_url: Option<String>,
    pub post_verified: bool,
    /// Post metrics recorded at verification.
    #[schema(required = true, value_type = Option<Object>)]
    pub post_metrics: Option<serde_json::Value>,
    /// Set while a revision is requested (status back to `accepted`).
    #[schema(required = true)]
    pub revision_note: Option<String>,
    #[schema(required = true)]
    pub payment_reference: Option<String>,
    #[schema(required = true)]
    pub decline_reason: Option<String>,
    #[schema(required = true)]
    pub cancel_reason: Option<String>,
    #[schema(required = true)]
    pub dispute_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub accepted_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub submitted_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub approved_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub paid_marked_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub completed_at: Option<OffsetDateTime>,
    /// When the deal closed (declined, withdrawn, expired, cancelled or completed).
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub closed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    pub brand: DealBrand,
    pub creator: DealCreator,
    /// What the caller can do now: `POST /deals/{id}/{action}` for each entry. An
    /// offer past `expires_at` allows nothing (the expiry job closes it).
    pub allowed_actions: Vec<DealAction>,
    pub chat: ChatState,
    /// Status history from the timestamp columns, oldest first.
    pub timeline: Vec<TimelineEvent>,
}

/// The status, checked (a value outside the CHECK constraint is a server bug).
fn status_of(id: Uuid, raw: &str) -> Result<DealStatus, AppError> {
    DealStatus::parse(raw)
        .with_context(|| format!("deal {id} has unknown status {raw}"))
        .map_err(AppError::from)
}

fn compensation_of(id: Uuid, raw: &str) -> Result<Compensation, AppError> {
    Compensation::parse(raw)
        .with_context(|| format!("deal {id} has unknown compensation {raw}"))
        .map_err(AppError::from)
}

fn deliverables_of(id: Uuid, raw: serde_json::Value) -> Vec<Deliverable> {
    serde_json::from_value(raw)
        .map_err(
            |error| tracing::warn!(deal_id = %id, %error, "stored deliverables are unreadable"),
        )
        .unwrap_or_default()
}

/// What `side` may do now, limited to the actions this API serves.
pub fn allowed_actions(
    status: DealStatus,
    expires_at: OffsetDateTime,
    side: DealSide,
    now: OffsetDateTime,
) -> Vec<DealAction> {
    let lapsed = deal::offer_lapsed(status, expires_at, now);
    deal::allowed_actions(status, lapsed, side.actor())
        .into_iter()
        .filter(|action| API_ACTIONS.contains(action))
        .collect()
}

/// The status history the timestamp columns record, oldest first.
pub fn timeline(row: &DealRow, status: DealStatus) -> Vec<TimelineEvent> {
    let mut events = vec![TimelineEvent {
        status: DealStatus::Offered,
        at: row.created_at,
    }];
    for (status, at) in [
        (DealStatus::Accepted, row.accepted_at),
        (DealStatus::Submitted, row.submitted_at),
        (DealStatus::Approved, row.approved_at),
        (DealStatus::Paid, row.paid_marked_at),
        (DealStatus::Completed, row.completed_at),
    ] {
        if let Some(at) = at {
            events.push(TimelineEvent { status, at });
        }
    }
    match status {
        DealStatus::Declined
        | DealStatus::Withdrawn
        | DealStatus::Expired
        | DealStatus::Cancelled => events.push(TimelineEvent {
            status,
            at: row.closed_at.unwrap_or(row.updated_at),
        }),
        // No column of its own: a disputed deal changes only when it is resolved.
        DealStatus::Disputed => events.push(TimelineEvent {
            status,
            at: row.updated_at,
        }),
        DealStatus::Offered
        | DealStatus::Accepted
        | DealStatus::Submitted
        | DealStatus::Approved
        | DealStatus::Paid
        | DealStatus::Completed => {}
    }
    events.sort_by_key(|event| event.at);
    events
}

impl Deal {
    /// Builds the view for `viewer_id` (one of the deal's parties).
    pub fn build(
        row: DealRow,
        viewer_id: Uuid,
        pays_on_time: PaysOnTime,
        now: OffsetDateTime,
    ) -> Result<Self, AppError> {
        let status = status_of(row.id, &row.status)?;
        let compensation = compensation_of(row.id, &row.compensation)?;
        let side = DealSide::of(viewer_id, row.brand_id);
        let timeline = timeline(&row, status);
        Ok(Self {
            id: row.id,
            status,
            viewer_role: side,
            allowed_actions: allowed_actions(status, row.expires_at, side, now),
            chat: status.chat(),
            timeline,
            title: row.title,
            brief: row.brief,
            deliverables: deliverables_of(row.id, row.deliverables),
            compensation,
            amount_paisa: row.amount_paisa,
            product_details: row.product_details,
            deadline: row.deadline.to_string(),
            payment_due: row.payment_due.to_string(),
            expires_at: row.expires_at,
            campaign_id: row.campaign_id,
            post_url: row.post_url,
            post_verified: row.post_verified,
            post_metrics: row.post_metrics,
            revision_note: row.revision_note,
            payment_reference: row.payment_reference,
            decline_reason: row.decline_reason,
            cancel_reason: row.cancel_reason,
            dispute_reason: row.dispute_reason,
            accepted_at: row.accepted_at,
            submitted_at: row.submitted_at,
            approved_at: row.approved_at,
            paid_marked_at: row.paid_marked_at,
            completed_at: row.completed_at,
            closed_at: row.closed_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
            brand: DealBrand {
                id: row.brand_id,
                brand_name: row.brand_name.unwrap_or_else(|| "Brand".to_owned()),
                verified: row.brand_verified_at.is_some(),
                instagram_handle: row.brand_instagram_handle,
                city: row.brand_city,
                pays_on_time,
            },
            creator: DealCreator {
                id: row.creator_id,
                display_name: row
                    .creator_display_name
                    .or_else(|| row.creator_username.clone())
                    .unwrap_or_else(|| "Creator".to_owned()),
                username: row.creator_username,
                profile_picture_url: row.creator_profile_picture_url,
                followers_count: row.creator_followers_count,
                realness: row.creator_realness,
            },
        })
    }
}

/// The brand in a deal list.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DealSummaryBrand {
    pub id: Uuid,
    pub brand_name: String,
    pub verified: bool,
}

/// The creator in a deal list.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DealSummaryCreator {
    pub id: Uuid,
    #[schema(required = true)]
    pub username: Option<String>,
    pub display_name: String,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
}

/// A deal in a list (`GET /deals`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DealSummary {
    pub id: Uuid,
    pub status: DealStatus,
    pub viewer_role: DealSide,
    pub title: String,
    pub deliverables: Vec<Deliverable>,
    pub compensation: Compensation,
    #[schema(required = true)]
    pub amount_paisa: Option<i64>,
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    #[schema(format = Date, example = "2026-12-30")]
    pub payment_due: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    /// The latest status change or chat message (lists are sorted by it, newest first).
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub last_activity_at: OffsetDateTime,
    pub brand: DealSummaryBrand,
    pub creator: DealSummaryCreator,
    pub allowed_actions: Vec<DealAction>,
}

impl DealSummary {
    pub fn build(row: SummaryRow, viewer_id: Uuid, now: OffsetDateTime) -> Result<Self, AppError> {
        let status = status_of(row.id, &row.status)?;
        let side = DealSide::of(viewer_id, row.brand_id);
        Ok(Self {
            id: row.id,
            status,
            viewer_role: side,
            allowed_actions: allowed_actions(status, row.expires_at, side, now),
            title: row.title,
            deliverables: deliverables_of(row.id, row.deliverables),
            compensation: compensation_of(row.id, &row.compensation)?,
            amount_paisa: row.amount_paisa,
            deadline: row.deadline.to_string(),
            payment_due: row.payment_due.to_string(),
            expires_at: row.expires_at,
            created_at: row.created_at,
            last_activity_at: row.last_activity_at,
            brand: DealSummaryBrand {
                id: row.brand_id,
                brand_name: row.brand_name.unwrap_or_else(|| "Brand".to_owned()),
                verified: row.brand_verified_at.is_some(),
            },
            creator: DealSummaryCreator {
                id: row.creator_id,
                display_name: row
                    .creator_display_name
                    .or_else(|| row.creator_username.clone())
                    .unwrap_or_else(|| "Creator".to_owned()),
                username: row.creator_username,
                profile_picture_url: row.creator_profile_picture_url,
            },
        })
    }
}

/// A chat message.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Message {
    pub id: Uuid,
    pub sender_role: DealSide,
    pub sender_id: Uuid,
    /// Multi-line, 1-2000 characters.
    pub body: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

impl Message {
    pub fn build(row: crate::repo::messages::MessageRow, brand_id: Uuid) -> Self {
        Self {
            id: row.id,
            sender_role: DealSide::of(row.sender_id, brand_id),
            sender_id: row.sender_id,
            body: row.body,
            created_at: row.created_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use time::macros::{date, datetime};

    use super::*;

    fn row(status: &str) -> DealRow {
        let created = datetime!(2026-12-01 10:00 UTC);
        DealRow {
            id: Uuid::nil(),
            brand_id: Uuid::from_u128(1),
            creator_id: Uuid::from_u128(2),
            campaign_id: None,
            title: "Winter lawn".into(),
            brief: "Brief".into(),
            deliverables: serde_json::json!([{"kind": "reel", "count": 1, "notes": null}]),
            compensation: "paid".into(),
            amount_paisa: Some(100),
            product_details: None,
            deadline: date!(2026 - 12 - 20),
            payment_due: date!(2026 - 12 - 30),
            status: status.into(),
            expires_at: created + time::Duration::hours(72),
            post_url: None,
            post_verified: false,
            post_metrics: None,
            revision_note: None,
            payment_reference: None,
            decline_reason: None,
            cancel_reason: None,
            dispute_reason: None,
            accepted_at: None,
            submitted_at: None,
            approved_at: None,
            paid_marked_at: None,
            completed_at: None,
            closed_at: None,
            created_at: created,
            updated_at: created,
            brand_name: Some("Noor Threads".into()),
            brand_verified_at: None,
            brand_instagram_handle: None,
            brand_city: None,
            creator_username: Some("ayesha.threads".into()),
            creator_display_name: None,
            creator_profile_picture_url: None,
            creator_followers_count: Some(1),
            creator_realness: None,
        }
    }

    #[test]
    fn views_follow_the_viewer() {
        let now = datetime!(2026-12-01 12:00 UTC);
        let brand = Deal::build(
            row("offered"),
            Uuid::from_u128(1),
            PaysOnTime::from_counts(0, 0),
            now,
        )
        .unwrap();
        assert_eq!(brand.viewer_role, DealSide::Brand);
        assert_eq!(brand.allowed_actions, [DealAction::Withdraw]);
        assert_eq!(brand.deadline, "2026-12-20");
        assert_eq!(brand.creator.display_name, "ayesha.threads");
        assert!(!brand.chat.open);
        let creator = Deal::build(
            row("offered"),
            Uuid::from_u128(2),
            PaysOnTime::from_counts(0, 0),
            now,
        )
        .unwrap();
        assert_eq!(creator.viewer_role, DealSide::Creator);
        assert_eq!(
            creator.allowed_actions,
            [DealAction::Accept, DealAction::Decline]
        );
        // Past expiry nothing is allowed any more.
        let late = now + time::Duration::days(5);
        let lapsed = Deal::build(
            row("offered"),
            Uuid::from_u128(2),
            PaysOnTime::from_counts(0, 0),
            late,
        )
        .unwrap();
        assert!(lapsed.allowed_actions.is_empty());
        // Only actions this API serves are offered (dispute comes later).
        let accepted = Deal::build(
            row("accepted"),
            Uuid::from_u128(1),
            PaysOnTime::from_counts(0, 0),
            now,
        )
        .unwrap();
        assert_eq!(accepted.allowed_actions, [DealAction::Cancel]);
        assert!(accepted.chat.can_post());
        assert!(
            Deal::build(
                row("bogus"),
                Uuid::nil(),
                PaysOnTime::from_counts(0, 0),
                now
            )
            .is_err()
        );
    }

    #[test]
    fn timelines_come_from_the_timestamps() {
        let mut deal = row("cancelled");
        let accepted = deal.created_at + time::Duration::hours(3);
        let closed = accepted + time::Duration::days(2);
        deal.accepted_at = Some(accepted);
        deal.closed_at = Some(closed);
        let events = timeline(&deal, DealStatus::Cancelled);
        assert_eq!(
            events,
            [
                TimelineEvent {
                    status: DealStatus::Offered,
                    at: deal.created_at
                },
                TimelineEvent {
                    status: DealStatus::Accepted,
                    at: accepted
                },
                TimelineEvent {
                    status: DealStatus::Cancelled,
                    at: closed
                },
            ]
        );
        assert_eq!(timeline(&row("offered"), DealStatus::Offered).len(), 1);
        let disputed = row("disputed");
        assert_eq!(
            timeline(&disputed, DealStatus::Disputed)
                .last()
                .map(|e| e.status),
            Some(DealStatus::Disputed)
        );
        assert_eq!(
            deal_path(DealSide::Creator, Uuid::nil()),
            format!("/creator/deals/{}", Uuid::nil())
        );
    }
}
