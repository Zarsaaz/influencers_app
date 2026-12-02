//! Reports and admin moderation (SPEC §1, §8, §9): users report each other; admins
//! suspend accounts, verify brands, adjust Sparks and close reports. Dispute
//! resolution lives with the other deal transitions (`deals::resolve_dispute`).
//!
//! Every write is one transaction that also appends its `audit_log` entry, so an
//! admin action and its audit row commit (or roll back) together.

pub mod view;

use domain::moderation::{ReportFields, ReportResolution, SparksAdjustment};
use domain::{AccountStatus, Role, ValidationErrors};
use serde_json::json;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::deals::view::{DealSide, deal_path};
use crate::deals::{name_of, truncate};
use crate::error::{AppError, Conflict};
use crate::repo;
use crate::repo::admin::LockedUser;
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::reports::{NewReport, ReportRow};
use crate::repo::sparks::{LedgerEntry, LedgerReason};
use crate::state::AppState;

// ---------------------------------------------------------------- reports

/// A 422 with one field error.
fn field_error(field: &str, message: &str) -> AppError {
    let mut errors = ValidationErrors::new();
    errors.push(field, message);
    AppError::Validation(errors)
}

/// Stores `reporter`'s report about `target_user_id` (optionally about one of their
/// deals) and its audit entry.
///
/// 422 on `target_user_id` for the reporter themselves or an account that is not a live
/// brand or creator; 404 when `deal_id` is not one of the reporter's deals; 422 on
/// `deal_id` when the target is not the other party of that deal; 409
/// `duplicate_report` while the same report is still open.
pub async fn create_report(
    state: &AppState,
    reporter: &AuthUser,
    target_user_id: Uuid,
    deal_id: Option<Uuid>,
    fields: &ReportFields,
) -> Result<ReportRow, AppError> {
    if target_user_id == reporter.id {
        return Err(field_error("target_user_id", "You can't report yourself."));
    }
    let target = repo::users::session_account(&state.db, target_user_id).await?;
    let reportable = target.is_some_and(|target| {
        target.deleted_at.is_none()
            && matches!(target.role.parse::<Role>(), Ok(Role::Brand | Role::Creator))
    });
    if !reportable {
        return Err(field_error(
            "target_user_id",
            "There is no brand or creator with this id.",
        ));
    }
    if let Some(deal_id) = deal_id {
        let parties = repo::deals::find_for_party(&state.db, deal_id, reporter.id)
            .await?
            .ok_or(AppError::NotFound)?;
        if parties.brand_id != target_user_id && parties.creator_id != target_user_id {
            return Err(field_error(
                "deal_id",
                "This deal is not between you and the account you are reporting.",
            ));
        }
    }

    let mut tx = state.db.begin().await?;
    let row = repo::reports::insert(
        &mut *tx,
        &NewReport {
            id: Uuid::now_v7(),
            reporter_id: reporter.id,
            target_user_id,
            deal_id,
            reason: fields.reason.as_str(),
            details: &fields.details,
        },
    )
    .await?
    .ok_or(AppError::Conflict(Conflict::DuplicateReport))?;
    repo::audit::record(
        &mut *tx,
        Some(reporter.id),
        "report.create",
        Some(("report", row.id)),
        &json!({
            "target_user_id": target_user_id,
            "deal_id": deal_id,
            "reason": fields.reason.as_str(),
        }),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(report_id = %row.id, reason = fields.reason.as_str(), "report filed");
    Ok(row)
}

/// Closes an open report (resolved or dismissed), records who did it, and tells the
/// reporter it was reviewed (without the admin's note, which stays internal).
///
/// 404 for an unknown report; 409 `invalid_state` when it is no longer open.
pub async fn resolve_report(
    state: &AppState,
    admin: &AuthUser,
    report_id: Uuid,
    resolution: &ReportResolution,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let report = repo::reports::lock(&mut tx, report_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if report.status != "open" {
        return Err(AppError::Conflict(Conflict::ReportClosed));
    }
    let status = resolution.outcome.status();
    repo::reports::close(
        &mut tx,
        report.id,
        status.as_str(),
        &resolution.note,
        admin.id,
    )
    .await?;
    repo::audit::record(
        &mut *tx,
        Some(admin.id),
        "report.resolve",
        Some(("report", report.id)),
        &json!({
            "status": status.as_str(),
            "note": resolution.note,
            "target_user_id": report.target_user_id,
        }),
    )
    .await?;

    let target = repo::users::contact(&mut *tx, report.target_user_id).await?;
    let target_name = name_of(target.as_ref(), "the account you reported");
    let deal = match report.deal_id {
        Some(deal_id) => repo::deals::find_for_party(&mut *tx, deal_id, report.reporter_id).await?,
        None => None,
    };
    let (kind, outcome) = match resolution.outcome {
        domain::moderation::ReportOutcome::Resolved => {
            ("report_resolved", "We looked into it and took action.")
        }
        domain::moderation::ReportOutcome::Dismissed => (
            "report_dismissed",
            "We looked into it and found no rule was broken this time.",
        ),
    };
    let link = deal
        .as_ref()
        .map(|deal| deal_path(DealSide::of(report.reporter_id, deal.brand_id), deal.id));
    let params = NotificationParams {
        other_party: Some(target_name.clone()),
        deal_title: deal.as_ref().map(|deal| deal.title.clone()),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: report.reporter_id,
            kind,
            title: "We reviewed your report",
            body: &truncate(
                &format!("Thanks for reporting {target_name}. {outcome}"),
                2000,
            ),
            link: link.as_deref(),
            params: Some(&params),
        },
    )
    .await?;
    tx.commit().await?;
    tracing::info!(report_id = %report.id, status = status.as_str(), "report closed");
    Ok(())
}

// ---------------------------------------------------------------- accounts

/// Who changes an account: an admin (with their own session) or the platform owner
/// (the owner console, which has no user row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Actor {
    Admin(Uuid),
    Owner,
}

impl Actor {
    /// `audit_log.actor_id`: the admin, or `NULL` for the owner.
    pub const fn id(self) -> Option<Uuid> {
        match self {
            Self::Admin(id) => Some(id),
            Self::Owner => None,
        }
    }

    /// The audit `meta`, with `"by": "owner"` added for the owner (so the audit log can
    /// tell the owner from the CLI and background jobs, which also have no actor).
    pub fn meta(self, mut meta: serde_json::Value) -> serde_json::Value {
        if self == Self::Owner
            && let Some(fields) = meta.as_object_mut()
        {
            fields.insert("by".to_owned(), json!("owner"));
        }
        meta
    }
}

/// Locks a live (not anonymized) account, or 404.
async fn lock_live_user(
    conn: &mut sqlx::PgConnection,
    user_id: Uuid,
) -> Result<LockedUser, AppError> {
    repo::admin::lock_user(conn, user_id)
        .await?
        .filter(|user| user.deleted_at.is_none())
        .ok_or(AppError::NotFound)
}

fn status_of(user: &LockedUser) -> Result<AccountStatus, AppError> {
    user.status
        .parse::<AccountStatus>()
        .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))
}

/// Suspends an account (SPEC §1): status `suspended` with `reason`. Nobody can suspend
/// an admin (nor can an admin suspend themselves).
///
/// Sessions are not revoked here: the session extractor answers 403
/// `account_suspended` to every one of them (and deletes it), so an open browser
/// shows why it was signed out. [`unsuspend`] revokes them all.
///
/// 404 for an unknown or anonymized account; 409 `invalid_state` for an admin target
/// or an account that is already suspended.
pub async fn suspend(
    state: &AppState,
    actor: Actor,
    user_id: Uuid,
    reason: &str,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let user = lock_live_user(&mut tx, user_id).await?;
    if actor.id() == Some(user.id) || user.role == Role::Admin.as_str() {
        return Err(AppError::Conflict(Conflict::AdminTarget));
    }
    if status_of(&user)? == AccountStatus::Suspended {
        return Err(AppError::Conflict(Conflict::AccountState));
    }
    repo::admin::suspend(&mut tx, user.id, reason).await?;
    repo::audit::record(
        &mut *tx,
        actor.id(),
        "user.suspend",
        Some(("user", user.id)),
        &actor.meta(json!({"reason": reason, "role": user.role})),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "account suspended");
    Ok(())
}

/// Makes a suspended account active again. Every session from before this moment
/// (from before or during the suspension) is revoked, in the database
/// (`sessions_valid_after`, which holds even if Redis lost the session set) and then in
/// Redis, so the user signs in afresh.
///
/// 404 for an unknown or anonymized account; 409 `invalid_state` when it is not
/// suspended.
pub async fn unsuspend(state: &AppState, actor: Actor, user_id: Uuid) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let user = lock_live_user(&mut tx, user_id).await?;
    if status_of(&user)? != AccountStatus::Suspended {
        return Err(AppError::Conflict(Conflict::AccountState));
    }
    repo::admin::unsuspend(&mut tx, user.id).await?;
    repo::users::revoke_sessions(
        &mut *tx,
        user.id,
        crate::auth::session::revocation_instant(),
    )
    .await?;
    repo::audit::record(
        &mut *tx,
        actor.id(),
        "user.unsuspend",
        Some(("user", user.id)),
        &actor.meta(json!({"role": user.role})),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, "account unsuspended");
    // The fast path; `sessions_valid_after` already refuses them if this fails.
    if let Err(error) = state.sessions.revoke_all(user.id).await {
        tracing::warn!(user_id = %user.id, %error, "could not revoke sessions after unsuspension");
    }
    Ok(())
}

/// Gives (`verified`) or takes away a brand's verified badge. Idempotent: a brand
/// already in that state is left alone (no audit entry, no notification). Verifying
/// notifies the brand.
///
/// 404 when `brand_id` is not a live brand.
pub async fn set_brand_verified(
    state: &AppState,
    actor: Actor,
    brand_id: Uuid,
    verified: bool,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let badge = repo::admin::lock_brand_badge(&mut tx, brand_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if badge.is_some() == verified {
        return Ok(());
    }
    let action = if verified {
        repo::brands::mark_verified(&mut *tx, brand_id).await?;
        repo::notifications::insert(
            &mut *tx,
            &NewNotification {
                user_id: brand_id,
                kind: "brand_verified",
                title: "Your brand is verified",
                body: "Creators now see the verified badge on your profile, offers and campaigns.",
                link: Some("/brand/profile"),
                params: None,
            },
        )
        .await?;
        "brand.verify"
    } else {
        repo::admin::clear_brand_badge(&mut tx, brand_id).await?;
        "brand.unverify"
    };
    repo::audit::record(
        &mut *tx,
        actor.id(),
        action,
        Some(("user", brand_id)),
        &actor.meta(json!({})),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %brand_id, verified, "brand badge changed");
    Ok(())
}

/// Adds or removes Sparks (`admin_adjust` ledger row + wallet, one transaction) and
/// returns the new balance. Only brands have Sparks.
///
/// 404 for an unknown or anonymized account; 422 on `delta` for creators and admins;
/// 409 `insufficient_sparks` when the balance would go below zero.
pub async fn adjust_sparks(
    state: &AppState,
    admin: &AuthUser,
    user_id: Uuid,
    adjustment: &SparksAdjustment,
) -> Result<i32, AppError> {
    let mut tx = state.db.begin().await?;
    let user = lock_live_user(&mut tx, user_id).await?;
    if user.role != Role::Brand.as_str() {
        return Err(field_error(
            "delta",
            "Only brands have Sparks; this account is not a brand.",
        ));
    }
    let recorded = repo::sparks::record(
        &mut tx,
        &LedgerEntry {
            user_id: user.id,
            delta: adjustment.delta,
            reason: LedgerReason::AdminAdjust,
            reference: None,
            note: Some(&adjustment.note),
        },
    )
    .await;
    let balance = match recorded {
        Ok(balance) => balance,
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("wallets_sparks_not_negative") =>
        {
            return Err(AppError::Conflict(Conflict::BalanceTooLow));
        }
        Err(error) => return Err(error.into()),
    };
    repo::audit::record(
        &mut *tx,
        Some(admin.id),
        "sparks.adjust",
        Some(("user", user.id)),
        &json!({"delta": adjustment.delta, "note": adjustment.note, "balance": balance}),
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.id, delta = adjustment.delta, balance, "sparks adjusted");
    Ok(balance)
}
