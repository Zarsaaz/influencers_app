//! Deleting an account: your own (`DELETE /me`, SPEC §9) or, from the owner console, a
//! brand's or creator's (`DELETE /platform/users/{id}`).
//!
//! The row is never hard-deleted: deals, messages, reviews, orders and the Sparks ledger
//! stay for the other party (and the books), shown as "Deleted account" / "Deleted
//! brand". Everything that identifies the person goes, in one transaction:
//!
//! - credentials: email, password and email verification (so it can never sign in);
//! - the profile's personal parts (creator: name, bio, rates, scores; brand: name,
//!   website, Instagram handle, about, verified badge);
//! - all Instagram data: the account row (incl. the encrypted token), recent media and
//!   daily snapshots, so the same Instagram account can later start over as a new
//!   creator;
//! - notifications and email tokens;
//! - the address on the owner's messages to them (the messages stay as a record);
//! - the brand's open campaigns are closed.
//!
//! Every session is revoked (`sessions_valid_after`, then Redis), and the change is
//! written to `audit_log` (`user.delete`, the user as actor; for the owner no actor and
//! `meta.by = "owner"` with the reason).
//!
//! An account with open deals (offered, accepted, submitted, approved, paid or
//! disputed, on either side) can't be deleted: 409 `active_deals`. The account row is
//! locked first, and the offer path locks the creator's row (`FOR SHARE`) while placing
//! an offer, so an offer and a deletion can't cross.

use domain::Role;
use domain::deal::DealStatus;
use serde_json::json;
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::auth::session::revocation_instant;
use crate::error::{AppError, Conflict};
use crate::moderation::Actor;
use crate::repo;
use crate::state::AppState;

/// Statuses that block a deletion: every status that is not final.
pub fn open_deal_statuses() -> Vec<String> {
    DealStatus::ALL
        .into_iter()
        .filter(|status| !status.is_terminal())
        .map(|status| status.as_str().to_owned())
        .collect()
}

/// Who deletes an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeletedBy<'a> {
    /// The user themselves (`DELETE /me`).
    Themselves,
    /// The platform owner (owner console), with the reason kept in the audit log.
    Owner { reason: &'a str },
}

/// Anonymizes `user`'s own account (see the module docs). The caller has already
/// checked the password or confirmation.
///
/// 401 `unauthenticated` when the account is already gone; 409 `active_deals` while it
/// has open deals.
pub async fn delete_account(state: &AppState, user: &AuthUser) -> Result<(), AppError> {
    anonymize(state, user.id, DeletedBy::Themselves).await
}

/// The owner deletes a brand or creator account: the same anonymization as
/// `DELETE /me`, audited with no actor and `meta.by = "owner"`.
///
/// 404 for an unknown, already deleted or admin account; 409 `active_deals` (with the
/// count) while it has open deals.
pub async fn delete_by_owner(
    state: &AppState,
    user_id: Uuid,
    reason: &str,
) -> Result<(), AppError> {
    anonymize(state, user_id, DeletedBy::Owner { reason }).await
}

async fn anonymize(state: &AppState, user_id: Uuid, by: DeletedBy<'_>) -> Result<(), AppError> {
    let gone = || match by {
        DeletedBy::Themselves => AppError::Unauthenticated,
        DeletedBy::Owner { .. } => AppError::NotFound,
    };
    let mut tx = state.db.begin().await?;
    let row = repo::admin::lock_user(&mut tx, user_id)
        .await?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(gone)?;
    let role: Role = row.role.parse().map_err(anyhow::Error::new)?;
    if role == Role::Admin && by != DeletedBy::Themselves {
        // Admins are removed on the owner's Admins page, never here.
        return Err(AppError::NotFound);
    }
    let open = repo::accounts::count_deals_in(&mut *tx, user_id, &open_deal_statuses()).await?;
    if open > 0 {
        return Err(match by {
            DeletedBy::Themselves => AppError::Conflict(Conflict::ActiveDeals),
            DeletedBy::Owner { .. } => AppError::OpenDeals(open),
        });
    }

    let closed_campaigns = match role {
        Role::Brand => {
            let closed = repo::accounts::close_open_campaigns(&mut *tx, user_id).await?;
            repo::accounts::anonymize_brand_profile(&mut *tx, user_id).await?;
            closed
        }
        Role::Creator => {
            repo::accounts::anonymize_creator_profile(&mut *tx, user_id).await?;
            repo::instagram::detach_account(&mut *tx, user_id).await?;
            0
        }
        // `DELETE /me` refuses admins; nothing to anonymize beyond the user row.
        Role::Admin => 0,
    };
    repo::accounts::anonymize_user(&mut *tx, user_id, revocation_instant()).await?;
    let notifications = repo::accounts::delete_notifications(&mut *tx, user_id).await?;
    repo::accounts::delete_email_tokens(&mut *tx, user_id).await?;
    // The owner's messages stay as a record, without the address they went to.
    repo::owner_messages::forget_address(&mut *tx, user_id).await?;
    let meta = json!({
        "role": role.as_str(),
        "closed_campaigns": closed_campaigns,
        "deleted_notifications": notifications,
    });
    let (actor, meta) = match by {
        DeletedBy::Themselves => (Some(user_id), meta),
        DeletedBy::Owner { reason } => {
            let mut meta = Actor::Owner.meta(meta);
            meta["reason"] = json!(reason);
            (None, meta)
        }
    };
    repo::audit::record(
        &mut *tx,
        actor,
        "user.delete",
        Some(("user", user_id)),
        &meta,
    )
    .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user_id, role = role.as_str(), by_owner = actor.is_none(), "account deleted");

    // The fast path; `deleted_at` and `sessions_valid_after` already refuse them.
    if let Err(error) = state.sessions.revoke_all(user_id).await {
        tracing::warn!(user_id = %user_id, %error, "could not revoke sessions after account deletion");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_statuses_are_the_non_final_ones() {
        assert_eq!(
            open_deal_statuses(),
            [
                "offered",
                "accepted",
                "submitted",
                "approved",
                "paid",
                "disputed"
            ]
        );
    }
}
