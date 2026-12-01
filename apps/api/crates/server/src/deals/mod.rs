//! Offers and deals (SPEC §4): sending an offer, the participant actions, the 72h
//! expiry and the deal chat. The rules come from `domain::deal` / `domain::offer`;
//! this module applies them to the database:
//!
//! - **One transaction per change**, with the deal row locked (`FOR UPDATE`): the
//!   status change, its Spark refund, its timestamps and the in-app notification for
//!   the other side commit together. Concurrent actions on a deal (or an action racing
//!   the expiry job, which uses `SKIP LOCKED`) run one after the other, and the second
//!   sees the first one's result.
//! - **Sparks:** sending an offer takes 1 Spark (`offer_hold`, ref `('deal', id)`);
//!   declined, withdrawn and expired offers refund it (`offer_refund`). The ledger's
//!   per-deal unique index guarantees one hold and at most one refund.
//! - **Emails** (SPEC §11) go out after the commit, in the background.
//!
//! [`perform`] is the one entry point for participant actions: C6 adds `submit`,
//! `request-revision`, `approve`, `mark-paid`, `confirm-payment` and `dispute` by
//! extending [`API_ACTIONS`], [`ActionFields::validate`] and [`notify`].

pub mod view;

use std::fmt::Write as _;

use anyhow::Context as _;
use domain::calendar::{display_karachi_date, karachi_date};
use domain::deal::{self, Actor, DealAction, DealStatus, PaysOnTime, Transition};
use domain::offer::{Compensation, Offer};
use domain::{Email, Paisa, ValidationErrors};
use integrations::OutgoingEmail;
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use self::view::{Deal, DealSide, Message, deal_path};
use crate::auth::AuthUser;
use crate::emails::{self, EmailContext, OfferFacts};
use crate::error::{AppError, Conflict};
use crate::repo;
use crate::repo::deals::{DealUpdate, LockedDeal, NewDeal};
use crate::repo::notifications::NewNotification;
use crate::repo::sparks::{LedgerEntry, LedgerReason};
use crate::repo::users::Contact;
use crate::state::AppState;

/// Offers expire this long after they are sent.
pub const OFFER_LIFETIME: Duration = Duration::hours(72);

/// Participant actions served by `POST /deals/{id}/{action}` (and listed in
/// `allowed_actions`). C6 adds the delivery and payment actions here.
pub const API_ACTIONS: &[DealAction] = &[
    DealAction::Accept,
    DealAction::Decline,
    DealAction::Withdraw,
    DealAction::Cancel,
];

/// Longest message preview in a `new_message` notification.
const PREVIEW_CHARS: usize = 140;

// ---------------------------------------------------------------- offers

/// Sends `offer` from `brand` (a verified brand): resolves the creator, inserts the
/// `offered` deal, takes the Spark and notifies the creator, in one transaction.
///
/// Errors: 404 (no such active, onboarded creator), 422 `creator_paid_only`, 409
/// `duplicate_open_offer`, 402 `insufficient_sparks`. Nothing is written on error.
pub async fn create_offer(
    state: &AppState,
    brand: &AuthUser,
    offer: &Offer,
) -> Result<Uuid, AppError> {
    let mut tx = state.db.begin().await?;
    let target = repo::deals::offer_target(&mut *tx, &offer.creator_username)
        .await?
        .ok_or(AppError::NotFound)?;
    if target.paid_only && offer.compensation == Compensation::Barter {
        return Err(AppError::CreatorPaidOnly);
    }

    let id = Uuid::now_v7();
    let now = OffsetDateTime::now_utc();
    let expires_at = now + OFFER_LIFETIME;
    let deliverables =
        serde_json::to_value(&offer.deliverables).context("serialize deliverables")?;
    let inserted = repo::deals::insert_offer(
        &mut *tx,
        &NewDeal {
            id,
            brand_id: brand.id,
            creator_id: target.user_id,
            title: &offer.title,
            brief: &offer.brief,
            deliverables,
            compensation: offer.compensation.as_str(),
            amount_paisa: offer.amount.map(Paisa::as_i64),
            product_details: offer.product_details.as_deref(),
            deadline: offer.deadline,
            payment_due: offer.payment_due,
            expires_at,
        },
    )
    .await?;
    if !inserted {
        return Err(AppError::Conflict(Conflict::DuplicateOpenOffer));
    }
    hold_spark(&mut tx, brand.id, id).await?;

    let brand_contact = repo::users::contact(&mut *tx, brand.id).await?;
    let brand_name = name_of(brand_contact.as_ref(), "A brand");
    let summary = compensation_summary(offer.compensation, offer.amount);
    let link = deal_path(DealSide::Creator, id);
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: target.user_id,
            kind: "offer_received",
            title: &format!("New offer from {brand_name}"),
            body: &format!(
                "\"{}\" ({summary}). Reply by {}.",
                offer.title,
                display_karachi_date(expires_at)
            ),
            link: Some(&link),
        },
    )
    .await?;
    let creator_contact = repo::users::contact(&mut *tx, target.user_id).await?;
    tx.commit().await?;
    tracing::info!(deal_id = %id, compensation = offer.compensation.as_str(), "offer sent");

    let mut outbox = Outbox::default();
    outbox.push(state, creator_contact.as_ref(), "offer_received", |ctx| {
        emails::offer_received(
            ctx,
            &OfferFacts {
                title: &offer.title,
                counterpart: &brand_name,
            },
            &summary,
            &display_karachi_date(expires_at),
            &state.config.app_url(&link),
        )
    });
    outbox.send(state);
    Ok(id)
}

/// Takes the offer Spark from the brand. 402 `insufficient_sparks` when the wallet is
/// empty (the wallet's `CHECK (sparks >= 0)` refuses the debit).
async fn hold_spark(
    conn: &mut PgConnection,
    brand_id: Uuid,
    deal_id: Uuid,
) -> Result<(), AppError> {
    let held = repo::sparks::record(
        conn,
        &LedgerEntry {
            user_id: brand_id,
            delta: -1,
            reason: LedgerReason::OfferHold,
            reference: Some(("deal", deal_id)),
            note: Some("Offer sent"),
        },
    )
    .await;
    match held {
        Ok(_) => Ok(()),
        Err(sqlx::Error::Database(error))
            if error.constraint() == Some("wallets_sparks_not_negative") =>
        {
            Err(AppError::InsufficientSparks)
        }
        Err(error) => Err(error.into()),
    }
}

/// `Rs 25,000.00`, `Rs 25,000.00 + product` or `Barter (product)`.
pub fn compensation_summary(compensation: Compensation, amount: Option<Paisa>) -> String {
    match (compensation, amount) {
        (Compensation::Barter, _) | (_, None) => "Barter (product)".to_owned(),
        (Compensation::Paid, Some(amount)) => amount.to_string(),
        (Compensation::PaidPlusProduct, Some(amount)) => format!("{amount} + product"),
    }
}

// ---------------------------------------------------------------- actions

/// The free-text parts of an action body, as received.
#[derive(Debug, Clone, Default)]
pub struct ActionInput {
    /// `decline {reason?}`, `cancel {reason}` (C6: `dispute {reason}`).
    pub reason: Option<String>,
}

/// The validated side columns an action writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionFields {
    pub decline_reason: Option<String>,
    pub cancel_reason: Option<String>,
}

impl ActionFields {
    /// Validates the body of `action` (422 with field errors).
    pub fn validate(action: DealAction, input: &ActionInput) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let mut fields = Self::default();
        let mut note = |max: usize, required: bool| {
            deal::parse_note(input.reason.as_deref(), max, required)
                .map_err(|message| errors.push("reason", message))
                .ok()
                .flatten()
        };
        match action {
            DealAction::Decline => {
                fields.decline_reason = note(deal::DECLINE_REASON_MAX_LEN, false);
            }
            DealAction::Cancel => fields.cancel_reason = note(deal::CANCEL_REASON_MAX_LEN, true),
            DealAction::Accept
            | DealAction::Withdraw
            | DealAction::Submit
            | DealAction::RequestRevision
            | DealAction::Approve
            | DealAction::MarkPaid
            | DealAction::ConfirmPayment
            | DealAction::Dispute
            | DealAction::Expire
            | DealAction::ResolveCompleted
            | DealAction::ResolveCancelled => {}
        }
        if errors.is_empty() {
            Ok(fields)
        } else {
            Err(errors)
        }
    }
}

/// Performs a participant action on a deal and returns the deal's id once committed.
///
/// 404 if the caller is not a participant; 409 `invalid_state` if the state machine
/// refuses it (wrong status, wrong side, or an offer past its expiry); 422 for an
/// invalid body. The deal row is locked for the whole transaction.
pub async fn perform(
    state: &AppState,
    user: &AuthUser,
    deal_id: Uuid,
    action: DealAction,
    input: ActionInput,
) -> Result<(), AppError> {
    let fields = ActionFields::validate(action, &input)?;
    if !API_ACTIONS.contains(&action) {
        return Err(AppError::NotFound);
    }
    let mut tx = state.db.begin().await?;
    let deal = repo::deals::lock_for_party(&mut tx, deal_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let status = DealStatus::parse(&deal.status)
        .with_context(|| format!("deal {} has unknown status {}", deal.id, deal.status))?;
    let side = DealSide::of(user.id, deal.brand_id);
    let lapsed = deal::offer_lapsed(status, deal.expires_at, OffsetDateTime::now_utc());
    let transition =
        deal::transition_at(status, lapsed, action, side.actor()).map_err(|error| {
            tracing::info!(deal_id = %deal.id, %error, "deal action refused");
            AppError::from(error)
        })?;
    apply(&mut tx, &deal, &transition, &fields).await?;
    let outbox = notify(state, &mut tx, &deal, &transition, &fields).await?;
    tx.commit().await?;
    tracing::info!(
        deal_id = %deal.id,
        action = action.as_str(),
        from = transition.from.as_str(),
        to = transition.to.as_str(),
        "deal action"
    );
    outbox.send(state);
    Ok(())
}

/// Expires one offer for the `expire_offers` job: `true` if it expired now, `false` if
/// it is no longer due or another transaction holds it (`SKIP LOCKED`).
pub async fn expire_offer(state: &AppState, deal_id: Uuid) -> Result<bool, AppError> {
    let mut tx = state.db.begin().await?;
    let Some(deal) = repo::deals::lock_due_for_expiry(&mut tx, deal_id).await? else {
        return Ok(false);
    };
    let transition =
        deal::transition_at(DealStatus::Offered, true, DealAction::Expire, Actor::System)?;
    let fields = ActionFields::default();
    apply(&mut tx, &deal, &transition, &fields).await?;
    let outbox = notify(state, &mut tx, &deal, &transition, &fields).await?;
    tx.commit().await?;
    tracing::info!(deal_id = %deal.id, "offer expired");
    outbox.send(state);
    Ok(true)
}

/// Writes the transition: status, timestamps, side columns, and the Spark refund.
async fn apply(
    conn: &mut PgConnection,
    deal: &LockedDeal,
    transition: &Transition,
    fields: &ActionFields,
) -> Result<(), AppError> {
    let effects = transition.effects;
    repo::deals::apply_update(
        &mut *conn,
        deal.id,
        &DealUpdate {
            status: transition.to.as_str(),
            milestone: effects.milestone.map(deal::Milestone::column),
            closes: effects.closes,
            clear_revision_note: effects.clears_revision_note,
            decline_reason: fields.decline_reason.as_deref(),
            cancel_reason: fields.cancel_reason.as_deref(),
            ..DealUpdate::default()
        },
    )
    .await?;
    if effects.refund_spark {
        let note = match transition.action {
            DealAction::Decline => "Offer declined",
            DealAction::Withdraw => "Offer withdrawn",
            _ => "Offer expired",
        };
        repo::sparks::record(
            conn,
            &LedgerEntry {
                user_id: deal.brand_id,
                delta: 1,
                reason: LedgerReason::OfferRefund,
                reference: Some(("deal", deal.id)),
                note: Some(note),
            },
        )
        .await?;
    }
    Ok(())
}

/// One in-app notification a transition writes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Note {
    to: DealSide,
    kind: &'static str,
    title: String,
    body: String,
}

impl Note {
    fn new(to: DealSide, kind: &'static str, title: String, body: String) -> Self {
        Self {
            to,
            kind,
            title,
            body,
        }
    }
}

/// The notifications for `action` on the deal titled `title` (English; the web app
/// localizes by `kind`).
fn notes_for(
    action: DealAction,
    title: &str,
    brand_name: &str,
    creator_name: &str,
    fields: &ActionFields,
) -> Vec<Note> {
    use DealSide::{Brand, Creator};
    match action {
        DealAction::Accept => vec![Note::new(
            Brand,
            "offer_accepted",
            format!("{creator_name} accepted your offer"),
            format!("\"{title}\" is on. The deal room is open: say hello in the chat."),
        )],
        DealAction::Decline => {
            let mut body = format!("\"{title}\" was declined. Your Spark was refunded.");
            if let Some(reason) = &fields.decline_reason {
                let _ = write!(body, " Their note: {reason}");
            }
            vec![Note::new(
                Brand,
                "offer_declined",
                format!("{creator_name} declined your offer"),
                body,
            )]
        }
        DealAction::Expire => vec![
            Note::new(
                Brand,
                "offer_expired",
                format!("Your offer to {creator_name} expired"),
                format!("\"{title}\" got no reply within 72 hours. Your Spark was refunded."),
            ),
            Note::new(
                Creator,
                "offer_expired",
                "An offer expired".to_owned(),
                format!("The offer \"{title}\" from {brand_name} expired before you replied."),
            ),
        ],
        DealAction::Withdraw => vec![Note::new(
            Creator,
            "offer_withdrawn",
            format!("{brand_name} withdrew their offer"),
            format!("The offer \"{title}\" is no longer available."),
        )],
        DealAction::Cancel => {
            let mut body = format!("\"{title}\" was cancelled by the brand.");
            if let Some(reason) = &fields.cancel_reason {
                let _ = write!(body, " Reason: {reason}");
            }
            vec![Note::new(
                Creator,
                "deal_cancelled",
                format!("{brand_name} cancelled the deal"),
                body,
            )]
        }
        // C6 adds the delivery, payment and dispute notifications here.
        DealAction::Submit
        | DealAction::RequestRevision
        | DealAction::Approve
        | DealAction::MarkPaid
        | DealAction::ConfirmPayment
        | DealAction::Dispute
        | DealAction::ResolveCompleted
        | DealAction::ResolveCancelled => Vec::new(),
    }
}

/// In-app notifications for the transition (inside the transaction) and the emails to
/// send after the commit (SPEC §11: offer accepted, declined and expired go to the
/// brand).
async fn notify(
    state: &AppState,
    conn: &mut PgConnection,
    deal: &LockedDeal,
    transition: &Transition,
    fields: &ActionFields,
) -> Result<Outbox, AppError> {
    let brand = repo::users::contact(&mut *conn, deal.brand_id).await?;
    let creator = repo::users::contact(&mut *conn, deal.creator_id).await?;
    let brand_name = name_of(brand.as_ref(), "The brand");
    let creator_name = name_of(creator.as_ref(), "The creator");
    let action = transition.action;
    for note in notes_for(action, &deal.title, &brand_name, &creator_name, fields) {
        let user_id = match note.to {
            DealSide::Brand => deal.brand_id,
            DealSide::Creator => deal.creator_id,
        };
        repo::notifications::insert(
            &mut *conn,
            &NewNotification {
                user_id,
                kind: note.kind,
                title: &truncate(&note.title, 200),
                body: &truncate(&note.body, 2000),
                link: Some(&deal_path(note.to, deal.id)),
            },
        )
        .await?;
    }

    let mut outbox = Outbox::default();
    let facts = OfferFacts {
        title: &deal.title,
        counterpart: &creator_name,
    };
    let room = state.config.app_url(&deal_path(DealSide::Brand, deal.id));
    let discover = state.config.app_url("/brand/discover");
    let kind = match action {
        DealAction::Accept => Some("offer_accepted"),
        DealAction::Decline => Some("offer_declined"),
        DealAction::Expire => Some("offer_expired"),
        _ => None,
    };
    if let Some(kind) = kind {
        outbox.push(state, brand.as_ref(), kind, |ctx| match action {
            DealAction::Accept => emails::offer_accepted(ctx, &facts, &room),
            DealAction::Decline => {
                emails::offer_declined(ctx, &facts, fields.decline_reason.as_deref(), &discover)
            }
            _ => emails::offer_expired(ctx, &facts, &discover),
        });
    }
    Ok(outbox)
}

// ---------------------------------------------------------------- reads

/// The deal as `viewer` sees it (404 unless they are a participant).
pub async fn load_view(db: &PgPool, deal_id: Uuid, viewer: &AuthUser) -> Result<Deal, AppError> {
    let row = repo::deals::find_view(db, deal_id, viewer.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let pays_on_time = pays_on_time(db, row.brand_id).await?;
    Deal::build(row, viewer.id, pays_on_time, OffsetDateTime::now_utc())
}

/// The brand's pays-on-time score (SPEC §4).
pub async fn pays_on_time(db: &PgPool, brand_id: Uuid) -> Result<PaysOnTime, AppError> {
    let (paid, on_time) =
        repo::deals::paid_on_time_counts(db, brand_id, i64::from(deal::PAYS_ON_TIME_WINDOW))
            .await?;
    let count = |n: i64| u32::try_from(n).unwrap_or(u32::MAX);
    Ok(PaysOnTime::from_counts(count(paid), count(on_time)))
}

// ---------------------------------------------------------------- chat

/// Posts a chat message (body already validated). 404 for non-participants, 409
/// `invalid_state` while the chat is closed or read-only. The other side gets one
/// coalesced unread `new_message` notification per deal.
pub async fn post_message(
    state: &AppState,
    user: &AuthUser,
    deal_id: Uuid,
    body: &str,
) -> Result<Message, AppError> {
    let mut tx = state.db.begin().await?;
    let deal = repo::deals::share_lock_for_party(&mut tx, deal_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let status = DealStatus::parse(&deal.status)
        .with_context(|| format!("deal {} has unknown status {}", deal.id, deal.status))?;
    if !status.chat().can_post() {
        return Err(AppError::Conflict(Conflict::InvalidState));
    }
    let row = repo::messages::insert(&mut *tx, deal.id, user.id, body).await?;
    let side = DealSide::of(user.id, deal.brand_id);
    let (recipient, recipient_side) = match side {
        DealSide::Brand => (deal.creator_id, DealSide::Creator),
        DealSide::Creator => (deal.brand_id, DealSide::Brand),
    };
    let sender = repo::users::contact(&mut *tx, user.id).await?;
    let sender_name = name_of(sender.as_ref(), "Someone");
    let link = deal_path(recipient_side, deal.id);
    repo::notifications::upsert_unread(
        &mut *tx,
        &NewNotification {
            user_id: recipient,
            kind: "new_message",
            title: &truncate(&format!("New message from {sender_name}"), 200),
            body: &format!("{}: {}", deal.title, truncate(body, PREVIEW_CHARS)),
            link: Some(&link),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Message::build(row, deal.brand_id))
}

// ---------------------------------------------------------------- helpers

fn name_of(contact: Option<&Contact>, fallback: &str) -> String {
    contact
        .and_then(|contact| contact.name.clone())
        .unwrap_or_else(|| fallback.to_owned())
}

/// At most `max` characters, with `…` when cut.
fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Emails to send once the transaction committed.
#[derive(Default)]
struct Outbox(Vec<(OutgoingEmail, &'static str)>);

impl Outbox {
    /// Queues an email to `contact` if they have a verified email address.
    fn push(
        &mut self,
        state: &AppState,
        contact: Option<&Contact>,
        kind: &'static str,
        build: impl FnOnce(&EmailContext<'_>) -> OutgoingEmail,
    ) {
        let Some(contact) = contact else { return };
        let Some(to) = verified_email(contact) else {
            return;
        };
        let product = emails::product_name(&state.config);
        let site = state.config.app_url("");
        let ctx = EmailContext {
            to: &to,
            name: contact.name.as_deref(),
            product: &product,
            site: site.trim_end_matches('/'),
        };
        self.0.push((build(&ctx), kind));
    }

    fn send(self, state: &AppState) {
        for (email, kind) in self.0 {
            emails::send_in_background(state, email, kind);
        }
    }
}

fn verified_email(contact: &Contact) -> Option<Email> {
    contact.email_verified_at?;
    Email::parse(contact.email.as_deref()?).ok()
}

/// Today in Asia/Karachi (offer deadlines are validated against it).
pub fn karachi_today() -> time::Date {
    karachi_date(OffsetDateTime::now_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compensation_summaries() {
        assert_eq!(
            compensation_summary(Compensation::Paid, Some(Paisa::new(2_500_000))),
            "Rs 25,000.00"
        );
        assert_eq!(
            compensation_summary(Compensation::PaidPlusProduct, Some(Paisa::new(100))),
            "Rs 1.00 + product"
        );
        assert_eq!(
            compensation_summary(Compensation::Barter, None),
            "Barter (product)"
        );
    }

    #[test]
    fn truncates_by_characters() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("سلام دوست", 3).chars().count(), 3);
    }

    #[test]
    fn notifications_go_to_the_other_side() {
        let fields = ActionFields {
            decline_reason: Some("Busy".into()),
            cancel_reason: Some("Postponed".into()),
        };
        let notes = |action| notes_for(action, "Winter lawn", "Noor Threads", "Ayesha", &fields);
        let accepted = notes(DealAction::Accept);
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].to, DealSide::Brand);
        assert_eq!(accepted[0].kind, "offer_accepted");
        assert_eq!(accepted[0].title, "Ayesha accepted your offer");
        let declined = notes(DealAction::Decline);
        assert_eq!(declined[0].to, DealSide::Brand);
        assert!(declined[0].body.contains("Their note: Busy"));
        assert!(declined[0].body.contains("refunded"));
        let withdrawn = notes(DealAction::Withdraw);
        assert_eq!(withdrawn[0].to, DealSide::Creator);
        assert_eq!(withdrawn[0].kind, "offer_withdrawn");
        let cancelled = notes(DealAction::Cancel);
        assert_eq!(cancelled[0].to, DealSide::Creator);
        assert!(cancelled[0].body.contains("Reason: Postponed"));
        let expired = notes(DealAction::Expire);
        assert_eq!(
            expired.iter().map(|n| n.to).collect::<Vec<_>>(),
            [DealSide::Brand, DealSide::Creator]
        );
        assert!(expired.iter().all(|n| n.kind == "offer_expired"));
        assert!(notes(DealAction::Submit).is_empty());
    }

    #[test]
    fn action_bodies() {
        assert_eq!(
            ActionFields::validate(DealAction::Accept, &ActionInput::default()),
            Ok(ActionFields::default())
        );
        assert_eq!(
            ActionFields::validate(DealAction::Decline, &ActionInput::default()),
            Ok(ActionFields::default())
        );
        let declined = ActionFields::validate(
            DealAction::Decline,
            &ActionInput {
                reason: Some("  Busy   this month ".into()),
            },
        )
        .unwrap();
        assert_eq!(declined.decline_reason.as_deref(), Some("Busy this month"));
        let errors = ActionFields::validate(DealAction::Cancel, &ActionInput::default())
            .expect_err("reason required");
        assert!(errors.message_for("reason").is_some());
        assert!(
            ActionFields::validate(
                DealAction::Cancel,
                &ActionInput {
                    reason: Some("x".repeat(501)),
                },
            )
            .is_err()
        );
        let cancelled = ActionFields::validate(
            DealAction::Cancel,
            &ActionInput {
                reason: Some("Campaign postponed".into()),
            },
        )
        .unwrap();
        assert_eq!(
            cancelled.cancel_reason.as_deref(),
            Some("Campaign postponed")
        );
    }
}
