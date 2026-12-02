//! What the reports and admin APIs show. Parties (reporters, buyers, deal sides, audit
//! actors) are [`UserRef`] summaries loaded in one query per page.

use std::collections::HashMap;

use anyhow::Context as _;
use domain::deal::DealStatus;
use domain::moderation::{ReportReason, ReportStatus};
use domain::offer::Compensation;
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::deals::view::Deal;
use crate::error::AppError;
use crate::repo;
use crate::repo::admin::{AdminDealRow, AdminOrderRow, AdminUserRow, AuditRow, UserRefRow};
use crate::repo::orders::{OrderStatusSchema, PaymentMethodSchema, PaymentProviderSchema};
use crate::repo::profiles::{BrandProfile, InstagramAccount, MyCreatorProfile, Pass};
use crate::repo::reports::{AdminReportRow, ReportRow};

/// Shown for an anonymized account (`DELETE /me`).
const DELETED_ACCOUNT: &str = "Deleted account";

/// Who someone is, in admin lists.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct UserRef {
    pub id: Uuid,
    #[schema(value_type = crate::repo::profiles::UserRole)]
    pub role: String,
    /// Brand name, Instagram username or email; `Deleted account` once anonymized.
    #[schema(example = "Noor Threads")]
    pub display: String,
    #[schema(required = true, format = "email")]
    pub email: Option<String>,
    /// Instagram username (creators).
    #[schema(required = true)]
    pub username: Option<String>,
    #[schema(value_type = crate::repo::profiles::UserStatus)]
    pub status: String,
    /// The account was anonymized (`DELETE /me`).
    pub deleted: bool,
}

impl From<UserRefRow> for UserRef {
    fn from(row: UserRefRow) -> Self {
        let deleted = row.deleted_at.is_some();
        Self {
            id: row.id,
            role: row.role,
            display: row
                .display
                .filter(|_| !deleted)
                .unwrap_or_else(|| DELETED_ACCOUNT.to_owned()),
            email: row.email,
            username: row.username,
            status: row.status,
            deleted,
        }
    }
}

/// [`UserRef`]s by id, loaded once for a page of rows.
#[derive(Debug, Clone, Default)]
pub struct UserRefs(HashMap<Uuid, UserRef>);

impl UserRefs {
    pub async fn load(db: &PgPool, ids: impl IntoIterator<Item = Uuid>) -> Result<Self, AppError> {
        let mut ids: Vec<Uuid> = ids.into_iter().collect();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return Ok(Self::default());
        }
        let rows = repo::admin::user_refs(db, &ids).await?;
        Ok(Self(
            rows.into_iter()
                .map(|row| (row.id, UserRef::from(row)))
                .collect(),
        ))
    }

    /// The summary of `id` (every stored id references a user, so a miss is a bug).
    pub fn get(&self, id: Uuid) -> Result<UserRef, AppError> {
        self.0
            .get(&id)
            .cloned()
            .with_context(|| format!("user {id} referenced but not found"))
            .map_err(AppError::from)
    }
}

// ---------------------------------------------------------------- reports

/// A report as its author sees it (`POST /reports`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Report {
    pub id: Uuid,
    pub target_user_id: Uuid,
    #[schema(required = true)]
    pub deal_id: Option<Uuid>,
    pub reason: ReportReason,
    /// Multi-line, 10-2000 characters.
    pub details: String,
    pub status: ReportStatus,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

fn report_reason(raw: &str) -> Result<ReportReason, AppError> {
    ReportReason::parse(raw)
        .with_context(|| format!("unknown report reason {raw}"))
        .map_err(AppError::from)
}

fn report_status(raw: &str) -> Result<ReportStatus, AppError> {
    ReportStatus::parse(raw)
        .with_context(|| format!("unknown report status {raw}"))
        .map_err(AppError::from)
}

fn deal_status(raw: &str) -> Result<DealStatus, AppError> {
    DealStatus::parse(raw)
        .with_context(|| format!("unknown deal status {raw}"))
        .map_err(AppError::from)
}

impl Report {
    pub fn build(row: ReportRow) -> Result<Self, AppError> {
        Ok(Self {
            id: row.id,
            target_user_id: row.target_user_id,
            deal_id: row.deal_id,
            reason: report_reason(&row.reason)?,
            details: row.details,
            status: report_status(&row.status)?,
            created_at: row.created_at,
        })
    }
}

/// The deal a report is about.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ReportDeal {
    pub id: Uuid,
    pub title: String,
    pub status: DealStatus,
}

/// A report as admins see it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminReport {
    pub id: Uuid,
    pub status: ReportStatus,
    pub reason: ReportReason,
    /// Multi-line.
    pub details: String,
    pub reporter: UserRef,
    pub target: UserRef,
    /// The deal it is about, if any (open it with `GET /admin/deals/{id}`).
    #[schema(required = true)]
    pub deal: Option<ReportDeal>,
    /// The admin's note (admins only; the reporter is not shown it).
    #[schema(required = true)]
    pub resolution_note: Option<String>,
    /// The admin who closed it.
    #[schema(required = true)]
    pub resolved_by: Option<UserRef>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    /// When it was last changed (closed reports: when they were closed).
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

impl AdminReport {
    /// Builds a page of reports with one lookup for every party.
    pub async fn build_many(db: &PgPool, rows: Vec<AdminReportRow>) -> Result<Vec<Self>, AppError> {
        let refs = UserRefs::load(
            db,
            rows.iter().flat_map(|row| {
                [
                    Some(row.reporter_id),
                    Some(row.target_user_id),
                    row.resolved_by,
                ]
                .into_iter()
                .flatten()
            }),
        )
        .await?;
        rows.into_iter()
            .map(|row| {
                let deal = match (row.deal_id, row.deal_title, row.deal_status) {
                    (Some(id), Some(title), Some(status)) => Some(ReportDeal {
                        id,
                        title,
                        status: deal_status(&status)?,
                    }),
                    _ => None,
                };
                Ok(Self {
                    id: row.id,
                    status: report_status(&row.status)?,
                    reason: report_reason(&row.reason)?,
                    details: row.details,
                    reporter: refs.get(row.reporter_id)?,
                    target: refs.get(row.target_user_id)?,
                    deal,
                    resolution_note: row.resolution_note,
                    resolved_by: row.resolved_by.map(|id| refs.get(id)).transpose()?,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------- users

/// A user as admins see them in lists.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = AdminUser)]
pub struct AdminUserView {
    pub id: Uuid,
    #[schema(value_type = crate::repo::profiles::UserRole)]
    pub role: String,
    #[schema(required = true, format = "email")]
    pub email: Option<String>,
    /// Brand name, Instagram username or email; `Deleted account` once anonymized.
    #[schema(example = "Noor Threads")]
    pub display: String,
    /// Instagram username (creators).
    #[schema(required = true)]
    pub username: Option<String>,
    /// The creator's display name (creators).
    #[schema(required = true)]
    pub creator_name: Option<String>,
    #[schema(value_type = crate::repo::profiles::UserStatus)]
    pub status: String,
    /// Why the account is suspended (while suspended).
    #[schema(required = true)]
    pub suspended_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub email_verified_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub last_login_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    /// Set once the account was anonymized (`DELETE /me`).
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub deleted_at: Option<OffsetDateTime>,
    /// Sparks balance (brands; `null` without a wallet).
    #[schema(required = true, example = 20)]
    pub sparks: Option<i32>,
    /// The brand has the admin-verified badge (always `false` for other roles).
    pub verified_brand: bool,
}

impl From<AdminUserRow> for AdminUserView {
    fn from(row: AdminUserRow) -> Self {
        let display = if row.deleted_at.is_some() {
            DELETED_ACCOUNT.to_owned()
        } else {
            row.brand_name
                .clone()
                .or_else(|| row.username.clone())
                .or_else(|| row.email.clone())
                .unwrap_or_else(|| DELETED_ACCOUNT.to_owned())
        };
        Self {
            id: row.id,
            role: row.role,
            email: row.email,
            display,
            username: row.username,
            creator_name: row.creator_display_name,
            status: row.status,
            suspended_reason: row.suspended_reason,
            email_verified_at: row.email_verified_at,
            last_login_at: row.last_login_at,
            created_at: row.created_at,
            deleted_at: row.deleted_at,
            sparks: row.sparks,
            verified_brand: row.brand_verified_at.is_some(),
        }
    }
}

/// A user's deals per group (as brand or creator).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct AdminDealCounts {
    pub total: i64,
    /// `offered`.
    pub offers: i64,
    /// `accepted` to `paid`, and `disputed`.
    pub active: i64,
    /// Every closed status.
    pub closed: i64,
    pub disputed: i64,
    pub completed: i64,
}

/// One user in full (`GET /admin/users/{id}`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminUserDetail {
    pub user: AdminUserView,
    /// Brands.
    #[schema(required = true)]
    pub brand_profile: Option<BrandProfile>,
    /// Creators.
    #[schema(required = true)]
    pub creator_profile: Option<MyCreatorProfile>,
    /// Creators.
    #[schema(required = true)]
    pub instagram: Option<InstagramAccount>,
    /// Passes active now.
    pub passes: Vec<Pass>,
    pub deal_counts: AdminDealCounts,
    /// Open reports about this user.
    pub open_reports_against: i64,
    /// The 10 newest reports about this user.
    pub reports_against: Vec<AdminReport>,
    /// The 10 newest reports this user filed.
    pub reports_by: Vec<AdminReport>,
    /// The 10 newest audit entries about this user (target `user`).
    pub recent_audit: Vec<AuditEntry>,
}

/// The result of a Spark adjustment.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct SparksAdjusted {
    pub user_id: Uuid,
    /// What was added (positive) or removed (negative).
    #[schema(example = 5)]
    pub delta: i32,
    /// The new balance.
    #[schema(example = 25)]
    pub sparks: i32,
}

// ---------------------------------------------------------------- orders

/// An order as admins see it. Amounts are integer paisa.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminOrder {
    pub id: Uuid,
    pub buyer: UserRef,
    /// Product id (`spark_5`, `spark_15`, `brand_pass`, `creator_pass`).
    #[schema(example = "spark_5")]
    pub product: String,
    #[schema(example = 49_900)]
    pub amount_paisa: i64,
    #[schema(value_type = PaymentMethodSchema)]
    pub method: String,
    #[schema(value_type = PaymentProviderSchema)]
    pub provider: String,
    #[schema(value_type = OrderStatusSchema)]
    pub status: String,
    /// The provider's transaction id (paid orders).
    #[schema(required = true)]
    pub provider_txn_id: Option<String>,
    #[schema(required = true)]
    pub failure_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub paid_at: Option<OffsetDateTime>,
}

impl AdminOrder {
    pub async fn build_many(db: &PgPool, rows: Vec<AdminOrderRow>) -> Result<Vec<Self>, AppError> {
        let refs = UserRefs::load(db, rows.iter().map(|row| row.user_id)).await?;
        rows.into_iter()
            .map(|row| {
                Ok(Self {
                    id: row.id,
                    buyer: refs.get(row.user_id)?,
                    product: row.product,
                    amount_paisa: row.amount_paisa,
                    method: row.method,
                    provider: row.provider,
                    status: row.status,
                    provider_txn_id: row.provider_txn_id,
                    failure_reason: row.failure_reason,
                    created_at: row.created_at,
                    paid_at: row.paid_at,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------- deals

/// A deal in the admin list.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminDeal {
    pub id: Uuid,
    pub title: String,
    pub status: DealStatus,
    pub brand: UserRef,
    pub creator: UserRef,
    #[schema(required = true)]
    pub campaign_id: Option<Uuid>,
    pub compensation: Compensation,
    /// Integer paisa; `null` for barter.
    #[schema(required = true, example = 2_500_000)]
    pub amount_paisa: Option<i64>,
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    #[schema(format = Date, example = "2026-12-30")]
    pub payment_due: String,
    /// Why a party opened a dispute.
    #[schema(required = true)]
    pub dispute_reason: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub disputed_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(required = true, value_type = Option<String>, format = DateTime)]
    pub closed_at: Option<OffsetDateTime>,
}

impl AdminDeal {
    pub async fn build_many(db: &PgPool, rows: Vec<AdminDealRow>) -> Result<Vec<Self>, AppError> {
        let refs = UserRefs::load(
            db,
            rows.iter().flat_map(|row| [row.brand_id, row.creator_id]),
        )
        .await?;
        rows.into_iter()
            .map(|row| {
                let compensation = Compensation::parse(&row.compensation)
                    .with_context(|| format!("deal {} has unknown compensation", row.id))?;
                Ok(Self {
                    id: row.id,
                    title: row.title,
                    status: deal_status(&row.status)?,
                    brand: refs.get(row.brand_id)?,
                    creator: refs.get(row.creator_id)?,
                    campaign_id: row.campaign_id,
                    compensation,
                    amount_paisa: row.amount_paisa,
                    deadline: row.deadline.to_string(),
                    payment_due: row.payment_due.to_string(),
                    dispute_reason: row.dispute_reason,
                    created_at: row.created_at,
                    updated_at: row.updated_at,
                    disputed_at: row.disputed_at,
                    closed_at: row.closed_at,
                })
            })
            .collect()
    }
}

/// One deal in full for admins (`GET /admin/deals/{id}`).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AdminDealDetail {
    /// The deal as its brand sees it, except that `allowed_actions` is empty and
    /// `can_review` is `false` (`viewer_role` is `brand` and means nothing here).
    pub deal: Deal,
    /// Chat messages so far.
    pub messages_count: i64,
    /// Reports about this deal, newest first.
    pub reports: Vec<AdminReport>,
    /// `POST /admin/deals/{id}/resolve` is possible (the deal is `disputed`).
    pub can_resolve: bool,
}

// ---------------------------------------------------------------- audit

/// One `audit_log` entry.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AuditEntry {
    pub id: Uuid,
    /// Who did it; `null` for the platform owner (see `by_owner`), the CLI and
    /// background jobs.
    #[schema(required = true)]
    pub actor: Option<UserRef>,
    /// The platform owner did it from the owner console (`actor` is `null`).
    pub by_owner: bool,
    /// e.g. `user.suspend`, `report.create`, `deal.resolve`, `admin.create`.
    #[schema(example = "user.suspend")]
    pub action: String,
    /// `user`, `report`, `deal`, ….
    #[schema(required = true, example = "user")]
    pub target_type: Option<String>,
    #[schema(required = true)]
    pub target_id: Option<Uuid>,
    /// The target account when `target_type` is `user`.
    #[schema(required = true)]
    pub target_user: Option<UserRef>,
    /// Details of the action (reason, note, delta, …).
    #[schema(value_type = Object)]
    pub meta: serde_json::Value,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

impl AuditEntry {
    pub async fn build_many(db: &PgPool, rows: Vec<AuditRow>) -> Result<Vec<Self>, AppError> {
        let user_target = |row: &AuditRow| {
            row.target_id
                .filter(|_| row.target_type.as_deref() == Some("user"))
        };
        let refs = UserRefs::load(
            db,
            rows.iter()
                .flat_map(|row| [row.actor_id, user_target(row)].into_iter().flatten()),
        )
        .await?;
        rows.into_iter()
            .map(|row| {
                let target_user = user_target(&row).map(|id| refs.get(id)).transpose()?;
                let by_owner = row.actor_id.is_none()
                    && row.meta.get("by").and_then(serde_json::Value::as_str) == Some("owner");
                Ok(Self {
                    id: row.id,
                    actor: row.actor_id.map(|id| refs.get(id)).transpose()?,
                    by_owner,
                    action: row.action,
                    target_type: row.target_type,
                    target_id: row.target_id,
                    target_user,
                    meta: row.meta,
                    created_at: row.created_at,
                })
            })
            .collect()
    }
}

// ---------------------------------------------------------------- stats

/// Accounts (anonymized ones only in `deleted`).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct UserStats {
    pub total: i64,
    pub creators: i64,
    pub brands: i64,
    pub admins: i64,
    pub active: i64,
    pub suspended: i64,
    /// Anonymized (`DELETE /me`).
    pub deleted: i64,
    /// Signed up in the last 7 days.
    pub new_7d: i64,
    /// Signed up in the last 30 days.
    pub new_30d: i64,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct BrandStats {
    /// With the verified badge.
    pub verified: i64,
    /// Waiting for verification.
    pub unverified: i64,
}

/// Deals per status (every status is present).
#[derive(Debug, Clone, Copy, Default, Serialize, ToSchema)]
pub struct DealStatusCounts {
    pub offered: i64,
    pub accepted: i64,
    pub submitted: i64,
    pub approved: i64,
    pub paid: i64,
    pub completed: i64,
    pub declined: i64,
    pub withdrawn: i64,
    pub cancelled: i64,
    pub expired: i64,
    pub disputed: i64,
}

impl DealStatusCounts {
    pub fn from_rows(rows: &[(String, i64)]) -> Self {
        let mut counts = Self::default();
        for (status, count) in rows {
            let Some(status) = DealStatus::parse(status) else {
                continue;
            };
            let slot = match status {
                DealStatus::Offered => &mut counts.offered,
                DealStatus::Accepted => &mut counts.accepted,
                DealStatus::Submitted => &mut counts.submitted,
                DealStatus::Approved => &mut counts.approved,
                DealStatus::Paid => &mut counts.paid,
                DealStatus::Completed => &mut counts.completed,
                DealStatus::Declined => &mut counts.declined,
                DealStatus::Withdrawn => &mut counts.withdrawn,
                DealStatus::Cancelled => &mut counts.cancelled,
                DealStatus::Expired => &mut counts.expired,
                DealStatus::Disputed => &mut counts.disputed,
            };
            *slot += count;
        }
        counts
    }

    pub const fn total(&self) -> i64 {
        self.offered
            + self.accepted
            + self.submitted
            + self.approved
            + self.paid
            + self.completed
            + self.declined
            + self.withdrawn
            + self.cancelled
            + self.expired
            + self.disputed
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct DealStats {
    pub total: i64,
    /// Waiting for an admin (`POST /admin/deals/{id}/resolve`).
    pub disputed: i64,
    pub by_status: DealStatusCounts,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct ReportStats {
    pub open: i64,
    pub total: i64,
}

/// Paid orders. Money is integer paisa.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct OrderStats {
    /// Orders paid in the last 30 days.
    pub paid_30d: i64,
    /// Checkouts not finished yet.
    pub pending: i64,
    #[schema(example = 1_299_000)]
    pub revenue_paisa_30d: i64,
    #[schema(example = 4_899_000)]
    pub revenue_paisa_all_time: i64,
}

/// Platform totals (`GET /admin/stats`).
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct AdminStats {
    pub users: UserStats,
    pub brands: BrandStats,
    pub deals: DealStats,
    pub reports: ReportStats,
    pub orders: OrderStats,
    /// Sum of every wallet.
    pub sparks_in_circulation: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub generated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deal_status_counts_cover_every_status() {
        let rows: Vec<(String, i64)> = DealStatus::ALL
            .iter()
            .enumerate()
            .map(|(i, status)| (status.as_str().to_owned(), i64::try_from(i + 1).unwrap()))
            .chain([("mystery".to_owned(), 100)])
            .collect();
        let counts = DealStatusCounts::from_rows(&rows);
        assert_eq!(counts.offered, 1);
        assert_eq!(counts.disputed, 11);
        assert_eq!(counts.total(), (1..=11).sum::<i64>());
    }
}
