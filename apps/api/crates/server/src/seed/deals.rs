//! Demo deals (C5): offers between the demo brands and creators in the statuses C5
//! serves (two open offers, one expiring within hours; an accepted deal with chat; and
//! declined, withdrawn, expired and cancelled ones), with their chat messages and
//! notifications. C6 adds submitted, approved, paid, completed and disputed deals.
//!
//! Sparks follow the real rules through the ledger: every offer holds 1 Spark
//! (`offer_hold`), declined/withdrawn/expired ones refund it (`offer_refund`). A brand
//! whose wallet is empty first gets 1 Spark as `admin_adjust` ("demo seed"), so
//! `wallets.sparks = SUM(spark_ledger.delta)` always holds.
//!
//! Idempotent: a deal is identified by (brand, creator, title); existing ones are left
//! alone. An open offer is skipped if that brand already has another open offer to the
//! creator (e.g. one sent by hand while testing).

use anyhow::Context as _;
use domain::deal::DealStatus;
use domain::offer::{Compensation, Deliverable, DeliverableKind};
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::brands::SEED_NOTE;
use super::{BrandSummary, CreatorSummary, SeedError};
use crate::deals::OFFER_LIFETIME;
use crate::deals::view::{DealSide, deal_path};
use crate::repo;
use crate::repo::seed::{SeedDeal, SeedNotification};
use crate::repo::sparks::{LedgerEntry, LedgerReason};

/// Who wrote a demo chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sender {
    Brand,
    Creator,
}

/// One demo deal. Times are relative to the seed run.
#[derive(Debug, Clone, Copy)]
pub struct DemoDeal {
    pub brand_email: &'static str,
    pub creator: &'static str,
    pub title: &'static str,
    pub brief: &'static str,
    pub deliverables: &'static [(DeliverableKind, u8, Option<&'static str>)],
    pub compensation: Compensation,
    pub amount_paisa: Option<i64>,
    pub product_details: Option<&'static str>,
    pub status: DealStatus,
    /// When the offer was sent, in hours before now.
    pub sent_hours_ago: i64,
    /// Hours after sending that the creator accepted (accepted, cancelled).
    pub accepted_after_hours: Option<i64>,
    /// Hours after sending that the deal closed (declined, withdrawn, cancelled;
    /// expired deals close when they expire).
    pub closed_after_hours: Option<i64>,
    pub decline_reason: Option<&'static str>,
    pub cancel_reason: Option<&'static str>,
    /// Deadline, in days after sending.
    pub deadline_days: i64,
    /// Payment due, in days after the deadline.
    pub payment_days: i64,
    /// Chat: sender, minutes after acceptance, text.
    pub messages: &'static [(Sender, i64, &'static str)],
}

pub const DEMO_DEALS: [DemoDeal; 7] = [
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "hijab.by.hira",
        title: "Eid modest wear lookbook",
        brief: "Style three looks from our Eid modest collection.\nShow how each piece drapes and moves, and tag @noorthreads.demo in every post.",
        deliverables: &[
            (
                DeliverableKind::Reel,
                1,
                Some("30 to 60 seconds, trending audio"),
            ),
            (DeliverableKind::Story, 2, None),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(3_000_000),
        product_details: None,
        status: DealStatus::Offered,
        sent_hours_ago: 6,
        accepted_after_hours: None,
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 14,
        payment_days: 7,
        messages: &[],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "mahnoor.glow",
        title: "Summer lawn and skin routine",
        brief: "A get-ready-with-me: your summer skincare routine, finished in our new lawn print.\nKeep it natural and mention the fabric is breathable.",
        deliverables: &[(DeliverableKind::Reel, 1, None)],
        compensation: Compensation::PaidPlusProduct,
        amount_paisa: Some(1_500_000),
        product_details: Some("One 3-piece lawn suit from the summer collection (worth Rs 8,500)."),
        status: DealStatus::Offered,
        // Expires in about 3 hours.
        sent_hours_ago: 69,
        accepted_after_hours: None,
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 10,
        payment_days: 14,
        messages: &[],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "ayesha.threads",
        title: "Winter shawl collection reel",
        brief: "Introduce our handwoven winter shawls.\nShow two ways to drape them, outdoors if you can, and link our profile in the caption.",
        deliverables: &[
            (DeliverableKind::Reel, 1, Some("Outdoor shoot preferred")),
            (DeliverableKind::Carousel, 1, Some("5 to 8 photos")),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(2_500_000),
        product_details: None,
        status: DealStatus::Accepted,
        sent_hours_ago: 72,
        accepted_after_hours: Some(20),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 12,
        payment_days: 7,
        messages: &[
            (
                Sender::Brand,
                30,
                "Salam Ayesha! So happy you're on board. We'll courier two shawls to you tomorrow.",
            ),
            (
                Sender::Creator,
                95,
                "Walaikum salam! Perfect, I'll shoot this weekend at Lawrence Garden.",
            ),
            (
                Sender::Brand,
                140,
                "Great choice. Please share the draft reel before posting if you can.",
            ),
            (
                Sender::Creator,
                1_300,
                "Shawls received, they're beautiful! Draft coming by Saturday.",
            ),
        ],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "hassan.hasao",
        title: "Lawn sale comedy skit",
        brief: "A short skit about the chaos of a lawn sale, ending with our sale dates.",
        deliverables: &[(DeliverableKind::Reel, 1, None)],
        compensation: Compensation::Paid,
        amount_paisa: Some(2_000_000),
        product_details: None,
        status: DealStatus::Declined,
        sent_hours_ago: 240,
        accepted_after_hours: None,
        closed_after_hours: Some(9),
        decline_reason: Some("Fully booked this month, but please ask me again after Eid!"),
        cancel_reason: None,
        deadline_days: 10,
        payment_days: 7,
        messages: &[],
    },
    DemoDeal {
        brand_email: "brand2@demo.pk",
        creator: "mama.ki.diary",
        title: "Ramadan spice kit for busy moms",
        brief: "Cook one iftar recipe with our spice kit and show how much time it saves.",
        deliverables: &[
            (DeliverableKind::Post, 1, None),
            (DeliverableKind::Story, 3, None),
        ],
        compensation: Compensation::Barter,
        amount_paisa: None,
        product_details: Some("Three Masala Box spice kits (biryani, karahi, haleem)."),
        status: DealStatus::Withdrawn,
        sent_hours_ago: 192,
        accepted_after_hours: None,
        closed_after_hours: Some(26),
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 14,
        payment_days: 0,
        messages: &[],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "northern.diaries",
        title: "Travel outfits for the north",
        brief: "Pack our winter range for a trip up north and show three travel outfits.",
        deliverables: &[
            (DeliverableKind::Carousel, 1, None),
            (DeliverableKind::Story, 2, None),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(1_800_000),
        product_details: None,
        status: DealStatus::Expired,
        sent_hours_ago: 150,
        accepted_after_hours: None,
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 20,
        payment_days: 10,
        messages: &[],
    },
    DemoDeal {
        brand_email: "brand2@demo.pk",
        creator: "karachi.chatkhara",
        title: "Masala Box unboxing and cook-off",
        brief: "Unbox our karahi kit and cook it live-style. Honest reactions only!",
        deliverables: &[(DeliverableKind::Reel, 1, None)],
        compensation: Compensation::Paid,
        amount_paisa: Some(1_200_000),
        product_details: None,
        status: DealStatus::Cancelled,
        sent_hours_ago: 168,
        accepted_after_hours: Some(5),
        closed_after_hours: Some(110),
        decline_reason: None,
        cancel_reason: Some(
            "Our new kits are delayed at the factory, so we have to pause this campaign. Sorry!",
        ),
        deadline_days: 9,
        payment_days: 7,
        messages: &[
            (
                Sender::Creator,
                20,
                "Excited for this! When will the kit arrive?",
            ),
            (
                Sender::Brand,
                300,
                "Should ship by Thursday, we'll confirm with the tracking number.",
            ),
        ],
    },
];

/// A seeded (or already existing) demo deal.
#[derive(Debug, Clone)]
pub struct DealSummary {
    pub id: Option<Uuid>,
    pub brand_email: &'static str,
    pub creator: &'static str,
    pub title: &'static str,
    pub status: DealStatus,
    /// Created by this run.
    pub created: bool,
    /// Not created: the brand already had another open offer to this creator.
    pub skipped: bool,
}

/// Creates the demo deals that don't exist yet.
pub async fn seed(
    conn: &mut PgConnection,
    creators: &[CreatorSummary],
    brands: &[BrandSummary],
    now: OffsetDateTime,
) -> Result<Vec<DealSummary>, SeedError> {
    let mut summaries = Vec::with_capacity(DEMO_DEALS.len());
    for demo in &DEMO_DEALS {
        let brand = brands
            .iter()
            .find(|b| b.email == demo.brand_email)
            .with_context(|| format!("demo brand {} missing", demo.brand_email))?;
        let creator = creators
            .iter()
            .find(|c| c.username == demo.creator)
            .with_context(|| format!("demo creator {} missing", demo.creator))?;
        let mut summary = DealSummary {
            id: None,
            brand_email: demo.brand_email,
            creator: demo.creator,
            title: demo.title,
            status: demo.status,
            created: false,
            skipped: false,
        };
        if let Some(id) =
            repo::seed::find_deal(&mut *conn, brand.user_id, creator.user_id, demo.title).await?
        {
            summary.id = Some(id);
        } else if let Some(id) = create(conn, demo, brand, creator, now).await? {
            summary.id = Some(id);
            summary.created = true;
        } else {
            summary.skipped = true;
        }
        summaries.push(summary);
    }
    Ok(summaries)
}

/// The deal's timestamps.
struct Times {
    sent: OffsetDateTime,
    expires: OffsetDateTime,
    accepted: Option<OffsetDateTime>,
    closed: Option<OffsetDateTime>,
}

impl Times {
    fn of(demo: &DemoDeal, now: OffsetDateTime) -> Self {
        let sent = now - Duration::hours(demo.sent_hours_ago);
        let expires = sent + OFFER_LIFETIME;
        let closed = match demo.status {
            DealStatus::Expired => Some(expires + Duration::minutes(1)),
            _ => demo.closed_after_hours.map(|h| sent + Duration::hours(h)),
        };
        Self {
            sent,
            expires,
            accepted: demo.accepted_after_hours.map(|h| sent + Duration::hours(h)),
            closed,
        }
    }

    fn latest(&self) -> OffsetDateTime {
        self.closed.or(self.accepted).unwrap_or(self.sent)
    }
}

async fn create(
    conn: &mut PgConnection,
    demo: &DemoDeal,
    brand: &BrandSummary,
    creator: &CreatorSummary,
    now: OffsetDateTime,
) -> Result<Option<Uuid>, SeedError> {
    let id = Uuid::now_v7();
    let times = Times::of(demo, now);
    let deliverables: Vec<Deliverable> = demo
        .deliverables
        .iter()
        .map(|(kind, count, notes)| Deliverable {
            kind: *kind,
            count: *count,
            notes: notes.map(str::to_owned),
        })
        .collect();
    let deadline = (times.sent + Duration::days(demo.deadline_days)).date();
    let inserted = repo::seed::insert_deal(
        &mut *conn,
        &SeedDeal {
            id,
            brand_id: brand.user_id,
            creator_id: creator.user_id,
            title: demo.title,
            brief: demo.brief,
            deliverables: serde_json::to_value(&deliverables).context("deliverables")?,
            compensation: demo.compensation.as_str(),
            amount_paisa: demo.amount_paisa,
            product_details: demo.product_details,
            deadline,
            payment_due: deadline + Duration::days(demo.payment_days),
            status: demo.status.as_str(),
            expires_at: times.expires,
            decline_reason: demo.decline_reason,
            cancel_reason: demo.cancel_reason,
            accepted_at: times.accepted,
            closed_at: times.closed,
            created_at: times.sent,
            updated_at: times.latest(),
        },
    )
    .await?;
    if !inserted {
        tracing::warn!(
            title = demo.title,
            "demo offer skipped: another offer is open"
        );
        return Ok(None);
    }

    hold_and_refund(conn, demo, brand.user_id, id).await?;
    if let Some(accepted) = times.accepted {
        for (from, minutes, body) in demo.messages {
            let sender = match from {
                Sender::Brand => brand.user_id,
                Sender::Creator => creator.user_id,
            };
            repo::seed::insert_message(
                &mut *conn,
                id,
                sender,
                body,
                accepted + Duration::minutes(*minutes),
            )
            .await?;
        }
    }
    for note in notifications(demo, &times, brand, creator, id) {
        repo::seed::insert_notification(&mut *conn, &note.as_row()).await?;
    }
    tracing::info!(deal_id = %id, status = demo.status.as_str(), "demo deal created");
    Ok(Some(id))
}

/// The offer Spark, and its refund when the offer ended without a deal.
async fn hold_and_refund(
    conn: &mut PgConnection,
    demo: &DemoDeal,
    brand_id: Uuid,
    deal_id: Uuid,
) -> Result<(), SeedError> {
    let balance = repo::profiles::wallet_sparks(&mut *conn, brand_id)
        .await?
        .unwrap_or(0);
    if balance < 1 {
        repo::sparks::record(
            conn,
            &LedgerEntry {
                user_id: brand_id,
                delta: 1,
                reason: LedgerReason::AdminAdjust,
                reference: None,
                note: Some(SEED_NOTE),
            },
        )
        .await?;
    }
    let reference = Some(("deal", deal_id));
    repo::sparks::record(
        conn,
        &LedgerEntry {
            user_id: brand_id,
            delta: -1,
            reason: LedgerReason::OfferHold,
            reference,
            note: Some(SEED_NOTE),
        },
    )
    .await?;
    if matches!(
        demo.status,
        DealStatus::Declined | DealStatus::Withdrawn | DealStatus::Expired
    ) {
        repo::sparks::record(
            conn,
            &LedgerEntry {
                user_id: brand_id,
                delta: 1,
                reason: LedgerReason::OfferRefund,
                reference,
                note: Some(SEED_NOTE),
            },
        )
        .await?;
    }
    Ok(())
}

struct Note {
    user_id: Uuid,
    kind: &'static str,
    title: String,
    body: String,
    link: String,
    read: bool,
    at: OffsetDateTime,
}

impl Note {
    fn as_row(&self) -> SeedNotification<'_> {
        SeedNotification {
            user_id: self.user_id,
            kind: self.kind,
            title: &self.title,
            body: &self.body,
            link: &self.link,
            read_at: self.read.then_some(self.at + Duration::minutes(30)),
            created_at: self.at,
        }
    }
}

/// What both sides would have been notified about so far.
fn notifications(
    demo: &DemoDeal,
    times: &Times,
    brand: &BrandSummary,
    creator: &CreatorSummary,
    id: Uuid,
) -> Vec<Note> {
    let (title, brand_name, creator_name) = (demo.title, brand.brand_name, creator.display_name);
    let to_brand = |kind, heading: String, body: String, read, at| Note {
        user_id: brand.user_id,
        kind,
        title: heading,
        body,
        link: deal_path(DealSide::Brand, id),
        read,
        at,
    };
    let to_creator = |kind, heading: String, body: String, read, at| Note {
        user_id: creator.user_id,
        kind,
        title: heading,
        body,
        link: deal_path(DealSide::Creator, id),
        read,
        at,
    };
    let closed = times.closed.unwrap_or(times.sent);
    let accepted = times.accepted.unwrap_or(times.sent);
    let mut notes = vec![to_creator(
        "offer_received",
        format!("New offer from {brand_name}"),
        format!("\"{title}\". Open it to accept or decline."),
        demo.status != DealStatus::Offered,
        times.sent,
    )];
    match demo.status {
        DealStatus::Accepted | DealStatus::Cancelled => {
            notes.push(to_brand(
                "offer_accepted",
                format!("{creator_name} accepted your offer"),
                format!("\"{title}\" is on. The deal room is open: say hello in the chat."),
                true,
                accepted,
            ));
            if demo.status == DealStatus::Cancelled {
                notes.push(to_creator(
                    "deal_cancelled",
                    format!("{brand_name} cancelled the deal"),
                    format!(
                        "\"{title}\" was cancelled by the brand. Reason: {}",
                        demo.cancel_reason.unwrap_or("none given")
                    ),
                    false,
                    closed,
                ));
            } else if let Some((Sender::Creator, minutes, body)) = demo.messages.last() {
                notes.push(to_brand(
                    "new_message",
                    format!("New message from {creator_name}"),
                    format!("{title}: {body}"),
                    false,
                    accepted + Duration::minutes(*minutes),
                ));
            }
        }
        DealStatus::Declined => notes.push(to_brand(
            "offer_declined",
            format!("{creator_name} declined your offer"),
            format!(
                "\"{title}\" was declined. Your Spark was refunded. Their note: {}",
                demo.decline_reason.unwrap_or("none")
            ),
            false,
            closed,
        )),
        DealStatus::Withdrawn => notes.push(to_creator(
            "offer_withdrawn",
            format!("{brand_name} withdrew their offer"),
            format!("The offer \"{title}\" is no longer available."),
            false,
            closed,
        )),
        DealStatus::Expired => {
            notes.push(to_brand(
                "offer_expired",
                format!("Your offer to {creator_name} expired"),
                format!("\"{title}\" got no reply within 72 hours. Your Spark was refunded."),
                false,
                closed,
            ));
            notes.push(to_creator(
                "offer_expired",
                "An offer expired".to_owned(),
                format!("The offer \"{title}\" from {brand_name} expired before you replied."),
                true,
                closed,
            ));
        }
        DealStatus::Offered
        | DealStatus::Submitted
        | DealStatus::Approved
        | DealStatus::Paid
        | DealStatus::Completed
        | DealStatus::Disputed => {}
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::{DEMO_BRANDS, DEMO_CREATORS};

    #[test]
    fn demo_deals_follow_the_rules() {
        let mut open_pairs = std::collections::HashSet::new();
        for demo in &DEMO_DEALS {
            let creator = DEMO_CREATORS
                .iter()
                .find(|c| c.username == demo.creator)
                .unwrap_or_else(|| panic!("{} is not a demo creator", demo.creator));
            assert!(
                DEMO_BRANDS.iter().any(|b| b.email == demo.brand_email),
                "{}",
                demo.brand_email
            );
            // Offer rules: paid-only creators get cash; money fields match the kind.
            assert!(
                !(creator.paid_only && demo.compensation == Compensation::Barter),
                "{}",
                demo.title
            );
            assert_eq!(demo.amount_paisa.is_some(), demo.compensation.has_cash());
            assert_eq!(
                demo.product_details.is_some(),
                demo.compensation.has_product()
            );
            assert!((3..=120).contains(&demo.title.chars().count()));
            assert!((1..=10).contains(&demo.deliverables.len()));
            // Only accepted-at-some-point deals have chat.
            assert!(demo.messages.is_empty() || demo.accepted_after_hours.is_some());
            if demo.status == DealStatus::Offered {
                assert!(demo.sent_hours_ago < 72, "{} would be expired", demo.title);
                assert!(open_pairs.insert((demo.brand_email, demo.creator)));
            }
        }
        let statuses: std::collections::HashSet<_> = DEMO_DEALS.iter().map(|d| d.status).collect();
        for status in [
            DealStatus::Offered,
            DealStatus::Accepted,
            DealStatus::Declined,
            DealStatus::Withdrawn,
            DealStatus::Expired,
            DealStatus::Cancelled,
        ] {
            assert!(statuses.contains(&status), "{status:?}");
        }
        // One open offer expires within a few hours.
        assert!(
            DEMO_DEALS
                .iter()
                .any(|d| d.status == DealStatus::Offered && (66..72).contains(&d.sent_hours_ago))
        );
    }
}
