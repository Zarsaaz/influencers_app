//! Demo campaigns (C7): four campaigns from brand1 "Noor Threads" (Brand Pass) across
//! niches, one of them closed, with applications from the demo creators in every
//! status:
//!
//! - `pending`, `shortlisted` and `rejected` ones, each with the notifications the
//!   brand and the creator would have received;
//! - one `converted` application, turned into an offer through the real offer path
//!   ([`deals::place_offer`]: the deal carries `campaign_id`, the Spark hold is in the
//!   ledger, the creator has an `offer_received` notification);
//! - `karachi.chatkhara` (no Creator Pass) has 4 of the 5 free applications of this
//!   month, so one more application uses up the quota.
//!
//! Application times stay inside the current Asia/Karachi month, so they count towards
//! this month's quota whenever the seed runs.
//!
//! Idempotent: a campaign is identified by (brand, title) and an application by
//! (campaign, creator); existing ones are left alone. If the offer can't be sent (e.g.
//! brand1 already has an open offer to that creator), the application stays
//! `shortlisted` and the run goes on.

use anyhow::Context as _;
use domain::calendar::karachi_midnight;
use domain::campaign::{ApplicationStatus, CampaignStatus, month_start};
use domain::offer::{Compensation, Deliverable, DeliverableKind, Offer};
use domain::{Paisa, calendar};
use sqlx::{Connection as _, PgConnection};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::brands::SEED_NOTE;
use super::{BrandSummary, CreatorSummary, SeedError};
use crate::campaigns::view::{brand_campaign_path, creator_campaign_path};
use crate::deals::{self, OfferSource};
use crate::repo;
use crate::repo::notifications::NotificationParams;
use crate::repo::seed::{SeedApplication, SeedCampaign, SeedNotification};
use crate::repo::sparks::{LedgerEntry, LedgerReason};

/// The brand that posts the demo campaigns (it holds the Brand Pass).
pub const CAMPAIGN_BRAND: &str = "brand1@demo.pk";
/// The demo creator who has used 4 of this month's 5 free applications.
pub const NEAR_QUOTA_CREATOR: &str = "karachi.chatkhara";

/// One demo campaign. Times are relative to the seed run.
#[derive(Debug, Clone, Copy)]
pub struct DemoCampaign {
    pub title: &'static str,
    pub description: &'static str,
    pub niche: &'static str,
    pub city: Option<&'static str>,
    pub compensation: Compensation,
    pub budget_paisa: Option<i64>,
    /// What creators get (barter and paid + product).
    pub product_details: Option<&'static str>,
    pub deliverables: &'static [(DeliverableKind, u8, Option<&'static str>)],
    pub status: CampaignStatus,
    pub posted_days_ago: i64,
    /// Last day to apply, in days from today.
    pub deadline_days: i64,
    pub applications: &'static [DemoApplication],
}

/// One demo application.
#[derive(Debug, Clone, Copy)]
pub struct DemoApplication {
    pub creator: &'static str,
    pub pitch: &'static str,
    pub status: ApplicationStatus,
    /// When it was sent, in hours before now (kept inside this month).
    pub sent_hours_ago: i64,
    /// For `converted`: the offer the brand sent.
    pub offer: Option<DemoOffer>,
}

/// The offer made from a converted demo application.
#[derive(Debug, Clone, Copy)]
pub struct DemoOffer {
    pub title: &'static str,
    pub brief: &'static str,
    pub amount_paisa: i64,
    /// Deadline in days from today.
    pub deadline_days: i64,
    /// Payment due, in days after the deadline.
    pub payment_days: i64,
}

pub const DEMO_CAMPAIGNS: [DemoCampaign; 4] = [
    DemoCampaign {
        title: "Winter shawl styling",
        description: "Show three ways to wear one of our winter shawls: to work, to a dawat and on a cold evening out.\nNatural light, Lahore streets welcome. Tag @noorthreads.demo.",
        niche: "fashion",
        city: Some("lahore"),
        compensation: Compensation::Paid,
        budget_paisa: Some(2_000_000),
        product_details: None,
        deliverables: &[
            (DeliverableKind::Reel, 1, Some("30 to 45 seconds")),
            (DeliverableKind::Story, 2, None),
        ],
        status: CampaignStatus::Open,
        posted_days_ago: 3,
        deadline_days: 21,
        applications: &[
            DemoApplication {
                creator: "ayesha.threads",
                pitch: "Shawl season is my favourite content of the year. My winter styling reels averaged 9% engagement last year, mostly Lahore audience.",
                status: ApplicationStatus::Converted,
                sent_hours_ago: 30,
                offer: Some(DemoOffer {
                    title: "Winter shawl styling: three looks",
                    brief: "Three looks with the Pashmina-blend shawl, as pitched.\nTag @noorthreads.demo and use the campaign audio we send.",
                    amount_paisa: 2_000_000,
                    deadline_days: 14,
                    payment_days: 7,
                }),
            },
            DemoApplication {
                creator: "hijab.by.hira",
                pitch: "I can pair the shawls with modest everyday outfits. Most of my followers are women in Lahore aged 18 to 30.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 20,
                offer: None,
            },
            DemoApplication {
                creator: "parhai.with.fatima",
                pitch: "Campus winter looks for students: affordable and warm. Happy to film at my university.",
                status: ApplicationStatus::Rejected,
                sent_hours_ago: 26,
                offer: None,
            },
            DemoApplication {
                creator: NEAR_QUOTA_CREATOR,
                pitch: "Winter in Lahore means street food in a warm shawl. I'd style it on a food walk at Gawalmandi.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 6,
                offer: None,
            },
        ],
    },
    DemoCampaign {
        title: "Lawn launch: get ready with me",
        description: "A get-ready-with-me in our new lawn print: your skincare, then the outfit.\nWe send the suit (yours to keep) plus the fee. Any city.",
        niche: "skincare",
        city: None,
        compensation: Compensation::PaidPlusProduct,
        budget_paisa: Some(1_500_000),
        product_details: Some(
            "One unstitched three-piece lawn suit from the new print (worth Rs 8,500), yours to keep.",
        ),
        deliverables: &[(DeliverableKind::Reel, 1, None)],
        status: CampaignStatus::Open,
        posted_days_ago: 2,
        deadline_days: 30,
        applications: &[
            DemoApplication {
                creator: "mahnoor.glow",
                pitch: "GRWM is my best format: 40k average views. Islamabad weather makes a good humid-day skincare story.",
                status: ApplicationStatus::Shortlisted,
                sent_hours_ago: 18,
                offer: None,
            },
            DemoApplication {
                creator: NEAR_QUOTA_CREATOR,
                pitch: "A Karachi summer GRWM before a food shoot: sweat-proof skin and a breathable suit.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 5,
                offer: None,
            },
            DemoApplication {
                creator: "hassan.hasao",
                pitch: "A comedy GRWM: me trying my sister's skincare routine before a wedding. People share these a lot.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 12,
                offer: None,
            },
        ],
    },
    DemoCampaign {
        title: "Eid modest edit",
        description: "Modest Eid looks from our festive range, filmed in Karachi.\nBarter: you keep two festive suits.",
        niche: "modest_wear",
        city: Some("karachi"),
        compensation: Compensation::Barter,
        budget_paisa: None,
        product_details: Some("Two festive suits from the Eid range (worth Rs 18,000 together)."),
        deliverables: &[(DeliverableKind::Carousel, 1, Some("At least 5 photos"))],
        status: CampaignStatus::Closed,
        posted_days_ago: 6,
        deadline_days: 10,
        applications: &[
            DemoApplication {
                creator: "hijab.by.hira",
                pitch: "Modest Eid styling is exactly my niche. I can do a hijab-friendly carousel with both suits.",
                status: ApplicationStatus::Shortlisted,
                sent_hours_ago: 28,
                offer: None,
            },
            DemoApplication {
                creator: NEAR_QUOTA_CREATOR,
                pitch: "Eid in Karachi: chaand raat food and outfits in one carousel.",
                status: ApplicationStatus::Rejected,
                sent_hours_ago: 27,
                offer: None,
            },
        ],
    },
    DemoCampaign {
        title: "Wear it your way: city street style",
        description: "Style one of our kurtas your way in your own city and show us the streets you love.\nBarter: the kurta is yours.",
        niche: "lifestyle",
        city: None,
        compensation: Compensation::Barter,
        budget_paisa: None,
        product_details: Some("One embroidered kurta in your size (worth Rs 5,500)."),
        deliverables: &[
            (DeliverableKind::Carousel, 1, None),
            (DeliverableKind::Story, 1, None),
        ],
        status: CampaignStatus::Open,
        posted_days_ago: 1,
        deadline_days: 14,
        applications: &[
            DemoApplication {
                creator: NEAR_QUOTA_CREATOR,
                pitch: "Burns Road at night, kurta on: Karachi's food street is the best backdrop.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 3,
                offer: None,
            },
            DemoApplication {
                creator: "northern.diaries",
                pitch: "Peshawar's old city in a kurta: Qissa Khwani bazaar, chai and the colours of the walls.",
                status: ApplicationStatus::Pending,
                sent_hours_ago: 8,
                offer: None,
            },
        ],
    },
];

/// A seeded (or already existing) demo campaign.
#[derive(Debug, Clone)]
pub struct CampaignSummary {
    pub id: Uuid,
    pub title: &'static str,
    pub status: CampaignStatus,
    /// Created by this run.
    pub created: bool,
    /// Applications created by this run.
    pub new_applications: usize,
    /// The deal made from the converted application in this run, if any.
    pub converted_deal: Option<Uuid>,
}

/// Creates the demo campaigns and applications that don't exist yet.
pub async fn seed(
    conn: &mut PgConnection,
    creators: &[CreatorSummary],
    brands: &[BrandSummary],
    now: OffsetDateTime,
) -> Result<Vec<CampaignSummary>, SeedError> {
    let brand = brands
        .iter()
        .find(|b| b.email == CAMPAIGN_BRAND)
        .with_context(|| format!("demo brand {CAMPAIGN_BRAND} missing"))?;
    let today = calendar::karachi_date(now);
    // Applications must count for this month's quota.
    let month_began = karachi_midnight(month_start(today)) + Duration::minutes(1);
    let mut summaries = Vec::with_capacity(DEMO_CAMPAIGNS.len());
    for demo in &DEMO_CAMPAIGNS {
        let (id, created) =
            match repo::seed::find_campaign(&mut *conn, brand.user_id, demo.title).await? {
                Some(id) => {
                    // Campaigns seeded before `product_details` existed got their
                    // description as a placeholder (migration); give them the real text.
                    if let Some(details) = demo.product_details {
                        repo::seed::replace_placeholder_product(&mut *conn, id, details).await?;
                    }
                    (id, false)
                }
                None => (insert_campaign(conn, demo, brand, now).await?, true),
            };
        let mut summary = CampaignSummary {
            id,
            title: demo.title,
            status: demo.status,
            created,
            new_applications: 0,
            converted_deal: None,
        };
        for application in demo.applications {
            let creator = creators
                .iter()
                .find(|c| c.username == application.creator)
                .with_context(|| format!("demo creator {} missing", application.creator))?;
            let sent = (now - Duration::hours(application.sent_hours_ago)).max(month_began);
            let context = Context {
                demo,
                campaign_id: id,
                brand,
                creator,
                sent,
            };
            if let Some(deal) = insert_application(conn, &context, application, today).await? {
                summary.new_applications += 1;
                summary.converted_deal = summary.converted_deal.or(deal);
            }
        }
        summaries.push(summary);
    }
    Ok(summaries)
}

async fn insert_campaign(
    conn: &mut PgConnection,
    demo: &DemoCampaign,
    brand: &BrandSummary,
    now: OffsetDateTime,
) -> Result<Uuid, SeedError> {
    let id = Uuid::now_v7();
    let posted = now - Duration::days(demo.posted_days_ago);
    let deliverables = deliverables(demo.deliverables);
    repo::seed::insert_campaign(
        &mut *conn,
        &SeedCampaign {
            id,
            brand_id: brand.user_id,
            title: demo.title,
            description: demo.description,
            niche: demo.niche,
            city: demo.city,
            compensation: demo.compensation.as_str(),
            budget_per_creator_paisa: demo.budget_paisa,
            product_details: demo.product_details,
            deliverables: serde_json::to_value(&deliverables).context("deliverables")?,
            deadline: calendar::karachi_date(now) + Duration::days(demo.deadline_days),
            status: demo.status.as_str(),
            created_at: posted,
            // A closed campaign was closed a day after it was posted.
            updated_at: if demo.status == CampaignStatus::Closed {
                now - Duration::hours(2)
            } else {
                posted
            },
        },
    )
    .await?;
    tracing::info!(campaign_id = %id, title = demo.title, "demo campaign created");
    Ok(id)
}

fn deliverables(items: &[(DeliverableKind, u8, Option<&'static str>)]) -> Vec<Deliverable> {
    items
        .iter()
        .map(|(kind, count, notes)| Deliverable {
            kind: *kind,
            count: *count,
            notes: notes.map(str::to_owned),
        })
        .collect()
}

/// What one demo application belongs to.
struct Context<'a> {
    demo: &'a DemoCampaign,
    campaign_id: Uuid,
    brand: &'a BrandSummary,
    creator: &'a CreatorSummary,
    sent: OffsetDateTime,
}

/// Inserts the application (if missing) with its notifications; a converted one also
/// gets its offer. `None` if it already existed, else `Some(deal id if converted)`.
async fn insert_application(
    conn: &mut PgConnection,
    ctx: &Context<'_>,
    demo: &DemoApplication,
    today: time::Date,
) -> Result<Option<Option<Uuid>>, SeedError> {
    let id = Uuid::now_v7();
    // A converted application starts shortlisted; the offer converts it below.
    let stored_status = match demo.status {
        ApplicationStatus::Converted => ApplicationStatus::Shortlisted,
        status => status,
    };
    let decided = ctx.sent + Duration::hours(2);
    let inserted = repo::seed::insert_application(
        &mut *conn,
        &SeedApplication {
            id,
            campaign_id: ctx.campaign_id,
            creator_id: ctx.creator.user_id,
            pitch: demo.pitch,
            status: stored_status.as_str(),
            created_at: ctx.sent,
            updated_at: if stored_status == ApplicationStatus::Pending {
                ctx.sent
            } else {
                decided
            },
        },
    )
    .await?;
    if !inserted {
        return Ok(None);
    }
    for note in notes(ctx, demo, stored_status, decided) {
        repo::seed::insert_notification(&mut *conn, &note.as_row()).await?;
    }
    let deal = match demo.offer {
        Some(offer) if demo.status == ApplicationStatus::Converted => {
            convert(conn, ctx, id, &offer, today).await?
        }
        _ => None,
    };
    Ok(Some(deal))
}

/// Sends the offer through the offer path and converts the application, in a
/// savepoint: if the offer is refused, the application stays shortlisted.
async fn convert(
    conn: &mut PgConnection,
    ctx: &Context<'_>,
    application_id: Uuid,
    demo: &DemoOffer,
    today: time::Date,
) -> Result<Option<Uuid>, SeedError> {
    let Some(target) = repo::deals::offer_target_by_id(&mut *conn, ctx.creator.user_id).await?
    else {
        return Ok(None);
    };
    let deadline = today + Duration::days(demo.deadline_days);
    let offer = Offer {
        creator_username: target.username.clone(),
        title: demo.title.to_owned(),
        brief: demo.brief.to_owned(),
        deliverables: deliverables(ctx.demo.deliverables),
        compensation: Compensation::Paid,
        amount: Some(Paisa::new(demo.amount_paisa)),
        product_details: None,
        deadline,
        payment_due: deadline + Duration::days(demo.payment_days),
    };
    let mut savepoint = conn.begin().await?;
    let balance = repo::profiles::wallet_sparks(&mut *savepoint, ctx.brand.user_id)
        .await?
        .unwrap_or(0);
    if balance < 1 {
        repo::sparks::record(
            &mut savepoint,
            &LedgerEntry {
                user_id: ctx.brand.user_id,
                delta: 1,
                reason: LedgerReason::AdminAdjust,
                reference: None,
                note: Some(SEED_NOTE),
            },
        )
        .await?;
    }
    let source = OfferSource {
        campaign_id: ctx.campaign_id,
        campaign_title: ctx.demo.title,
    };
    match deals::place_offer(
        &mut savepoint,
        ctx.brand.user_id,
        &target,
        &offer,
        Some(source),
    )
    .await
    {
        Ok(placed) => {
            repo::applications::set_status(
                &mut *savepoint,
                application_id,
                ApplicationStatus::Converted.as_str(),
                Some(placed.id),
            )
            .await?;
            savepoint.commit().await?;
            Ok(Some(placed.id))
        }
        Err(error) => {
            savepoint.rollback().await?;
            tracing::warn!(%error, creator = ctx.creator.username, "demo offer from an application skipped");
            Ok(None)
        }
    }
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
}

/// The brand's `application_received` and, once decided, the creator's
/// `application_shortlisted` / `application_rejected`.
fn notes(
    ctx: &Context<'_>,
    demo: &DemoApplication,
    status: ApplicationStatus,
    decided: OffsetDateTime,
) -> Vec<Note> {
    let campaign = ctx.demo.title;
    let creator_name = ctx.creator.display_name;
    let brand_name = ctx.brand.brand_name;
    let preview = deals::truncate(demo.pitch, 140);
    let mut notes = vec![Note {
        user_id: ctx.brand.user_id,
        kind: "application_received",
        title: format!("New application from {creator_name}"),
        body: format!("\"{campaign}\": {preview}"),
        link: brand_campaign_path(ctx.campaign_id),
        // The brand has seen the older ones.
        read: status != ApplicationStatus::Pending,
        at: ctx.sent,
        params: NotificationParams {
            campaign_title: Some(campaign.to_owned()),
            other_party: Some(creator_name.to_owned()),
            text: Some(preview),
            ..NotificationParams::default()
        },
    }];
    let creator_note = |kind: &'static str, title: String, body: String| Note {
        user_id: ctx.creator.user_id,
        kind,
        title,
        body,
        link: creator_campaign_path(ctx.campaign_id),
        read: false,
        at: decided,
        params: NotificationParams {
            campaign_title: Some(campaign.to_owned()),
            other_party: Some(brand_name.to_owned()),
            ..NotificationParams::default()
        },
    };
    match status {
        ApplicationStatus::Shortlisted => notes.push(creator_note(
            "application_shortlisted",
            format!("{brand_name} shortlisted you"),
            format!("You're on the shortlist for \"{campaign}\". The brand may send you an offer."),
        )),
        ApplicationStatus::Rejected => notes.push(creator_note(
            "application_rejected",
            format!("{brand_name} went with other creators"),
            format!("Your application to \"{campaign}\" wasn't picked this time."),
        )),
        ApplicationStatus::Pending | ApplicationStatus::Converted => {}
    }
    notes
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use domain::campaign::{CampaignInput, FREE_MONTHLY_APPLICATIONS};
    use domain::offer::DeliverableInput;

    use super::*;
    use crate::seed::DEMO_CREATORS;

    #[test]
    fn demo_campaigns_pass_the_campaign_rules() {
        let today = time::macros::date!(2026 - 12 - 02);
        for demo in &DEMO_CAMPAIGNS {
            let input = CampaignInput {
                title: Some(demo.title.to_owned()),
                description: Some(demo.description.to_owned()),
                niche: Some(demo.niche.to_owned()),
                city: demo.city.map(str::to_owned),
                compensation: Some(demo.compensation.as_str().to_owned()),
                budget_per_creator_paisa: demo.budget_paisa,
                product_details: demo.product_details.map(str::to_owned),
                deliverables: Some(
                    demo.deliverables
                        .iter()
                        .map(|(kind, count, notes)| DeliverableInput {
                            kind: Some(kind.as_str().to_owned()),
                            count: Some(i64::from(*count)),
                            notes: notes.map(str::to_owned),
                        })
                        .collect(),
                ),
                deadline: Some((today + Duration::days(demo.deadline_days)).to_string()),
            };
            assert!(input.validate(today).is_ok(), "{}", demo.title);
            let mut creators = HashSet::new();
            for application in demo.applications {
                assert!(creators.insert(application.creator), "{}", demo.title);
                assert!(
                    DEMO_CREATORS
                        .iter()
                        .any(|c| c.username == application.creator)
                );
                assert!(application.pitch.chars().count() <= 500);
                assert!(application.sent_hours_ago < demo.posted_days_ago * 24);
                assert_eq!(
                    application.offer.is_some(),
                    application.status == ApplicationStatus::Converted
                );
            }
        }
    }

    #[test]
    fn statuses_and_the_near_quota_creator_are_covered() {
        let all: Vec<_> = DEMO_CAMPAIGNS
            .iter()
            .flat_map(|c| c.applications.iter())
            .collect();
        for status in ApplicationStatus::ALL {
            assert!(all.iter().any(|a| a.status == status), "{status:?}");
        }
        let near = all
            .iter()
            .filter(|a| a.creator == NEAR_QUOTA_CREATOR)
            .count();
        assert_eq!(u32::try_from(near).unwrap(), FREE_MONTHLY_APPLICATIONS - 1);
        let creator = DEMO_CREATORS
            .iter()
            .find(|c| c.username == NEAR_QUOTA_CREATOR)
            .unwrap();
        assert!(!creator.creator_pass);
        assert_eq!(
            DEMO_CAMPAIGNS
                .iter()
                .filter(|c| c.status == CampaignStatus::Closed)
                .count(),
            1
        );
    }
}
