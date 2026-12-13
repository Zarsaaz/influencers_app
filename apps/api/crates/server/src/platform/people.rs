//! The owner console's people and admins (C11): response bodies, and the sentences of
//! a person's activity timeline. Every schema starts with `Platform`; existing schemas
//! (`UserRef`, `AdminReport`, `Rating`, profiles, passes) are reused as they are.

use anyhow::Context as _;
use domain::Paisa;
use domain::deal::DealStatus;
use domain::offer::Compensation;
use domain::owner::OwnerMessageKind;
use domain::review::Rating;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::AppError;
use crate::moderation::view::{AdminReport, DealStatusCounts, UserRef, UserRefs};
use crate::repo::orders::{OrderStatusSchema, PaymentMethodSchema};
use crate::repo::owner_messages::OwnerMessageRow;
use crate::repo::people::{AdminRow, EventRow, PersonDealRow, PersonRow};
use crate::repo::profiles::{BrandProfile, InstagramAccount, MyCreatorProfile, Pass};

/// Shown for an anonymized account.
const DELETED_ACCOUNT: &str = "Deleted account";

// ---------------------------------------------------------------- people

/// A brand or creator in the owner's people list.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPerson {
    pub id: Uuid,
    /// `brand` or `creator`.
    #[schema(value_type = crate::repo::profiles::UserRole)]
    pub role: String,
    /// Brand name, creator name, Instagram username or email; `Deleted account` once
    /// anonymized.
    #[schema(example = "Noor Threads")]
    pub display: String,
    #[schema(required = true, format = "email")]
    pub email: Option<String>,
    /// The email address is confirmed (needed for email notifications and owner
    /// emails). Not the same as `verified_brand`.
    pub email_verified: bool,
    /// Instagram username (creators).
    #[schema(required = true)]
    pub username: Option<String>,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    /// Instagram followers (creators).
    #[schema(required = true)]
    pub followers_count: Option<i32>,
    #[schema(value_type = crate::repo::profiles::UserStatus)]
    pub status: String,
    /// Why the account is suspended (while suspended).
    #[schema(required = true)]
    pub suspended_reason: Option<String>,
    /// The account was anonymized (by the user or the owner).
    pub deleted: bool,
    /// The brand has the admin-verified badge (always `false` for creators). Not the
    /// same as `email_verified`.
    pub verified_brand: bool,
    /// Sparks balance (brands with a wallet).
    #[schema(required = true)]
    pub sparks: Option<i32>,
    /// Reviews this person received.
    pub rating: Rating,
    /// Open reports against this person.
    pub open_reports: i64,
    /// Every report against this person.
    pub reports_total: i64,
    /// The latest of: last sign-in, a change on one of their deals, a chat message
    /// they sent.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub last_active_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub last_login_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub deleted_at: Option<OffsetDateTime>,
}

impl From<PersonRow> for PlatformPerson {
    fn from(row: PersonRow) -> Self {
        let deleted = row.deleted_at.is_some();
        let display = if deleted {
            DELETED_ACCOUNT.to_owned()
        } else {
            row.brand_name
                .clone()
                .or_else(|| row.creator_display_name.clone())
                .or_else(|| row.username.clone())
                .or_else(|| row.email.clone())
                .unwrap_or_else(|| DELETED_ACCOUNT.to_owned())
        };
        Self {
            id: row.id,
            role: row.role,
            display,
            email: row.email,
            email_verified: row.email_verified_at.is_some(),
            username: row.username,
            profile_picture_url: row.profile_picture_url,
            followers_count: row.followers_count,
            status: row.status,
            suspended_reason: row.suspended_reason,
            deleted,
            verified_brand: row.brand_verified_at.is_some(),
            sparks: row.sparks,
            rating: Rating::from_totals(row.rating_count, row.rating_sum),
            open_reports: row.open_reports,
            reports_total: row.reports_total,
            last_active_at: row.last_active_at,
            last_login_at: row.last_login_at,
            created_at: row.created_at,
            deleted_at: row.deleted_at,
        }
    }
}

/// A review the person received.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformReceivedReview {
    pub id: Uuid,
    /// 1-5 stars.
    pub rating: i16,
    #[schema(required = true)]
    pub comment: Option<String>,
    pub reviewer: UserRef,
    pub deal_id: Uuid,
    pub deal_title: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

/// The person's rating and the newest reviews behind it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonRating {
    pub summary: Rating,
    /// The 10 newest reviews received.
    pub recent: Vec<PlatformReceivedReview>,
}

/// One of the person's deals.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonDeal {
    pub id: Uuid,
    pub title: String,
    pub status: DealStatus,
    /// The person's side of the deal: `brand` or `creator`.
    #[schema(example = "brand")]
    pub side: String,
    /// The other party.
    pub counterpart: UserRef,
    pub compensation: Compensation,
    /// Integer paisa; `null` for barter.
    #[schema(required = true, example = 2_500_000)]
    pub amount_paisa: Option<i64>,
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    /// Chat messages on the deal (both sides).
    pub messages: i64,
    /// Chat messages this person sent.
    pub messages_sent: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

impl PlatformPersonDeal {
    /// Builds the person's deals with one lookup for every counterpart.
    pub async fn build_many(
        db: &sqlx::PgPool,
        person: Uuid,
        rows: Vec<PersonDealRow>,
    ) -> Result<Vec<Self>, AppError> {
        let counterpart = |row: &PersonDealRow| {
            if row.brand_id == person {
                row.creator_id
            } else {
                row.brand_id
            }
        };
        let refs = UserRefs::load(db, rows.iter().map(counterpart)).await?;
        rows.into_iter()
            .map(|row| {
                let status = DealStatus::parse(&row.status)
                    .with_context(|| format!("deal {} has unknown status", row.id))?;
                let compensation = Compensation::parse(&row.compensation)
                    .with_context(|| format!("deal {} has unknown compensation", row.id))?;
                Ok(Self {
                    id: row.id,
                    side: if row.brand_id == person {
                        "brand"
                    } else {
                        "creator"
                    }
                    .to_owned(),
                    counterpart: refs.get(counterpart(&row))?,
                    title: row.title,
                    status,
                    compensation,
                    amount_paisa: row.amount_paisa,
                    deadline: row.deadline.to_string(),
                    messages: row.messages,
                    messages_sent: row.messages_sent,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                })
            })
            .collect()
    }
}

/// The person's deals: counts per status and the newest ones.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonDeals {
    pub total: i64,
    /// Offered, accepted, submitted, approved, paid or disputed: these block a deletion.
    pub open: i64,
    pub by_status: DealStatusCounts,
    /// The 10 most recently changed (all of them: `GET /platform/users/{id}/deals`).
    pub recent: Vec<PlatformPersonDeal>,
}

/// One of the person's orders. Money is integer paisa.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonOrder {
    pub id: Uuid,
    /// `spark_5`, `spark_15`, `brand_pass` or `creator_pass`.
    #[schema(example = "spark_5")]
    pub product: String,
    pub amount_paisa: i64,
    #[schema(value_type = PaymentMethodSchema)]
    pub method: String,
    #[schema(value_type = OrderStatusSchema)]
    pub status: String,
    #[schema(required = true)]
    pub failure_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub paid_at: Option<OffsetDateTime>,
}

/// The person's purchases. Money is integer paisa.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonOrders {
    pub total: i64,
    pub paid: i64,
    pub paid_paisa: i64,
    pub failed: i64,
    pub pending: i64,
    /// The 10 newest.
    pub recent: Vec<PlatformPersonOrder>,
}

/// Reports about and by the person.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonReports {
    pub open_against: i64,
    pub against_total: i64,
    pub by_total: i64,
    /// The 10 newest reports about this person.
    pub against: Vec<AdminReport>,
    /// The 10 newest reports this person filed.
    pub by: Vec<AdminReport>,
}

/// A message the owner sent to a person (stored before sending).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformOwnerMessage {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: OwnerMessageKind,
    pub subject: String,
    /// Plain text with line breaks.
    pub body: String,
    /// The verified address it was emailed to; `null` when the person had none (then
    /// it was only shown in the app) or the account was deleted since.
    #[schema(required = true, format = "email")]
    pub sent_to_email: Option<String>,
    /// The mailer accepted the email.
    pub delivered: bool,
    /// Why it was not emailed (e.g. `no verified email`, or the mail server's error).
    #[schema(required = true)]
    pub error: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

impl TryFrom<OwnerMessageRow> for PlatformOwnerMessage {
    type Error = AppError;

    fn try_from(row: OwnerMessageRow) -> Result<Self, AppError> {
        let kind = OwnerMessageKind::parse(&row.kind)
            .with_context(|| format!("owner message {} has unknown kind", row.id))?;
        Ok(Self {
            id: row.id,
            user_id: row.user_id,
            kind,
            subject: row.subject,
            body: row.body,
            sent_to_email: row.sent_to_email,
            delivered: row.delivered,
            error: row.error,
            created_at: row.created_at,
        })
    }
}

/// The owner's messages to the person.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonMessages {
    pub total: i64,
    /// The 10 newest (all of them: `GET /platform/users/{id}/messages`).
    pub recent: Vec<PlatformOwnerMessage>,
}

/// What the owner can do with the person right now.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per action, for the web"
)]
pub struct PlatformPersonActions {
    pub suspend: bool,
    pub unsuspend: bool,
    /// Give the brand the verified badge.
    pub verify: bool,
    /// Take the brand's verified badge away.
    pub unverify: bool,
    /// Delete the account (no open deals left).
    pub delete: bool,
    pub message: bool,
    /// A message would also be emailed (the person has a verified email); otherwise it
    /// is only shown in the app.
    pub message_by_email: bool,
}

/// One brand or creator in full (`GET /platform/users/{id}`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonDetail {
    pub person: PlatformPerson,
    /// Brands.
    #[schema(required = true)]
    pub brand_profile: Option<BrandProfile>,
    /// Creators.
    #[schema(required = true)]
    pub creator_profile: Option<MyCreatorProfile>,
    /// Creators (removed when the account is deleted).
    #[schema(required = true)]
    pub instagram: Option<InstagramAccount>,
    /// Passes active now.
    pub passes: Vec<Pass>,
    pub rating: PlatformPersonRating,
    pub deals: PlatformPersonDeals,
    pub orders: PlatformPersonOrders,
    pub reports: PlatformPersonReports,
    pub messages: PlatformPersonMessages,
    pub actions: PlatformPersonActions,
}

// ---------------------------------------------------------------- activity

/// One line of a person's timeline.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonEvent {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// `account`, `deal`, `message`, `review`, `order`, `report`, `moderation` or
    /// `owner_message`.
    #[schema(example = "deal")]
    pub kind: String,
    /// What happened, per kind (e.g. `accepted`, `given`, `paid`, `user.suspend`,
    /// `warning`).
    #[schema(example = "accepted")]
    pub action: String,
    /// One line in English.
    pub summary: String,
    /// The other person's page in the owner console, when there is one.
    #[schema(
        required = true,
        example = "/owner/people/0193b0c4-0000-7000-8000-000000000000"
    )]
    pub link: Option<String>,
}

/// One page of a person's timeline, newest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformPersonActivity {
    pub items: Vec<PlatformPersonEvent>,
    /// Pass as `before` for the next (older) page; `null` on the last page. Opaque.
    #[schema(required = true)]
    pub next_before: Option<String>,
}

fn money(amount: Option<i64>) -> String {
    amount.map_or_else(String::new, |paisa| format!(" ({})", Paisa::new(paisa)))
}

fn quoted(title: Option<&str>) -> String {
    format!("\"{}\"", title.unwrap_or("untitled"))
}

fn deal_step(action: &str) -> &str {
    match action {
        "accepted" => "offer accepted",
        "submitted" => "post submitted",
        "approved" => "post approved",
        "paid" => "marked paid",
        other => other,
    }
}

fn plural(count: i64, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Who did a moderation action: the owner, an admin (their email), or the system.
fn moderator(row: &EventRow, refs: &UserRefs) -> String {
    let by_owner = row
        .meta
        .as_ref()
        .and_then(|meta| meta.get("by"))
        .and_then(serde_json::Value::as_str)
        == Some("owner");
    if by_owner {
        return "the owner".to_owned();
    }
    row.other_id.and_then(|id| refs.get(id).ok()).map_or_else(
        || "the system".to_owned(),
        |user| format!("admin {}", user.display),
    )
}

fn meta_text(row: &EventRow, key: &str) -> Option<String> {
    row.meta
        .as_ref()
        .and_then(|meta| meta.get(key))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// The timeline line for `row`; `person` is whose timeline it is.
#[expect(clippy::too_many_lines, reason = "one sentence per kind of event")]
pub fn person_event(person: Uuid, row: &EventRow, refs: &UserRefs) -> PlatformPersonEvent {
    let other = row.other_id.and_then(|id| refs.get(id).ok());
    let name = other
        .as_ref()
        .map_or_else(|| "someone".to_owned(), |user| user.display.clone());
    let title = row.title.as_deref();
    let summary = match (row.kind.as_str(), row.action.as_str()) {
        ("account", "signed_up") => {
            format!("Signed up as a {}", row.detail.as_deref().unwrap_or("user"))
        }
        ("account", "last_sign_in") => "Signed in (latest sign-in)".to_owned(),
        ("deal", "offered") if row.detail.as_deref() == Some("brand") => format!(
            "Sent an offer to {name}: {}{}",
            quoted(title),
            money(row.amount_paisa)
        ),
        ("deal", "offered") => format!(
            "Got an offer from {name}: {}{}",
            quoted(title),
            money(row.amount_paisa)
        ),
        ("deal", step) => format!("Deal {} with {name}: {}", quoted(title), deal_step(step)),
        ("message", _) => format!(
            "Sent {} in deal {} with {name}",
            plural(row.count.unwrap_or(0), "chat message", "chat messages"),
            quoted(title)
        ),
        ("review", "given") => format!(
            "Rated {name} {}/5 for {}",
            row.count.unwrap_or(0),
            quoted(title)
        ),
        ("review", _) => format!(
            "Got {}/5 from {name} for {}",
            row.count.unwrap_or(0),
            quoted(title)
        ),
        ("order", "paid") => format!(
            "Paid for {} via {}{}",
            title.unwrap_or("?"),
            row.detail.as_deref().unwrap_or("?"),
            money(row.amount_paisa)
        ),
        ("order", _) => format!(
            "Payment failed for {} via {}{}",
            title.unwrap_or("?"),
            row.detail.as_deref().unwrap_or("?"),
            money(row.amount_paisa)
        ),
        ("report", "filed") => format!(
            "Reported {name} ({}), {}",
            title.unwrap_or("other").replace('_', " "),
            row.detail.as_deref().unwrap_or("open")
        ),
        ("report", _) => format!(
            "Reported by {name} ({}), {}",
            title.unwrap_or("other").replace('_', " "),
            row.detail.as_deref().unwrap_or("open")
        ),
        ("moderation", action) => {
            let by = moderator(row, refs);
            let with = |key: &str| {
                meta_text(row, key).map_or_else(String::new, |text| format!(": {text}"))
            };
            match action {
                "user.suspend" => format!("Suspended by {by}{}", with("reason")),
                "user.unsuspend" => format!("Unsuspended by {by}"),
                "brand.verify" => format!("Verified badge given by {by}"),
                "brand.unverify" => format!("Verified badge removed by {by}"),
                "user.delete" if row.other_id == Some(person) => {
                    "Deleted their own account".to_owned()
                }
                "user.delete" => format!("Account deleted by {by}{}", with("reason")),
                "sparks.adjust" => {
                    let delta = row
                        .meta
                        .as_ref()
                        .and_then(|meta| meta.get("delta"))
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    format!("Sparks {delta:+} by {by}{}", with("note"))
                }
                other => format!("{other} by {by}"),
            }
        }
        ("owner_message", kind) => {
            let label = match kind {
                "warning" => "a warning",
                "final_warning" => "a final warning",
                _ => "a message",
            };
            let delivery = if row.detail.as_deref() == Some("delivered") {
                "emailed and shown in the app"
            } else {
                "shown in the app only"
            };
            format!("The owner sent {label}: {} ({delivery})", quoted(title))
        }
        (kind, action) => format!("{kind}: {action}"),
    };
    // Only brands and creators have a people page (not admins, not the person).
    let link = other
        .filter(|user| user.id != person && matches!(user.role.as_str(), "brand" | "creator"))
        .filter(|_| row.kind != "moderation")
        .map(|user| format!("/owner/people/{}", user.id));
    PlatformPersonEvent {
        at: row.at,
        kind: row.kind.clone(),
        action: row.action.clone(),
        summary,
        link,
    }
}

// ---------------------------------------------------------------- admins

/// A moderation admin (live accounts only).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformAdmin {
    pub id: Uuid,
    #[schema(format = "email", example = "moderator@collabseal.com")]
    pub email: String,
    #[schema(value_type = crate::repo::profiles::UserStatus)]
    pub status: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub last_login_at: Option<OffsetDateTime>,
}

impl From<AdminRow> for PlatformAdmin {
    fn from(row: AdminRow) -> Self {
        Self {
            id: row.id,
            // Live admins always have an email (a `users` CHECK).
            email: row.email.unwrap_or_default(),
            status: row.status,
            created_at: row.created_at,
            last_login_at: row.last_login_at,
        }
    }
}

/// Every moderation admin, newest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlatformAdmins {
    pub items: Vec<PlatformAdmin>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(kind: &str, action: &str) -> EventRow {
        EventRow {
            at: OffsetDateTime::UNIX_EPOCH,
            kind: kind.to_owned(),
            action: action.to_owned(),
            sort_key: format!("{kind}:x"),
            title: Some("Winter lawn launch".to_owned()),
            other_id: None,
            amount_paisa: Some(2_500_000),
            count: Some(3),
            detail: Some("brand".to_owned()),
            meta: None,
        }
    }

    #[test]
    fn timeline_sentences() {
        let me = Uuid::now_v7();
        let refs = UserRefs::default();
        let line = |row: EventRow| person_event(me, &row, &refs).summary;
        assert_eq!(
            line(event("deal", "offered")),
            "Sent an offer to someone: \"Winter lawn launch\" (Rs 25,000)"
        );
        assert_eq!(
            line(EventRow {
                detail: Some("creator".into()),
                ..event("deal", "offered")
            }),
            "Got an offer from someone: \"Winter lawn launch\" (Rs 25,000)"
        );
        assert_eq!(
            line(event("deal", "accepted")),
            "Deal \"Winter lawn launch\" with someone: offer accepted"
        );
        assert_eq!(
            line(event("message", "sent")),
            "Sent 3 chat messages in deal \"Winter lawn launch\" with someone"
        );
        assert_eq!(
            line(event("review", "received")),
            "Got 3/5 from someone for \"Winter lawn launch\""
        );
        assert_eq!(
            line(EventRow {
                title: Some("spark_5".into()),
                detail: Some("jazzcash".into()),
                amount_paisa: Some(129_900),
                ..event("order", "paid")
            }),
            "Paid for spark_5 via jazzcash (Rs 1,299)"
        );
        assert_eq!(
            line(EventRow {
                title: Some("fake_followers".into()),
                detail: Some("open".into()),
                ..event("report", "received")
            }),
            "Reported by someone (fake followers), open"
        );
        assert_eq!(
            line(EventRow {
                meta: Some(serde_json::json!({"by": "owner", "reason": "Spam"})),
                ..event("moderation", "user.suspend")
            }),
            "Suspended by the owner: Spam"
        );
        assert_eq!(
            line(EventRow {
                meta: Some(serde_json::json!({})),
                ..event("moderation", "user.unsuspend")
            }),
            "Unsuspended by the system"
        );
        assert_eq!(
            line(EventRow {
                other_id: Some(me),
                ..event("moderation", "user.delete")
            }),
            "Deleted their own account"
        );
        assert_eq!(
            line(EventRow {
                title: Some("Please reply".into()),
                detail: Some("not_delivered".into()),
                ..event("owner_message", "final_warning")
            }),
            "The owner sent a final warning: \"Please reply\" (shown in the app only)"
        );
    }
}
