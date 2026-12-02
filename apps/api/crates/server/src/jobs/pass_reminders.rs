//! `pass_reminders` (daily): owners of active passes that end within 3 days get one
//! reminder per pass end date: an in-app notification, plus an email (English and Roman
//! Urdu) when their email is verified. `passes.reminded_at` makes it once only;
//! extending a pass clears it, so the new end date is reminded again.

use anyhow::bail;
use domain::Email;
use domain::calendar::{display_karachi_date, karachi_date};

use super::JobReport;
use crate::billing::pass_name;
use crate::emails::{self, EmailContext, ExpiringPass};
use crate::repo;
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::passes::{DueReminder, PassKind};
use crate::state::AppState;

/// Remind this many days before a pass ends.
pub const REMIND_WITHIN_DAYS: i32 = 3;
/// Passes per run (the rest wait for the next run).
pub const BATCH: i64 = 500;

pub async fn run(state: &AppState, report: &mut JobReport) -> anyhow::Result<()> {
    let due = repo::passes::due_for_reminder(&state.db, REMIND_WITHIN_DAYS, BATCH).await?;
    for pass in due {
        report.processed += 1;
        match remind(state, &pass).await {
            Ok(true) => report.succeeded += 1,
            // Another run claimed it in the meantime.
            Ok(false) => {}
            Err(error) => {
                report.failed += 1;
                tracing::warn!(pass_id = %pass.pass_id, error = format!("{error:#}"), "pass reminder failed");
            }
        }
    }
    Ok(())
}

/// Sends one reminder; `false` if it was already sent.
async fn remind(state: &AppState, pass: &DueReminder) -> anyhow::Result<bool> {
    let (kind, which) = match pass.kind.as_str() {
        "brand_pass" => (PassKind::BrandPass, ExpiringPass::Brand),
        "creator_pass" => (PassKind::CreatorPass, ExpiringPass::Creator),
        other => bail!("unknown pass kind {other}"),
    };
    let name = pass_name(kind);
    let ends_on = display_karachi_date(pass.ends_at);
    let area = if pass.role == "creator" {
        "creator"
    } else {
        "brand"
    };
    let link = format!("/{area}/billing");

    let mut tx = state.db.begin().await?;
    if !repo::passes::mark_reminded(&mut tx, pass.pass_id).await? {
        return Ok(false);
    }
    let title = format!("Your {name} ends soon");
    let body = format!(
        "Your {name} ends on {ends_on}. Renew it on the billing page to keep its features."
    );
    let params = NotificationParams {
        product: Some(pass.kind.clone()),
        date: Some(karachi_date(pass.ends_at).to_string()),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: pass.user_id,
            kind: "pass_expiring",
            title: &title,
            body: &body,
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    let contact = repo::users::contact(&mut *tx, pass.user_id).await?;
    tx.commit().await?;

    let verified_email = contact.as_ref().and_then(|contact| {
        contact.email_verified_at?;
        Email::parse(contact.email.as_deref()?).ok()
    });
    if let Some(to) = verified_email {
        let product = emails::product_name(&state.config);
        let site = state.config.app_url("");
        let ctx = EmailContext {
            to: &to,
            name: contact.as_ref().and_then(|c| c.name.as_deref()),
            product: &product,
            site: site.trim_end_matches('/'),
        };
        let email = emails::pass_expiring(&ctx, which, &ends_on, &state.config.app_url(&link));
        emails::send_in_background(state, email, "pass_expiring");
    }
    tracing::info!(pass_id = %pass.pass_id, "pass reminder sent");
    Ok(true)
}
