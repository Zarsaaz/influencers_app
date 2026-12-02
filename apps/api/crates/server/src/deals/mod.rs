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
//! - **Post verification** (`submit`, SPEC §8): the Instagram lookup runs before the
//!   transaction (never while holding the row lock); the transition is re-checked
//!   under the lock afterwards.
//!
//! [`perform`] is the one entry point for participant actions; [`review`] writes the
//! reviews of a completed deal and [`send_payment_reminder`] the `payment_reminders`
//! job's late-payment reminder.

pub mod view;

use std::collections::HashMap;
use std::fmt::Write as _;

use anyhow::Context as _;
use domain::calendar::{display_date, display_karachi_date, karachi_date};
use domain::deal::{self, Actor, DealAction, DealStatus, PaysOnTime, PostLink, Transition};
use domain::moderation::{DisputeOutcome, DisputeResolution};
use domain::offer::{Compensation, Offer};
use domain::review::NewReview;
use domain::{Email, Paisa, ValidationErrors};
use integrations::OutgoingEmail;
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use self::view::{Deal, DealSide, Message, PostMetrics, Review, deal_path};
use crate::auth::AuthUser;
use crate::crypto::instagram_token_aad;
use crate::emails::{self, EmailContext, OfferFacts};
use crate::error::{AppError, Conflict};
use crate::instagram::timed;
use crate::rate_limit;
use crate::repo;
use crate::repo::deals::{DealUpdate, LockedDeal, NewDeal, OfferTarget};
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::sparks::{LedgerEntry, LedgerReason};
use crate::repo::users::Contact;
use crate::state::AppState;

/// Offers expire this long after they are sent.
pub const OFFER_LIFETIME: Duration = Duration::hours(72);

/// Participant actions served by `POST /deals/{id}/{action}` (and listed in
/// `allowed_actions`). Admin `resolve` is served by the admin API.
pub const API_ACTIONS: &[DealAction] = &[
    DealAction::Accept,
    DealAction::Decline,
    DealAction::Withdraw,
    DealAction::Cancel,
    DealAction::Submit,
    DealAction::RequestRevision,
    DealAction::Approve,
    DealAction::MarkPaid,
    DealAction::ConfirmPayment,
    DealAction::Dispute,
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
    let placed = place_offer(&mut tx, brand.id, &target, offer, None).await?;
    tx.commit().await?;
    placed.send_email(state, offer);
    Ok(placed.id)
}

/// The campaign an offer comes from (`POST /applications/{id}/offer`).
#[derive(Debug, Clone, Copy)]
pub struct OfferSource<'a> {
    pub campaign_id: Uuid,
    pub campaign_title: &'a str,
}

/// An offer written by [`place_offer`], whose email goes out after the commit.
#[derive(Debug, Clone)]
pub struct PlacedOffer {
    pub id: Uuid,
    brand_name: String,
    creator_contact: Option<Contact>,
    summary: String,
    expires_at: OffsetDateTime,
    link: String,
}

impl PlacedOffer {
    /// Emails the creator about the offer (if their email is verified). Call once the
    /// transaction that placed it committed.
    pub fn send_email(&self, state: &AppState, offer: &Offer) {
        let mut outbox = Outbox::default();
        outbox.push(
            state,
            self.creator_contact.as_ref(),
            "offer_received",
            |ctx| {
                emails::offer_received(
                    ctx,
                    &OfferFacts {
                        title: &offer.title,
                        counterpart: &self.brand_name,
                    },
                    &self.summary,
                    &display_karachi_date(self.expires_at),
                    &state.config.app_url(&self.link),
                )
            },
        );
        outbox.send(state);
    }
}

/// The offer path inside the caller's transaction (SPEC §4): applies the offer rules
/// for `target`, inserts the `offered` deal (linked to `source`'s campaign, if any),
/// takes the brand's Spark and notifies the creator. `offer.creator_username` is not
/// used; `target` is the creator.
///
/// Errors: 422 `creator_paid_only`, 409 `duplicate_open_offer`, 402
/// `insufficient_sparks`. Roll the transaction back on error (a refused Spark debit
/// aborts it).
pub async fn place_offer(
    conn: &mut PgConnection,
    brand_id: Uuid,
    target: &OfferTarget,
    offer: &Offer,
    source: Option<OfferSource<'_>>,
) -> Result<PlacedOffer, AppError> {
    if target.paid_only && offer.compensation == Compensation::Barter {
        return Err(AppError::CreatorPaidOnly);
    }

    let id = Uuid::now_v7();
    let now = OffsetDateTime::now_utc();
    let expires_at = now + OFFER_LIFETIME;
    let deliverables =
        serde_json::to_value(&offer.deliverables).context("serialize deliverables")?;
    let inserted = repo::deals::insert_offer(
        &mut *conn,
        &NewDeal {
            id,
            brand_id,
            creator_id: target.user_id,
            campaign_id: source.map(|source| source.campaign_id),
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
    hold_spark(conn, brand_id, id).await?;

    let brand_contact = repo::users::contact(&mut *conn, brand_id).await?;
    let brand_name = name_of(brand_contact.as_ref(), "A brand");
    let summary = compensation_summary(offer.compensation, offer.amount);
    let link = deal_path(DealSide::Creator, id);
    let params = NotificationParams {
        deal_title: Some(offer.title.clone()),
        other_party: Some(brand_name.clone()),
        amount_paisa: offer.amount.map(Paisa::as_i64),
        compensation: Some(offer.compensation),
        date: Some(karachi_date(expires_at).to_string()),
        campaign_title: source.map(|source| source.campaign_title.to_owned()),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *conn,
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
            params: Some(&params),
        },
    )
    .await?;
    let creator_contact = repo::users::contact(&mut *conn, target.user_id).await?;
    tracing::info!(
        deal_id = %id,
        campaign_id = ?source.map(|source| source.campaign_id),
        compensation = offer.compensation.as_str(),
        "offer placed"
    );
    Ok(PlacedOffer {
        id,
        brand_name,
        creator_contact,
        summary,
        expires_at,
        link,
    })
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

/// `Rs 25,000`, `Rs 25,000 + product` or `Barter (product)`.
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
    /// `decline {reason?}`, `cancel {reason}`, `dispute {reason}`.
    pub reason: Option<String>,
    /// `request-revision {note}`.
    pub note: Option<String>,
    /// `submit {post_url}`.
    pub post_url: Option<String>,
    /// `mark-paid {reference?}`.
    pub reference: Option<String>,
}

/// The validated side columns an action writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionFields {
    pub decline_reason: Option<String>,
    pub cancel_reason: Option<String>,
    pub dispute_reason: Option<String>,
    pub revision_note: Option<String>,
    /// The submitted post link (normalized).
    pub post: Option<PostLink>,
    /// What verification found for `post` (filled in by [`perform`], not the body).
    pub post_metrics: Option<PostMetrics>,
    pub payment_reference: Option<String>,
    /// An admin's note when closing a dispute (shown to both parties).
    pub resolution_note: Option<String>,
}

impl ActionFields {
    /// Validates the body of `action` (422 with field errors).
    pub fn validate(action: DealAction, input: &ActionInput) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let mut fields = Self::default();
        let mut text = |field: &'static str, raw: Option<&String>, max: usize, required: bool| {
            deal::parse_note(raw.map(String::as_str), max, required)
                .map_err(|message| errors.push(field, message))
                .ok()
                .flatten()
        };
        match action {
            DealAction::Decline => {
                fields.decline_reason = text(
                    "reason",
                    input.reason.as_ref(),
                    deal::DECLINE_REASON_MAX_LEN,
                    false,
                );
            }
            DealAction::Cancel => {
                fields.cancel_reason = text(
                    "reason",
                    input.reason.as_ref(),
                    deal::CANCEL_REASON_MAX_LEN,
                    true,
                );
            }
            DealAction::Dispute => {
                fields.dispute_reason = text(
                    "reason",
                    input.reason.as_ref(),
                    deal::DISPUTE_REASON_MAX_LEN,
                    true,
                );
            }
            DealAction::RequestRevision => {
                fields.revision_note = text(
                    "note",
                    input.note.as_ref(),
                    deal::REVISION_NOTE_MAX_LEN,
                    true,
                );
            }
            DealAction::Submit => match deal::parse_post_url(input.post_url.as_deref()) {
                Ok(link) => fields.post = Some(link),
                Err(message) => errors.push("post_url", message),
            },
            DealAction::MarkPaid => match deal::parse_payment_reference(input.reference.as_deref())
            {
                Ok(reference) => fields.payment_reference = reference,
                Err(message) => errors.push("reference", message),
            },
            DealAction::Accept
            | DealAction::Withdraw
            | DealAction::Approve
            | DealAction::ConfirmPayment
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
///
/// `submit` also verifies the post on the creator's Instagram first: 422
/// `post_not_verified` when it is not one of their recent posts, 503
/// `provider_unavailable` when Instagram can't be asked (nothing is written).
pub async fn perform(
    state: &AppState,
    user: &AuthUser,
    deal_id: Uuid,
    action: DealAction,
    input: ActionInput,
) -> Result<(), AppError> {
    let mut fields = ActionFields::validate(action, &input)?;
    if !API_ACTIONS.contains(&action) {
        return Err(AppError::NotFound);
    }
    if action == DealAction::Submit {
        // Check access and state before asking Instagram, without holding a lock.
        let deal = repo::deals::find_for_party(&state.db, deal_id, user.id)
            .await?
            .ok_or(AppError::NotFound)?;
        check_transition(&deal, user.id, action)?;
        state
            .rate_limiter
            .enforce(&rate_limit::POST_VERIFY_USER, &user.id.to_string())
            .await?;
        let link = fields.post.as_ref().context("submit without a post link")?;
        fields.post_metrics = Some(verify_post(state, deal.creator_id, link).await?);
    }
    let mut tx = state.db.begin().await?;
    let deal = repo::deals::lock_for_party(&mut tx, deal_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let transition = check_transition(&deal, user.id, action)?;
    apply(&mut tx, &deal, &transition, &fields).await?;
    let actor = DealSide::of(user.id, deal.brand_id);
    let outbox = notify(state, &mut tx, &deal, &transition, &fields, Some(actor)).await?;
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

/// The state machine's answer for `user_id` doing `action` on `deal` now (409
/// `invalid_state` when refused).
fn check_transition(
    deal: &LockedDeal,
    user_id: Uuid,
    action: DealAction,
) -> Result<Transition, AppError> {
    let status = DealStatus::parse(&deal.status)
        .with_context(|| format!("deal {} has unknown status {}", deal.id, deal.status))?;
    let side = DealSide::of(user_id, deal.brand_id);
    let lapsed = deal::offer_lapsed(status, deal.expires_at, OffsetDateTime::now_utc());
    deal::transition_at(status, lapsed, action, side.actor()).map_err(|error| {
        tracing::info!(deal_id = %deal.id, %error, "deal action refused");
        AppError::from(error)
    })
}

/// Looks the submitted post up among the creator's recent Instagram posts (SPEC §8;
/// the mock provider accepts any post or reel permalink and makes up metrics).
async fn verify_post(
    state: &AppState,
    creator_id: Uuid,
    link: &PostLink,
) -> Result<PostMetrics, AppError> {
    let stored = repo::instagram::stored_token(&state.db, creator_id).await?;
    let Some(encrypted) = stored.and_then(|stored| stored.access_token_enc) else {
        tracing::warn!(user_id = %creator_id, "post verification: no stored Instagram token");
        return Err(AppError::InstagramUnavailable("no stored token".to_owned()));
    };
    let token = state
        .token_cipher
        .decrypt(&encrypted, &instagram_token_aad(creator_id))
        .map_err(|error| {
            tracing::warn!(user_id = %creator_id, %error, "post verification: token unusable");
            AppError::InstagramUnavailable("stored token unusable".to_owned())
        })?;
    let found = timed(
        "post lookup",
        state.instagram.find_media_by_permalink(&token, &link.url),
    )
    .await;
    match found {
        Ok(Some(media)) => Ok(PostMetrics::from_media(&media, OffsetDateTime::now_utc())),
        Ok(None) => {
            tracing::info!(user_id = %creator_id, "post verification: not among recent posts");
            Err(AppError::PostNotVerified)
        }
        Err(error) => {
            tracing::warn!(user_id = %creator_id, %error, "post verification failed");
            Err(AppError::InstagramUnavailable(error.to_string()))
        }
    }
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
    let outbox = notify(state, &mut tx, &deal, &transition, &fields, None).await?;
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
    let post_metrics = fields
        .post_metrics
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .context("serialize post metrics")?;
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
            dispute_reason: fields.dispute_reason.as_deref(),
            revision_note: fields.revision_note.as_deref(),
            post_url: fields.post.as_ref().map(|post| post.url.as_str()),
            post_verified: fields.post_metrics.as_ref().map(|_| true),
            post_metrics,
            payment_reference: fields.payment_reference.as_deref(),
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

/// What the notifications of a transition say about the deal.
#[derive(Debug, Clone, Copy)]
struct NoteContext<'a> {
    title: &'a str,
    brand_name: &'a str,
    creator_name: &'a str,
    compensation: Compensation,
    payment_due: Date,
    /// The side that acted (`None` for the expiry job).
    actor: Option<DealSide>,
}

/// The notifications for `action` (English; the web app localizes by `kind`).
fn notes_for(action: DealAction, ctx: &NoteContext<'_>, fields: &ActionFields) -> Vec<Note> {
    use DealSide::{Brand, Creator};
    let NoteContext {
        title,
        brand_name,
        creator_name,
        ..
    } = *ctx;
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
        DealAction::Submit
        | DealAction::RequestRevision
        | DealAction::Approve
        | DealAction::MarkPaid
        | DealAction::ConfirmPayment
        | DealAction::Dispute => delivery_notes(action, ctx, fields),
        DealAction::ResolveCompleted | DealAction::ResolveCancelled => {
            resolution_notes(action, title, fields.resolution_note.as_deref())
        }
    }
}

/// Both parties hear how an admin closed their dispute.
fn resolution_notes(action: DealAction, title: &str, note: Option<&str>) -> Vec<Note> {
    let (kind, heading, outcome) = if action == DealAction::ResolveCompleted {
        (
            "dispute_resolved_completed",
            "Dispute resolved: deal completed",
            "closed it as completed",
        )
    } else {
        (
            "dispute_resolved_cancelled",
            "Dispute resolved: deal cancelled",
            "closed it as cancelled",
        )
    };
    let mut body = format!("Our team reviewed the dispute on \"{title}\" and {outcome}.");
    if let Some(note) = note {
        let _ = write!(body, " Note: {note}");
    }
    [DealSide::Brand, DealSide::Creator]
        .into_iter()
        .map(|to| Note::new(to, kind, heading.to_owned(), body.clone()))
        .collect()
}

/// The notifications of the delivery, payment and dispute actions.
fn delivery_notes(action: DealAction, ctx: &NoteContext<'_>, fields: &ActionFields) -> Vec<Note> {
    use DealSide::{Brand, Creator};
    let NoteContext {
        title,
        brand_name,
        creator_name,
        ..
    } = *ctx;
    let barter = ctx.compensation == Compensation::Barter;
    let due = display_date(ctx.payment_due);
    match action {
        DealAction::Submit => vec![Note::new(
            Brand,
            "deliverable_submitted",
            format!("{creator_name} submitted their post"),
            format!("\"{title}\" is ready for your review: approve it or ask for changes."),
        )],
        DealAction::RequestRevision => {
            let mut body = format!("\"{title}\" needs another version.");
            if let Some(note) = &fields.revision_note {
                let _ = write!(body, " Their note: {note}");
            }
            vec![Note::new(
                Creator,
                "revision_requested",
                format!("{brand_name} asked for changes"),
                body,
            )]
        }
        DealAction::Approve => {
            let owed = if barter { "The product" } else { "Payment" };
            vec![Note::new(
                Creator,
                "deliverable_approved",
                format!("{brand_name} approved your post"),
                format!("\"{title}\" is approved. {owed} is due by {due}."),
            )]
        }
        DealAction::MarkPaid => {
            let (heading, mut body) = if barter {
                (
                    format!("{brand_name} marked the product as delivered"),
                    format!("Confirm once you have received the product for \"{title}\"."),
                )
            } else {
                (
                    format!("{brand_name} marked the deal as paid"),
                    format!("Check that the payment for \"{title}\" reached you, then confirm it."),
                )
            };
            if let Some(reference) = &fields.payment_reference {
                let _ = write!(body, " Reference: {reference}");
            }
            vec![Note::new(Creator, "payment_marked", heading, body)]
        }
        DealAction::ConfirmPayment => {
            let received = if barter {
                "received the product"
            } else {
                "received the payment"
            };
            vec![
                Note::new(
                    Brand,
                    "deal_completed",
                    format!("{creator_name} {received}"),
                    format!("\"{title}\" is complete. Leave a review for {creator_name}."),
                ),
                Note::new(
                    Creator,
                    "deal_completed",
                    "Deal completed".to_owned(),
                    format!(
                        "\"{title}\" with {brand_name} is complete. Leave a review for {brand_name}."
                    ),
                ),
            ]
        }
        DealAction::Dispute => {
            let (to, by) = match ctx.actor {
                Some(Creator) => (Brand, creator_name),
                _ => (Creator, brand_name),
            };
            let mut body = format!("\"{title}\" is on hold while our team looks into it.");
            if let Some(reason) = &fields.dispute_reason {
                let _ = write!(body, " Reason: {reason}");
            }
            vec![Note::new(
                to,
                "deal_disputed",
                format!("{by} opened a dispute"),
                body,
            )]
        }
        _ => Vec::new(),
    }
}

/// In-app notifications for the transition (inside the transaction) and the emails to
/// send after the commit (SPEC §11: offer accepted, declined and expired, deliverable
/// submitted and deal completed go to the brand; revision requested, approved, payment
/// marked and deal completed to the creator).
async fn notify(
    state: &AppState,
    conn: &mut PgConnection,
    deal: &LockedDeal,
    transition: &Transition,
    fields: &ActionFields,
    actor: Option<DealSide>,
) -> Result<Outbox, AppError> {
    let brand = repo::users::contact(&mut *conn, deal.brand_id).await?;
    let creator = repo::users::contact(&mut *conn, deal.creator_id).await?;
    let brand_name = name_of(brand.as_ref(), "The brand");
    let creator_name = name_of(creator.as_ref(), "The creator");
    let compensation = Compensation::parse(&deal.compensation)
        .with_context(|| format!("deal {} has unknown compensation", deal.id))?;
    let action = transition.action;
    let ctx = NoteContext {
        title: &deal.title,
        brand_name: &brand_name,
        creator_name: &creator_name,
        compensation,
        payment_due: deal.payment_due,
        actor,
    };
    for note in notes_for(action, &ctx, fields) {
        let (user_id, other_party) = match note.to {
            DealSide::Brand => (deal.brand_id, &creator_name),
            DealSide::Creator => (deal.creator_id, &brand_name),
        };
        let params = action_params(deal, action, compensation, other_party, fields);
        repo::notifications::insert(
            &mut *conn,
            &NewNotification {
                user_id,
                kind: note.kind,
                title: &truncate(&note.title, 200),
                body: &truncate(&note.body, 2000),
                link: Some(&deal_path(note.to, deal.id)),
                params: Some(&params),
            },
        )
        .await?;
    }

    let parties = Parties {
        brand: brand.as_ref(),
        creator: creator.as_ref(),
        brand_name: &brand_name,
        creator_name: &creator_name,
    };
    Ok(deal_emails(
        state,
        deal,
        action,
        compensation,
        fields,
        &parties,
    ))
}

/// Params for a deal action's notification to the side whose counterpart is
/// `other_party`.
fn action_params(
    deal: &LockedDeal,
    action: DealAction,
    compensation: Compensation,
    other_party: &str,
    fields: &ActionFields,
) -> NotificationParams {
    NotificationParams {
        deal_title: Some(deal.title.clone()),
        other_party: Some(other_party.to_owned()),
        amount_paisa: deal.amount_paisa,
        compensation: Some(compensation),
        date: (action == DealAction::Approve).then(|| deal.payment_due.to_string()),
        text: fields
            .resolution_note
            .clone()
            .or_else(|| fields.decline_reason.clone())
            .or_else(|| fields.cancel_reason.clone())
            .or_else(|| fields.revision_note.clone())
            .or_else(|| fields.dispute_reason.clone()),
        reference: fields.payment_reference.clone(),
        ..NotificationParams::default()
    }
}

/// Both parties of a deal, for its emails.
struct Parties<'a> {
    brand: Option<&'a Contact>,
    creator: Option<&'a Contact>,
    brand_name: &'a str,
    creator_name: &'a str,
}

/// The emails a transition sends after the commit (SPEC §11).
fn deal_emails(
    state: &AppState,
    deal: &LockedDeal,
    action: DealAction,
    compensation: Compensation,
    fields: &ActionFields,
    parties: &Parties<'_>,
) -> Outbox {
    let (brand, creator) = (parties.brand, parties.creator);
    let (brand_name, creator_name) = (parties.brand_name, parties.creator_name);
    let mut outbox = Outbox::default();
    // To the brand, the counterpart is the creator, and the other way round.
    let to_brand = OfferFacts {
        title: &deal.title,
        counterpart: creator_name,
    };
    let to_creator = OfferFacts {
        title: &deal.title,
        counterpart: brand_name,
    };
    let brand_room = state.config.app_url(&deal_path(DealSide::Brand, deal.id));
    let creator_room = state.config.app_url(&deal_path(DealSide::Creator, deal.id));
    let discover = state.config.app_url("/brand/discover");
    let barter = compensation == Compensation::Barter;
    match action {
        DealAction::Accept => outbox.push(state, brand, "offer_accepted", |ctx| {
            emails::offer_accepted(ctx, &to_brand, &brand_room)
        }),
        DealAction::Decline => outbox.push(state, brand, "offer_declined", |ctx| {
            emails::offer_declined(ctx, &to_brand, fields.decline_reason.as_deref(), &discover)
        }),
        DealAction::Expire => outbox.push(state, brand, "offer_expired", |ctx| {
            emails::offer_expired(ctx, &to_brand, &discover)
        }),
        DealAction::Submit => {
            let post_url = fields.post.as_ref().map_or("", |post| post.url.as_str());
            outbox.push(state, brand, "deliverable_submitted", |ctx| {
                emails::deliverable_submitted(ctx, &to_brand, post_url, &brand_room)
            });
        }
        DealAction::RequestRevision => {
            let note = fields.revision_note.as_deref().unwrap_or_default();
            outbox.push(state, creator, "revision_requested", |ctx| {
                emails::revision_requested(ctx, &to_creator, note, &creator_room)
            });
        }
        DealAction::Approve => {
            let due = display_date(deal.payment_due);
            outbox.push(state, creator, "deliverable_approved", |ctx| {
                emails::deliverable_approved(ctx, &to_creator, barter, &due, &creator_room)
            });
        }
        DealAction::MarkPaid => {
            let summary = compensation_summary(compensation, deal.amount_paisa.map(Paisa::new));
            outbox.push(state, creator, "payment_marked", |ctx| {
                emails::payment_marked(
                    ctx,
                    &to_creator,
                    barter,
                    &summary,
                    fields.payment_reference.as_deref(),
                    &creator_room,
                )
            });
        }
        DealAction::ConfirmPayment => {
            outbox.push(state, brand, "deal_completed", |ctx| {
                emails::deal_completed(ctx, &to_brand, &brand_room)
            });
            outbox.push(state, creator, "deal_completed", |ctx| {
                emails::deal_completed(ctx, &to_creator, &creator_room)
            });
        }
        DealAction::ResolveCompleted | DealAction::ResolveCancelled => {
            let completed = action == DealAction::ResolveCompleted;
            let note = fields.resolution_note.as_deref().unwrap_or_default();
            outbox.push(state, brand, "dispute_resolved", |ctx| {
                emails::dispute_resolved(ctx, &to_brand, completed, note, &brand_room)
            });
            outbox.push(state, creator, "dispute_resolved", |ctx| {
                emails::dispute_resolved(ctx, &to_creator, completed, note, &creator_room)
            });
        }
        // No email: the other side gets an in-app notification (SPEC §11 lists none).
        DealAction::Withdraw | DealAction::Cancel | DealAction::Dispute => {}
    }
    outbox
}

// ---------------------------------------------------------------- admin

/// Closes a disputed deal for an admin (SPEC §4 "admin resolve"): `completed` (reviews
/// open) or `cancelled` (the note becomes the cancel reason, cut to 500 characters).
/// No Spark changes. Writes the audit entry and notifies both parties in the same
/// transaction; parties with a verified email also get an email after the commit.
///
/// 404 for an unknown deal; 409 `invalid_state` unless it is `disputed`.
pub async fn resolve_dispute(
    state: &AppState,
    admin: &AuthUser,
    deal_id: Uuid,
    resolution: &DisputeResolution,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let deal = repo::deals::lock_unscoped(&mut tx, deal_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let status = DealStatus::parse(&deal.status)
        .with_context(|| format!("deal {} has unknown status {}", deal.id, deal.status))?;
    let transition =
        deal::transition(status, resolution.outcome.action(), Actor::Admin).map_err(|error| {
            tracing::info!(deal_id = %deal.id, %error, "dispute resolution refused");
            AppError::from(error)
        })?;
    let fields = ActionFields {
        cancel_reason: (resolution.outcome == DisputeOutcome::Cancelled)
            .then(|| truncate(&resolution.note, deal::CANCEL_REASON_MAX_LEN)),
        resolution_note: Some(resolution.note.clone()),
        ..ActionFields::default()
    };
    apply(&mut tx, &deal, &transition, &fields).await?;
    repo::audit::record(
        &mut *tx,
        Some(admin.id),
        "deal.resolve",
        Some(("deal", deal.id)),
        &serde_json::json!({
            "from": transition.from.as_str(),
            "status": transition.to.as_str(),
            "note": resolution.note,
        }),
    )
    .await?;
    let outbox = notify(state, &mut tx, &deal, &transition, &fields, None).await?;
    tx.commit().await?;
    tracing::info!(
        deal_id = %deal.id,
        to = transition.to.as_str(),
        "dispute resolved by an admin"
    );
    outbox.send(state);
    Ok(())
}

/// Any deal as an admin sees it (no participant check), or 404.
pub async fn load_admin_view(db: &PgPool, deal_id: Uuid) -> Result<Deal, AppError> {
    let row = repo::deals::find_view_unscoped(db, deal_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let pays_on_time = pays_on_time(db, row.brand_id).await?;
    let reviews = repo::reviews::for_deal(db, row.id).await?;
    Deal::build_for_admin(row, pays_on_time, reviews, OffsetDateTime::now_utc())
}

// ---------------------------------------------------------------- reviews

/// Stores the caller's review of the other side of a completed deal and tells the
/// reviewee (in-app, plus email when verified).
///
/// 404 for non-participants; 409 `invalid_state` unless the deal is `completed`; 409
/// `already_reviewed` for a second review by the same side.
pub async fn review(
    state: &AppState,
    user: &AuthUser,
    deal_id: Uuid,
    review: &NewReview,
) -> Result<Review, AppError> {
    let mut tx = state.db.begin().await?;
    let deal = repo::deals::share_lock_for_party(&mut tx, deal_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    if deal.status != DealStatus::Completed.as_str() {
        return Err(AppError::Conflict(Conflict::InvalidState));
    }
    let side = DealSide::of(user.id, deal.brand_id);
    let (reviewee, reviewee_side) = match side {
        DealSide::Brand => (deal.creator_id, DealSide::Creator),
        DealSide::Creator => (deal.brand_id, DealSide::Brand),
    };
    let row = repo::reviews::insert(&mut *tx, deal.id, user.id, reviewee, review)
        .await?
        .ok_or(AppError::Conflict(Conflict::AlreadyReviewed))?;
    let author = repo::users::contact(&mut *tx, user.id).await?;
    let reviewer_name = name_of(author.as_ref(), "The other side");
    let stars = stars(review.rating);
    let mut body = format!("{stars} for \"{}\".", deal.title);
    if let Some(comment) = &review.comment {
        let _ = write!(body, " \"{}\"", truncate(comment, PREVIEW_CHARS));
    }
    let link = deal_path(reviewee_side, deal.id);
    let params = NotificationParams {
        deal_title: Some(deal.title.clone()),
        other_party: Some(reviewer_name.clone()),
        rating: Some(review.rating),
        text: review.comment.clone(),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: reviewee,
            kind: "review_received",
            title: &truncate(&format!("{reviewer_name} left you a review"), 200),
            body: &body,
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    let reviewee_contact = repo::users::contact(&mut *tx, reviewee).await?;
    tx.commit().await?;
    tracing::info!(deal_id = %deal.id, rating = review.rating, "review written");

    let mut outbox = Outbox::default();
    let facts = OfferFacts {
        title: &deal.title,
        counterpart: &reviewer_name,
    };
    let url = state.config.app_url(&link);
    outbox.push(state, reviewee_contact.as_ref(), "review_received", |ctx| {
        emails::review_received(ctx, &facts, review.rating, review.comment.as_deref(), &url)
    });
    outbox.send(state);
    Ok(Review::build(row, deal.brand_id))
}

/// `★★★★☆ (4/5)`.
fn stars(rating: i16) -> String {
    let filled = usize::try_from(rating.clamp(0, 5)).unwrap_or(0);
    format!(
        "{}{} ({rating}/5)",
        "\u{2605}".repeat(filled),
        "\u{2606}".repeat(5 - filled)
    )
}

// ---------------------------------------------------------------- payment reminders

/// The `payment_reminders` job's reminder for one approved deal past `payment_due`:
/// the brand gets a notification and an email, the creator a notification that the
/// brand was reminded. `false` when the deal is no longer due (paid, disputed or
/// already reminded `today`): at most one reminder per deal per day.
pub async fn send_payment_reminder(
    state: &AppState,
    deal_id: Uuid,
    today: Date,
) -> Result<bool, AppError> {
    let mut tx = state.db.begin().await?;
    let Some(deal) = repo::deals::claim_payment_reminder(&mut tx, deal_id, today).await? else {
        return Ok(false);
    };
    let compensation = Compensation::parse(&deal.compensation)
        .with_context(|| format!("deal {} has unknown compensation", deal.id))?;
    let brand = repo::users::contact(&mut *tx, deal.brand_id).await?;
    let creator = repo::users::contact(&mut *tx, deal.creator_id).await?;
    let brand_name = name_of(brand.as_ref(), "The brand");
    let creator_name = name_of(creator.as_ref(), "the creator");
    let due = display_date(deal.payment_due);
    let days_late = (today - deal.payment_due).whole_days().max(1);
    let barter = compensation == Compensation::Barter;
    let title = &deal.title;
    let (brand_body, creator_body) = if barter {
        (
            format!(
                "The product for \"{title}\" was due on {due}. Send it to {creator_name} and mark it as delivered."
            ),
            format!(
                "The product for \"{title}\" was due on {due}. We reminded {brand_name} to send it."
            ),
        )
    } else {
        (
            format!(
                "Payment for \"{title}\" was due on {due}. Pay {creator_name} and mark the deal as paid."
            ),
            format!(
                "Payment for \"{title}\" was due on {due}. We reminded {brand_name} to pay you."
            ),
        )
    };
    let brand_link = deal_path(DealSide::Brand, deal.id);
    let params = |other_party: &str| NotificationParams {
        deal_title: Some(deal.title.clone()),
        other_party: Some(other_party.to_owned()),
        amount_paisa: deal.amount_paisa,
        compensation: Some(compensation),
        date: Some(deal.payment_due.to_string()),
        days_late: Some(days_late),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: deal.brand_id,
            kind: "payment_late",
            title: &truncate(&format!("Overdue: {title}"), 200),
            body: &truncate(&brand_body, 2000),
            link: Some(&brand_link),
            params: Some(&params(&creator_name)),
        },
    )
    .await?;
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: deal.creator_id,
            kind: "payment_reminder_sent",
            title: &truncate(&format!("We reminded {brand_name}"), 200),
            body: &truncate(&creator_body, 2000),
            link: Some(&deal_path(DealSide::Creator, deal.id)),
            params: Some(&params(&brand_name)),
        },
    )
    .await?;
    tx.commit().await?;
    tracing::info!(deal_id = %deal.id, days_late, "late payment reminder sent");

    let mut outbox = Outbox::default();
    let facts = OfferFacts {
        title,
        counterpart: &creator_name,
    };
    let summary = compensation_summary(compensation, deal.amount_paisa.map(Paisa::new));
    let url = state.config.app_url(&brand_link);
    outbox.push(state, brand.as_ref(), "payment_late", |ctx| {
        emails::payment_late(ctx, &facts, barter, &summary, &due, days_late, &url)
    });
    outbox.send(state);
    Ok(true)
}

// ---------------------------------------------------------------- reads

/// The deal as `viewer` sees it (404 unless they are a participant).
pub async fn load_view(db: &PgPool, deal_id: Uuid, viewer: &AuthUser) -> Result<Deal, AppError> {
    let row = repo::deals::find_view(db, deal_id, viewer.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let pays_on_time = pays_on_time(db, row.brand_id).await?;
    let reviews = repo::reviews::for_deal(db, row.id).await?;
    Deal::build(
        row,
        viewer.id,
        pays_on_time,
        reviews,
        OffsetDateTime::now_utc(),
    )
}

/// The brand's pays-on-time score (SPEC §4).
pub async fn pays_on_time(db: &PgPool, brand_id: Uuid) -> Result<PaysOnTime, AppError> {
    let (paid, on_time) =
        repo::deals::paid_on_time_counts(db, brand_id, i64::from(deal::PAYS_ON_TIME_WINDOW))
            .await?;
    Ok(PaysOnTime::from_counts(count_u32(paid), count_u32(on_time)))
}

/// Pays-on-time scores of several brands (one query); brands without paid deals are
/// "New".
pub async fn pays_on_time_for(
    db: &PgPool,
    brand_ids: &[Uuid],
) -> Result<HashMap<Uuid, PaysOnTime>, AppError> {
    let mut ids = brand_ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut scores: HashMap<Uuid, PaysOnTime> = ids
        .iter()
        .map(|id| (*id, PaysOnTime::from_counts(0, 0)))
        .collect();
    if ids.is_empty() {
        return Ok(scores);
    }
    let window = i64::from(deal::PAYS_ON_TIME_WINDOW);
    for (brand_id, paid, on_time) in repo::deals::paid_on_time_counts_for(db, &ids, window).await? {
        scores.insert(
            brand_id,
            PaysOnTime::from_counts(count_u32(paid), count_u32(on_time)),
        );
    }
    Ok(scores)
}

fn count_u32(n: i64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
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
    let preview = truncate(body, PREVIEW_CHARS);
    let params = NotificationParams {
        deal_title: Some(deal.title.clone()),
        other_party: Some(sender_name.clone()),
        text: Some(preview.clone()),
        ..NotificationParams::default()
    };
    repo::notifications::upsert_unread(
        &mut *tx,
        &NewNotification {
            user_id: recipient,
            kind: "new_message",
            title: &truncate(&format!("New message from {sender_name}"), 200),
            body: &format!("{}: {preview}", deal.title),
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Message::build(row, deal.brand_id))
}

// ---------------------------------------------------------------- helpers

pub(crate) fn name_of(contact: Option<&Contact>, fallback: &str) -> String {
    contact
        .and_then(|contact| contact.name.clone())
        .unwrap_or_else(|| fallback.to_owned())
}

/// At most `max` characters, with `…` when cut.
pub(crate) fn truncate(text: &str, max: usize) -> String {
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
            "Rs 25,000"
        );
        assert_eq!(
            compensation_summary(Compensation::PaidPlusProduct, Some(Paisa::new(100))),
            "Rs 1 + product"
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

    fn ctx(compensation: Compensation, actor: Option<DealSide>) -> NoteContext<'static> {
        NoteContext {
            title: "Winter lawn",
            brand_name: "Noor Threads",
            creator_name: "Ayesha",
            compensation,
            payment_due: time::macros::date!(2026 - 12 - 30),
            actor,
        }
    }

    #[test]
    fn notifications_go_to_the_other_side() {
        let fields = ActionFields {
            decline_reason: Some("Busy".into()),
            cancel_reason: Some("Postponed".into()),
            dispute_reason: Some("Post deleted".into()),
            revision_note: Some("Show the label".into()),
            payment_reference: Some("TXN-9".into()),
            ..ActionFields::default()
        };
        let paid = ctx(Compensation::Paid, None);
        let notes = |action| notes_for(action, &paid, &fields);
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

        let submitted = notes(DealAction::Submit);
        assert_eq!(
            (submitted[0].to, submitted[0].kind),
            (DealSide::Brand, "deliverable_submitted")
        );
        let revision = notes(DealAction::RequestRevision);
        assert_eq!(
            (revision[0].to, revision[0].kind),
            (DealSide::Creator, "revision_requested")
        );
        assert!(revision[0].body.contains("Show the label"));
        let approved = notes(DealAction::Approve);
        assert_eq!(approved[0].kind, "deliverable_approved");
        assert!(approved[0].body.contains("Payment is due by 30 Dec 2026"));
        let marked = notes(DealAction::MarkPaid);
        assert_eq!(
            (marked[0].to, marked[0].kind),
            (DealSide::Creator, "payment_marked")
        );
        assert!(marked[0].title.contains("marked the deal as paid"));
        assert!(marked[0].body.contains("Reference: TXN-9"));
        let completed = notes(DealAction::ConfirmPayment);
        assert_eq!(
            completed.iter().map(|n| (n.to, n.kind)).collect::<Vec<_>>(),
            [
                (DealSide::Brand, "deal_completed"),
                (DealSide::Creator, "deal_completed")
            ]
        );

        // Barter wording: the product instead of a payment.
        let barter = ctx(Compensation::Barter, None);
        let approved = notes_for(DealAction::Approve, &barter, &fields);
        assert!(approved[0].body.contains("The product is due by"));
        let delivered = notes_for(DealAction::MarkPaid, &barter, &fields);
        assert!(delivered[0].title.contains("product as delivered"));
        let completed = notes_for(DealAction::ConfirmPayment, &barter, &fields);
        assert!(completed[0].title.contains("received the product"));

        // A dispute goes to the side that did not open it.
        let by_creator = notes_for(
            DealAction::Dispute,
            &ctx(Compensation::Paid, Some(DealSide::Creator)),
            &fields,
        );
        assert_eq!(by_creator[0].to, DealSide::Brand);
        assert_eq!(by_creator[0].title, "Ayesha opened a dispute");
        assert!(by_creator[0].body.contains("Reason: Post deleted"));
        let by_brand = notes_for(
            DealAction::Dispute,
            &ctx(Compensation::Paid, Some(DealSide::Brand)),
            &fields,
        );
        assert_eq!(by_brand[0].to, DealSide::Creator);
        assert_eq!(by_brand[0].kind, "deal_disputed");
    }

    #[test]
    fn admin_resolutions_notify_both_sides() {
        let paid = ctx(Compensation::Paid, None);
        let fields = ActionFields {
            resolution_note: Some("Post restored.".into()),
            ..ActionFields::default()
        };
        let resolved = notes_for(DealAction::ResolveCompleted, &paid, &fields);
        assert_eq!(
            resolved.iter().map(|n| (n.to, n.kind)).collect::<Vec<_>>(),
            [
                (DealSide::Brand, "dispute_resolved_completed"),
                (DealSide::Creator, "dispute_resolved_completed")
            ]
        );
        assert!(
            resolved[0]
                .body
                .contains("closed it as completed. Note: Post restored.")
        );
        let cancelled = notes_for(DealAction::ResolveCancelled, &paid, &fields);
        assert_eq!(cancelled[1].kind, "dispute_resolved_cancelled");
        assert_eq!(cancelled[1].title, "Dispute resolved: deal cancelled");
    }

    #[test]
    fn action_bodies() {
        let reason = |text: &str| ActionInput {
            reason: Some(text.to_owned()),
            ..ActionInput::default()
        };
        assert_eq!(
            ActionFields::validate(DealAction::Accept, &ActionInput::default()),
            Ok(ActionFields::default())
        );
        assert_eq!(
            ActionFields::validate(DealAction::Decline, &ActionInput::default()),
            Ok(ActionFields::default())
        );
        let declined =
            ActionFields::validate(DealAction::Decline, &reason("  Busy   this month ")).unwrap();
        assert_eq!(declined.decline_reason.as_deref(), Some("Busy this month"));
        let errors = ActionFields::validate(DealAction::Cancel, &ActionInput::default())
            .expect_err("reason required");
        assert!(errors.message_for("reason").is_some());
        assert!(ActionFields::validate(DealAction::Cancel, &reason(&"x".repeat(501))).is_err());
        let cancelled =
            ActionFields::validate(DealAction::Cancel, &reason("Campaign postponed")).unwrap();
        assert_eq!(
            cancelled.cancel_reason.as_deref(),
            Some("Campaign postponed")
        );

        // Dispute: a reason of 1-1000 characters.
        assert!(ActionFields::validate(DealAction::Dispute, &ActionInput::default()).is_err());
        assert!(ActionFields::validate(DealAction::Dispute, &reason(&"x".repeat(1001))).is_err());
        assert_eq!(
            ActionFields::validate(DealAction::Dispute, &reason("Post was deleted"))
                .unwrap()
                .dispute_reason
                .as_deref(),
            Some("Post was deleted")
        );

        // Request revision: a note of 1-1000 characters.
        let note = |text: &str| ActionInput {
            note: Some(text.to_owned()),
            ..ActionInput::default()
        };
        let errors = ActionFields::validate(DealAction::RequestRevision, &note("  "))
            .expect_err("note required");
        assert!(errors.message_for("note").is_some());
        assert!(
            ActionFields::validate(DealAction::RequestRevision, &note(&"x".repeat(1001))).is_err()
        );
        assert_eq!(
            ActionFields::validate(DealAction::RequestRevision, &note("Show the label"))
                .unwrap()
                .revision_note
                .as_deref(),
            Some("Show the label")
        );

        // Submit: an Instagram post or reel link.
        let post = |url: &str| ActionInput {
            post_url: Some(url.to_owned()),
            ..ActionInput::default()
        };
        let errors = ActionFields::validate(DealAction::Submit, &ActionInput::default())
            .expect_err("post_url required");
        assert!(errors.message_for("post_url").is_some());
        assert!(
            ActionFields::validate(DealAction::Submit, &post("https://example.com/p/x")).is_err()
        );
        let submitted = ActionFields::validate(
            DealAction::Submit,
            &post("instagram.com/reel/C0deAbc123x?igsh=1"),
        )
        .unwrap();
        assert_eq!(
            submitted.post.map(|p| p.url),
            Some("https://www.instagram.com/reel/C0deAbc123x/".to_owned())
        );

        // Mark paid: an optional single-line reference up to 200 characters.
        let reference = |text: &str| ActionInput {
            reference: Some(text.to_owned()),
            ..ActionInput::default()
        };
        assert_eq!(
            ActionFields::validate(DealAction::MarkPaid, &ActionInput::default()),
            Ok(ActionFields::default())
        );
        assert_eq!(
            ActionFields::validate(DealAction::MarkPaid, &reference(" IBFT  4411 "))
                .unwrap()
                .payment_reference
                .as_deref(),
            Some("IBFT 4411")
        );
        let errors = ActionFields::validate(DealAction::MarkPaid, &reference(&"r".repeat(201)))
            .expect_err("too long");
        assert!(errors.message_for("reference").is_some());
    }

    #[test]
    fn star_strings() {
        assert_eq!(stars(4), "\u{2605}\u{2605}\u{2605}\u{2605}\u{2606} (4/5)");
        assert_eq!(stars(1).chars().filter(|c| *c == '\u{2605}').count(), 1);
    }
}
