//! Messages from the platform owner to a brand or creator (owner console, C11).
//!
//! The message is stored first (with its in-app notification and audit entry, in one
//! transaction), so there is always a record, e.g. of the warnings before a
//! suspension. Then, if the person has a verified email, it is emailed right away
//! (bounded by [`SEND_TIMEOUT`]) and the outcome is stored on the row: `delivered`, or
//! the mailer's error. Without a verified email the row says `no verified email` and
//! the person still sees the message in the app.

use std::time::Duration;

use domain::Email;
use domain::owner::OwnerMessage;
use serde_json::json;
use uuid::Uuid;

use crate::deals::truncate;
use crate::emails::{self, EmailContext};
use crate::error::AppError;
use crate::moderation::Actor;
use crate::repo;
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::owner_messages::{NewOwnerMessage, OwnerMessageRow};
use crate::repo::people::PersonRow;
use crate::state::AppState;

/// Upper bound for the email delivery the owner waits for.
pub const SEND_TIMEOUT: Duration = Duration::from_secs(20);

/// Stored as `error` when there is no address to email.
pub const NO_VERIFIED_EMAIL: &str = "no verified email";

/// The in-app notification kind.
pub const NOTIFICATION_KIND: &str = "platform_message";

/// Stores, notifies and (when possible) emails `message` to `person`, a live brand or
/// creator. Returns the stored row with the delivery outcome.
pub async fn send(
    state: &AppState,
    person: &PersonRow,
    message: &OwnerMessage,
) -> Result<OwnerMessageRow, AppError> {
    let to = person
        .email
        .as_deref()
        .filter(|_| person.email_verified_at.is_some())
        .and_then(|email| Email::parse(email).ok());
    let id = Uuid::now_v7();

    let mut tx = state.db.begin().await?;
    let row = repo::owner_messages::insert(
        &mut *tx,
        &NewOwnerMessage {
            id,
            user_id: person.id,
            kind: message.kind.as_str(),
            subject: &message.subject,
            body: &message.body,
            sent_to_email: to.as_ref().map(Email::as_str),
            error: to.is_none().then_some(NO_VERIFIED_EMAIL),
        },
    )
    .await?;
    let params = NotificationParams {
        message_kind: Some(message.kind),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: person.id,
            kind: NOTIFICATION_KIND,
            title: &message.subject,
            body: &truncate(&message.body, 2000),
            link: None,
            params: Some(&params),
        },
    )
    .await?;
    repo::audit::record(
        &mut *tx,
        Actor::Owner.id(),
        "user.message",
        Some(("user", person.id)),
        &Actor::Owner.meta(json!({
            "message_id": id,
            "kind": message.kind.as_str(),
            "subject": message.subject,
            "emailed": to.is_some(),
        })),
    )
    .await?;
    tx.commit().await?;

    let Some(to) = to else {
        tracing::info!(user_id = %person.id, "owner message stored (no verified email)");
        return Ok(row);
    };
    let product = emails::product_name(&state.config);
    let site = state.config.app_url("");
    let name = person
        .brand_name
        .as_deref()
        .or(person.creator_display_name.as_deref());
    let email = emails::owner_message(
        &EmailContext {
            to: &to,
            name,
            product: &product,
            site: site.trim_end_matches('/'),
        },
        message.kind,
        &message.subject,
        &message.body,
    );
    let error = match tokio::time::timeout(SEND_TIMEOUT, state.mailer.send(email)).await {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(truncate(&error.to_string(), 500)),
        Err(_) => Some(format!("timed out after {} s", SEND_TIMEOUT.as_secs())),
    };
    match &error {
        None => tracing::info!(user_id = %person.id, email.kind = "owner_message", "email sent"),
        Some(error) => {
            tracing::warn!(user_id = %person.id, %error, "owner message email failed");
        }
    }
    repo::owner_messages::set_outcome(&state.db, row.id, error.as_deref()).await?;
    Ok(OwnerMessageRow {
        delivered: error.is_none(),
        error,
        ..row
    })
}
