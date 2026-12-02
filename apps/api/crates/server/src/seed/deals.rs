//! Demo deals: offers between the demo brands and creators in every status, with their
//! chat messages, notifications and reviews.
//!
//! - C5: two open offers (one expiring within hours), an accepted deal with chat, and
//!   declined, withdrawn, expired and cancelled ones.
//! - C6: a submitted deal (with a verified post), an approved deal whose payment is
//!   overdue (so `payment_reminders` has work), a paid deal awaiting confirmation, a
//!   completed deal with both reviews, a completed barter deal with one review, and a
//!   disputed deal. brand1 has two deals marked paid on time, so its pays-on-time score
//!   shows.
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
use crate::deals::view::{DealSide, PostMetrics, deal_path};
use crate::repo;
use crate::repo::notifications::NotificationParams;
use crate::repo::seed::{SeedDeal, SeedNotification, SeedReview};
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
    /// How far the deal got after acceptance (C6 statuses).
    pub delivery: Delivery,
    /// Reviews of a completed deal: reviewer, stars, comment.
    pub reviews: &'static [(Sender, i16, Option<&'static str>)],
}

/// The delivery and payment steps of a demo deal, in hours after the offer was sent.
#[derive(Debug, Clone, Copy)]
pub struct Delivery {
    /// The creator submitted their post (the newest stored post before then stands in).
    pub submitted_after_hours: Option<i64>,
    pub approved_after_hours: Option<i64>,
    /// The brand marked it paid (for barter: product delivered).
    pub paid_after_hours: Option<i64>,
    pub completed_after_hours: Option<i64>,
    pub disputed_after_hours: Option<i64>,
    pub disputed_by: Option<Sender>,
    pub dispute_reason: Option<&'static str>,
    pub payment_reference: Option<&'static str>,
}

impl Delivery {
    pub const NONE: Self = Self {
        submitted_after_hours: None,
        approved_after_hours: None,
        paid_after_hours: None,
        completed_after_hours: None,
        disputed_after_hours: None,
        disputed_by: None,
        dispute_reason: None,
        payment_reference: None,
    };
}

pub const DEMO_DEALS: [DemoDeal; 13] = [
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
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
        delivery: Delivery::NONE,
        reviews: &[],
    },
    // ------------------------------------------------------------ C6
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "lift.with.danish",
        title: "Athleisure kurta gym reel",
        brief: "Train in our new athleisure kurta and show it moves with you.\nOne set of squats, one stretch, and a close-up of the fabric.",
        deliverables: &[(
            DeliverableKind::Reel,
            1,
            Some("Gym or park, 20 to 40 seconds"),
        )],
        compensation: Compensation::Paid,
        amount_paisa: Some(1_800_000),
        product_details: None,
        status: DealStatus::Submitted,
        sent_hours_ago: 192,
        accepted_after_hours: Some(6),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 10,
        payment_days: 7,
        messages: &[
            (
                Sender::Brand,
                25,
                "Salam Danish! Sending sizes M and L today, keep the one that fits.",
            ),
            (
                Sender::Creator,
                900,
                "Got them, the M is perfect. Shooting at the gym tomorrow morning.",
            ),
            (
                Sender::Creator,
                8_650,
                "Reel is live! I submitted the link here.",
            ),
        ],
        delivery: Delivery {
            submitted_after_hours: Some(150),
            ..Delivery::NONE
        },
        reviews: &[],
    },
    DemoDeal {
        brand_email: "brand3@demo.pk",
        creator: "gadget.wala.pk",
        title: "Budget earbuds honest review",
        brief: "Use our Byte Buds for a week and give an honest review.\nCover battery life, call quality and the case.",
        deliverables: &[
            (DeliverableKind::Reel, 1, None),
            (DeliverableKind::Story, 2, Some("Link sticker to our store")),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(900_000),
        product_details: None,
        // Approved long ago; payment is overdue.
        status: DealStatus::Approved,
        sent_hours_ago: 600,
        accepted_after_hours: Some(10),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 9,
        payment_days: 5,
        messages: &[
            (
                Sender::Creator,
                120,
                "Earbuds received. Running the battery test all week.",
            ),
            (
                Sender::Brand,
                300,
                "Great! Please mention the 30-hour battery and the charging case.",
            ),
            (
                Sender::Brand,
                10_820,
                "Approved, thanks Usman! Our accounts team will send the payment.",
            ),
        ],
        delivery: Delivery {
            submitted_after_hours: Some(168),
            approved_after_hours: Some(190),
            ..Delivery::NONE
        },
        reviews: &[],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "hijab.by.hira",
        title: "Ramadan abaya edit",
        brief: "Style our Ramadan abayas for iftar and taraweeh.\nTwo looks, soft lighting, and tag @noorthreads.demo.",
        deliverables: &[
            (DeliverableKind::Carousel, 1, Some("6 to 10 photos")),
            (DeliverableKind::Story, 2, None),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(2_200_000),
        product_details: None,
        status: DealStatus::Paid,
        sent_hours_ago: 480,
        accepted_after_hours: Some(8),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 10,
        payment_days: 7,
        messages: &[
            (
                Sender::Brand,
                40,
                "Salam Hira! Which abaya size should we send?",
            ),
            (Sender::Creator, 100, "Medium please, thank you!"),
            (
                Sender::Brand,
                22_325,
                "Payment sent by bank transfer. Please confirm once you see it.",
            ),
        ],
        delivery: Delivery {
            submitted_after_hours: Some(168),
            approved_after_hours: Some(200),
            paid_after_hours: Some(380),
            payment_reference: Some("Meezan IBFT 7781 2290"),
            ..Delivery::NONE
        },
        reviews: &[],
    },
    DemoDeal {
        brand_email: "brand1@demo.pk",
        creator: "ayesha.threads",
        title: "Autumn khaddar lookbook",
        brief: "Shoot our autumn khaddar collection as a lookbook.\nThree outfits, natural light, and the fabric texture up close.",
        deliverables: &[
            (DeliverableKind::Carousel, 1, None),
            (DeliverableKind::Reel, 1, Some("Outfit transitions")),
        ],
        compensation: Compensation::Paid,
        amount_paisa: Some(2_000_000),
        product_details: None,
        status: DealStatus::Completed,
        sent_hours_ago: 960,
        accepted_after_hours: Some(12),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 12,
        payment_days: 7,
        messages: &[
            (
                Sender::Creator,
                60,
                "Khaddar pieces received, the colours are lovely!",
            ),
            (
                Sender::Brand,
                19_050,
                "Thank you Ayesha, the lookbook did really well for us.",
            ),
        ],
        delivery: Delivery {
            submitted_after_hours: Some(216),
            approved_after_hours: Some(240),
            paid_after_hours: Some(300),
            completed_after_hours: Some(330),
            payment_reference: Some("JazzCash TXN 0098 4471"),
            ..Delivery::NONE
        },
        reviews: &[
            (
                Sender::Brand,
                5,
                Some("Gorgeous styling and delivered two days early. Our khaddar sold out!"),
            ),
            (
                Sender::Creator,
                5,
                Some("Clear brief, quick approvals and paid well before the due date."),
            ),
        ],
    },
    DemoDeal {
        brand_email: "brand2@demo.pk",
        creator: "sialkot.drives",
        title: "Road trip snack box reel",
        brief: "Take our road trip snack box on a drive and rate every snack.\nKeep it fun, and show the box in the first shot.",
        deliverables: &[(DeliverableKind::Reel, 1, None)],
        compensation: Compensation::Paid,
        amount_paisa: Some(1_000_000),
        product_details: None,
        status: DealStatus::Disputed,
        sent_hours_ago: 360,
        accepted_after_hours: Some(5),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 8,
        payment_days: 7,
        messages: &[
            (
                Sender::Creator,
                30,
                "Snack box received, road trip on Saturday!",
            ),
            (
                Sender::Brand,
                11_100,
                "The reel isn't on your profile anymore?",
            ),
            (
                Sender::Creator,
                11_160,
                "Instagram muted it for the music. I'll re-upload this week.",
            ),
        ],
        delivery: Delivery {
            submitted_after_hours: Some(120),
            disputed_after_hours: Some(200),
            disputed_by: Some(Sender::Brand),
            dispute_reason: Some(
                "The reel was taken down two days after it went up, so our campaign link stopped working.",
            ),
            ..Delivery::NONE
        },
        reviews: &[],
    },
    DemoDeal {
        brand_email: "brand2@demo.pk",
        creator: "mama.ki.diary",
        title: "Biryani masala family taste test",
        brief: "Cook biryani with our masala for the family and film their honest reactions.",
        deliverables: &[
            (DeliverableKind::Reel, 1, None),
            (DeliverableKind::Story, 2, None),
        ],
        compensation: Compensation::Barter,
        amount_paisa: None,
        product_details: Some("Six Masala Box biryani kits and a steel handi."),
        status: DealStatus::Completed,
        sent_hours_ago: 720,
        accepted_after_hours: Some(4),
        closed_after_hours: None,
        decline_reason: None,
        cancel_reason: None,
        deadline_days: 7,
        payment_days: 2,
        messages: &[(
            Sender::Creator,
            45,
            "Kits arrived, the kids are already excited!",
        )],
        delivery: Delivery {
            submitted_after_hours: Some(100),
            approved_after_hours: Some(110),
            paid_after_hours: Some(115),
            completed_after_hours: Some(140),
            payment_reference: Some("TCS 7723 1180 54"),
            ..Delivery::NONE
        },
        // The creator has not reviewed yet (`can_review` stays true for her).
        reviews: &[(
            Sender::Brand,
            4,
            Some("Lovely video, the kids' reactions were priceless. A day late, but worth it."),
        )],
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
    submitted: Option<OffsetDateTime>,
    approved: Option<OffsetDateTime>,
    paid: Option<OffsetDateTime>,
    completed: Option<OffsetDateTime>,
    disputed: Option<OffsetDateTime>,
    closed: Option<OffsetDateTime>,
}

impl Times {
    fn of(demo: &DemoDeal, now: OffsetDateTime) -> Self {
        let sent = now - Duration::hours(demo.sent_hours_ago);
        let at = |hours: Option<i64>| hours.map(|h| sent + Duration::hours(h));
        let expires = sent + OFFER_LIFETIME;
        let delivery = &demo.delivery;
        let completed = at(delivery.completed_after_hours);
        let closed = match demo.status {
            DealStatus::Expired => Some(expires + Duration::minutes(1)),
            DealStatus::Completed => completed,
            _ => at(demo.closed_after_hours),
        };
        Self {
            sent,
            expires,
            accepted: at(demo.accepted_after_hours),
            submitted: at(delivery.submitted_after_hours),
            approved: at(delivery.approved_after_hours),
            paid: at(delivery.paid_after_hours),
            completed,
            disputed: at(delivery.disputed_after_hours),
            closed,
        }
    }

    fn latest(&self) -> OffsetDateTime {
        [
            self.accepted,
            self.submitted,
            self.approved,
            self.paid,
            self.completed,
            self.disputed,
            self.closed,
        ]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or(self.sent)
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
    let (post_url, post_metrics) = match times.submitted {
        Some(submitted) => demo_post(conn, creator.user_id, submitted).await?,
        None => (None, None),
    };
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
            submitted_at: times.submitted,
            approved_at: times.approved,
            paid_marked_at: times.paid,
            completed_at: times.completed,
            disputed_at: times.disputed,
            closed_at: times.closed,
            post_url: post_url.as_deref(),
            post_metrics,
            payment_reference: demo.delivery.payment_reference,
            dispute_reason: demo.delivery.dispute_reason,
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
    if let Some(completed) = times.completed {
        insert_reviews(conn, demo, brand, creator, id, completed).await?;
    }
    let recipients = Recipients {
        demo,
        brand,
        creator,
        deal_id: id,
    };
    for mut note in notifications(&recipients, &times) {
        // Offer notifications name the reply-by date, like the live ones.
        if note.kind == "offer_received" {
            note = note.with_date(domain::calendar::karachi_date(times.expires));
        }
        repo::seed::insert_notification(&mut *conn, &note.as_row()).await?;
    }
    tracing::info!(deal_id = %id, status = demo.status.as_str(), "demo deal created");
    Ok(Some(id))
}

/// The creator's stored post from before `submitted` stands in as the deliverable:
/// `(post_url, post_metrics)`.
async fn demo_post(
    conn: &mut PgConnection,
    creator_id: Uuid,
    submitted: OffsetDateTime,
) -> Result<(Option<String>, Option<serde_json::Value>), SeedError> {
    let Some(post) = repo::seed::post_before(&mut *conn, creator_id, submitted).await? else {
        return Ok((None, None));
    };
    let metrics = serde_json::to_value(PostMetrics {
        media_id: post.id,
        media_type: post.media_type,
        likes: i64::from(post.like_count),
        comments: i64::from(post.comments_count),
        posted_at: post.posted_at,
        fetched_at: submitted,
        thumbnail_url: post.thumbnail_url,
    })
    .context("post metrics")?;
    Ok((Some(post.permalink), Some(metrics)))
}

/// The reviews of a completed demo deal, a few hours after completion.
async fn insert_reviews(
    conn: &mut PgConnection,
    demo: &DemoDeal,
    brand: &BrandSummary,
    creator: &CreatorSummary,
    deal_id: Uuid,
    completed: OffsetDateTime,
) -> Result<(), SeedError> {
    for (offset, (from, rating, comment)) in (1_i64..).zip(demo.reviews) {
        let (author_id, subject_id) = match from {
            Sender::Brand => (brand.user_id, creator.user_id),
            Sender::Creator => (creator.user_id, brand.user_id),
        };
        repo::seed::insert_review(
            &mut *conn,
            &SeedReview {
                deal_id,
                reviewer_id: author_id,
                reviewee_id: subject_id,
                rating: *rating,
                comment: *comment,
                created_at: completed + Duration::hours(3 * offset),
            },
        )
        .await?;
    }
    Ok(())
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
    params: NotificationParams,
}

impl Note {
    fn as_row(&self) -> SeedNotification<'_> {
        SeedNotification {
            user_id: self.user_id,
            kind: self.kind,
            title: &self.title,
            body: &self.body,
            link: &self.link,
            params: self.params.to_json(),
            read_at: self.read.then_some(self.at + Duration::minutes(30)),
            created_at: self.at,
        }
    }

    /// Adds the other party's free text (a reason or note) to the params.
    fn with_text(mut self, text: Option<&str>) -> Self {
        self.params.text = text.map(str::to_owned);
        self
    }

    /// Adds the date the notification mentions (`YYYY-MM-DD`, Asia/Karachi).
    fn with_date(mut self, date: time::Date) -> Self {
        self.params.date = Some(date.to_string());
        self
    }
}

/// Who a demo deal's notifications go to.
#[derive(Clone, Copy)]
struct Recipients<'a> {
    demo: &'a DemoDeal,
    brand: &'a BrandSummary,
    creator: &'a CreatorSummary,
    deal_id: Uuid,
}

impl Recipients<'_> {
    /// A notification to `side` (linking to its deal room, with the deal's params).
    fn note(
        &self,
        side: DealSide,
        kind: &'static str,
        title: String,
        body: String,
        read: bool,
        at: OffsetDateTime,
    ) -> Note {
        let (user_id, other_party) = match side {
            DealSide::Brand => (self.brand.user_id, self.creator.display_name),
            DealSide::Creator => (self.creator.user_id, self.brand.brand_name),
        };
        Note {
            user_id,
            kind,
            title,
            body,
            link: deal_path(side, self.deal_id),
            read,
            at,
            params: deal_params(self.demo, other_party),
        }
    }
}

/// The params every demo deal notification carries; `other_party` is the recipient's
/// counterpart.
fn deal_params(demo: &DemoDeal, other_party: &str) -> NotificationParams {
    NotificationParams {
        deal_title: Some(demo.title.to_owned()),
        other_party: Some(other_party.to_owned()),
        amount_paisa: demo.amount_paisa,
        compensation: Some(demo.compensation),
        ..NotificationParams::default()
    }
}

/// What both sides would have been notified about so far.
fn notifications(to: &Recipients<'_>, times: &Times) -> Vec<Note> {
    let demo = to.demo;
    let (title, brand_name, creator_name) =
        (demo.title, to.brand.brand_name, to.creator.display_name);
    let to_brand =
        |kind, heading, body, read, at| to.note(DealSide::Brand, kind, heading, body, read, at);
    let to_creator =
        |kind, heading, body, read, at| to.note(DealSide::Creator, kind, heading, body, read, at);
    let closed = times.closed.unwrap_or(times.sent);
    let accepted = times.accepted.unwrap_or(times.sent);
    let mut notes = vec![to_creator(
        "offer_received",
        format!("New offer from {brand_name}"),
        format!("\"{title}\". Open it to accept or decline."),
        demo.status != DealStatus::Offered,
        times.sent,
    )];
    if times.accepted.is_some() {
        notes.push(to_brand(
            "offer_accepted",
            format!("{creator_name} accepted your offer"),
            format!("\"{title}\" is on. The deal room is open: say hello in the chat."),
            true,
            accepted,
        ));
    }
    match demo.status {
        DealStatus::Accepted | DealStatus::Cancelled => {
            if demo.status == DealStatus::Cancelled {
                notes.push(
                    to_creator(
                        "deal_cancelled",
                        format!("{brand_name} cancelled the deal"),
                        format!(
                            "\"{title}\" was cancelled by the brand. Reason: {}",
                            demo.cancel_reason.unwrap_or("none given")
                        ),
                        false,
                        closed,
                    )
                    .with_text(demo.cancel_reason),
                );
            } else if let Some((Sender::Creator, minutes, body)) = demo.messages.last() {
                notes.push(
                    to_brand(
                        "new_message",
                        format!("New message from {creator_name}"),
                        format!("{title}: {body}"),
                        false,
                        accepted + Duration::minutes(*minutes),
                    )
                    .with_text(Some(body)),
                );
            }
        }
        DealStatus::Declined => notes.push(
            to_brand(
                "offer_declined",
                format!("{creator_name} declined your offer"),
                format!(
                    "\"{title}\" was declined. Your Spark was refunded. Their note: {}",
                    demo.decline_reason.unwrap_or("none")
                ),
                false,
                closed,
            )
            .with_text(demo.decline_reason),
        ),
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
        DealStatus::Submitted
        | DealStatus::Approved
        | DealStatus::Paid
        | DealStatus::Completed
        | DealStatus::Disputed => notes.extend(progress_notes(to, times)),
        DealStatus::Offered => {}
    }
    notes
}

/// The delivery, payment, dispute and review notifications of a C6 demo deal. Only the
/// newest step is still unread (reviews stay unread too).
fn progress_notes(to: &Recipients<'_>, times: &Times) -> Vec<Note> {
    let demo = to.demo;
    let (title, brand_name, creator_name) =
        (demo.title, to.brand.brand_name, to.creator.display_name);
    let barter = demo.compensation == Compensation::Barter;
    let note = |side, kind, heading, body, read, at| to.note(side, kind, heading, body, read, at);
    let status = demo.status;
    let mut notes = Vec::new();
    if let Some(at) = times.submitted {
        notes.push(note(
            DealSide::Brand,
            "deliverable_submitted",
            format!("{creator_name} submitted their post"),
            format!("\"{title}\" is ready for your review: approve it or ask for changes."),
            status != DealStatus::Submitted,
            at,
        ));
    }
    if let Some(at) = times.approved {
        let owed = if barter { "The product" } else { "Payment" };
        notes.push(note(
            DealSide::Creator,
            "deliverable_approved",
            format!("{brand_name} approved your post"),
            format!("\"{title}\" is approved. {owed} is due soon."),
            status != DealStatus::Approved,
            at,
        ));
    }
    if let Some(at) = times.paid {
        let heading = if barter {
            format!("{brand_name} marked the product as delivered")
        } else {
            format!("{brand_name} marked the deal as paid")
        };
        let mut marked = note(
            DealSide::Creator,
            "payment_marked",
            heading,
            format!("Confirm once it reaches you to complete \"{title}\"."),
            status != DealStatus::Paid,
            at,
        );
        marked.params.reference = demo.delivery.payment_reference.map(str::to_owned);
        notes.push(marked);
    }
    if let Some(at) = times.completed {
        notes.push(note(
            DealSide::Brand,
            "deal_completed",
            format!("{creator_name} confirmed: deal completed"),
            format!("\"{title}\" is complete. Leave a review for {creator_name}."),
            true,
            at,
        ));
        notes.push(note(
            DealSide::Creator,
            "deal_completed",
            "Deal completed".to_owned(),
            format!("\"{title}\" with {brand_name} is complete. Leave a review for {brand_name}."),
            true,
            at,
        ));
        for (offset, (from, rating, comment)) in (1_i64..).zip(demo.reviews) {
            let (to, reviewer) = match from {
                Sender::Brand => (DealSide::Creator, brand_name),
                Sender::Creator => (DealSide::Brand, creator_name),
            };
            let mut review = note(
                to,
                "review_received",
                format!("{reviewer} left you a review"),
                format!("{rating}/5 for \"{title}\"."),
                false,
                at + Duration::hours(3 * offset),
            )
            .with_text(*comment);
            review.params.rating = Some(*rating);
            notes.push(review);
        }
    }
    if let (Some(at), Some(by)) = (times.disputed, demo.delivery.disputed_by) {
        let (to, opener) = match by {
            Sender::Brand => (DealSide::Creator, brand_name),
            Sender::Creator => (DealSide::Brand, creator_name),
        };
        let reason = demo.delivery.dispute_reason.unwrap_or("none given");
        notes.push(
            note(
                to,
                "deal_disputed",
                format!("{opener} opened a dispute"),
                format!("\"{title}\" is on hold while our team looks into it. Reason: {reason}"),
                false,
                at,
            )
            .with_text(demo.delivery.dispute_reason),
        );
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
            check_progress(demo);
        }
        let statuses: std::collections::HashSet<_> = DEMO_DEALS.iter().map(|d| d.status).collect();
        for status in DealStatus::ALL {
            assert!(statuses.contains(&status), "{status:?}");
        }
        // An approved deal whose payment is overdue (for `payment_reminders`).
        assert!(DEMO_DEALS.iter().any(|d| {
            d.status == DealStatus::Approved
                && (d.deadline_days + d.payment_days + 1) * 24 < d.sent_hours_ago
        }));
        // brand1 has at least two deals marked paid on time (a pays-on-time score).
        let on_time = DEMO_DEALS
            .iter()
            .filter(|d| d.brand_email == "brand1@demo.pk")
            .filter(|d| {
                d.delivery
                    .paid_after_hours
                    .is_some_and(|h| h < (d.deadline_days + d.payment_days) * 24)
            })
            .count();
        assert!(on_time >= 2);
        // A completed deal with both reviews and a completed barter deal.
        assert!(
            DEMO_DEALS
                .iter()
                .any(|d| d.status == DealStatus::Completed && d.reviews.len() == 2)
        );
        assert!(DEMO_DEALS.iter().any(|d| {
            d.status == DealStatus::Completed && d.compensation == Compensation::Barter
        }));
        // One open offer expires within a few hours.
        assert!(
            DEMO_DEALS
                .iter()
                .any(|d| d.status == DealStatus::Offered && (66..72).contains(&d.sent_hours_ago))
        );
    }

    /// Steps happen in order, before now, and only as far as the status says.
    fn check_progress(demo: &DemoDeal) {
        let d = &demo.delivery;
        let steps = [
            demo.accepted_after_hours,
            d.submitted_after_hours,
            d.approved_after_hours,
            d.paid_after_hours,
            d.completed_after_hours,
        ];
        let reached: Vec<i64> = steps.iter().map_while(|s| *s).collect();
        assert!(
            steps.iter().skip(reached.len()).all(Option::is_none),
            "{}: steps skip one",
            demo.title
        );
        assert!(reached.windows(2).all(|w| w[0] < w[1]), "{}", demo.title);
        let expected = match demo.status {
            DealStatus::Offered
            | DealStatus::Declined
            | DealStatus::Withdrawn
            | DealStatus::Expired => 0,
            DealStatus::Accepted | DealStatus::Cancelled => 1,
            DealStatus::Submitted => 2,
            DealStatus::Approved => 3,
            DealStatus::Paid => 4,
            DealStatus::Completed => 5,
            DealStatus::Disputed => reached.len().max(1),
        };
        assert_eq!(reached.len(), expected, "{}", demo.title);
        let last = reached
            .last()
            .copied()
            .max(d.disputed_after_hours)
            .max(demo.closed_after_hours);
        assert!(
            last.is_none_or(|h| h < demo.sent_hours_ago),
            "{} is in the future",
            demo.title
        );
        assert_eq!(
            demo.status == DealStatus::Disputed,
            d.disputed_after_hours.is_some()
                && d.disputed_by.is_some()
                && d.dispute_reason.is_some(),
            "{}",
            demo.title
        );
        if let (Some(disputed), Some(last_step)) = (d.disputed_after_hours, reached.last()) {
            assert!(disputed > *last_step, "{}", demo.title);
        }
        assert!(d.payment_reference.is_none() || d.paid_after_hours.is_some());
        // Reviews only on completed deals, at most one per side.
        assert!(demo.reviews.is_empty() || demo.status == DealStatus::Completed);
        assert!(demo.reviews.len() <= 2);
        if demo.reviews.len() == 2 {
            assert_ne!(demo.reviews[0].0, demo.reviews[1].0, "{}", demo.title);
        }
        for (_, rating, comment) in demo.reviews {
            assert!((1..=5).contains(rating));
            assert!(comment.is_none_or(|c| c.chars().count() <= 500));
        }
        // Chat happens while the deal is open (before it completed or was disputed).
        if let Some(accepted) = demo.accepted_after_hours {
            let end = d
                .completed_after_hours
                .or(d.disputed_after_hours)
                .or(demo.closed_after_hours)
                .unwrap_or(demo.sent_hours_ago);
            for (_, minutes, _) in demo.messages {
                assert!(
                    accepted * 60 + minutes < end * 60,
                    "{}: message after the chat closed",
                    demo.title
                );
            }
        }
    }
}
