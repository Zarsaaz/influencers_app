//! Demo reports (C8): one open report waiting for an admin, one resolved and one
//! dismissed (closed by the seeded admin), with the audit entries and reporter
//! notifications the real actions write.
//!
//! Idempotent: a report is identified by (reporter, target, details). Reports about a
//! demo deal that was skipped (not created) are skipped too.

use anyhow::Context as _;
use domain::moderation::{ReportReason, ReportStatus};
use serde_json::json;
use sqlx::PgConnection;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use super::deals::DealSummary;
use super::{BrandSummary, CreatorSummary, SeedError};
use crate::deals::view::{DealSide, deal_path};
use crate::repo;
use crate::repo::notifications::NotificationParams;
use crate::repo::seed::{SeedNotification, SeedUserReport};

/// A demo account: a brand by email or a creator by Instagram username.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Party {
    Brand(&'static str),
    Creator(&'static str),
}

/// One demo report.
#[derive(Debug, Clone, Copy)]
pub struct DemoReport {
    pub reporter: Party,
    pub target: Party,
    /// The demo deal (by title) the report is about.
    pub deal: Option<&'static str>,
    pub reason: ReportReason,
    pub details: &'static str,
    pub status: ReportStatus,
    /// The admin's note (closed reports).
    pub resolution_note: Option<&'static str>,
    /// When it was filed, in hours before now.
    pub filed_hours_ago: i64,
    /// When an admin closed it, in hours before now.
    pub closed_hours_ago: Option<i64>,
}

pub const DEMO_REPORTS: [DemoReport; 3] = [
    DemoReport {
        reporter: Party::Creator("gadget.wala.pk"),
        target: Party::Brand("brand3@demo.pk"),
        deal: Some("Budget earbuds honest review"),
        reason: ReportReason::NonPayment,
        details: "My review was approved, but the payment is past its due date and the brand has not answered my messages since.",
        status: ReportStatus::Open,
        resolution_note: None,
        filed_hours_ago: 20,
        closed_hours_ago: None,
    },
    DemoReport {
        reporter: Party::Brand("brand1@demo.pk"),
        target: Party::Creator("lift.with.danish"),
        deal: Some("Athleisure kurta gym reel"),
        reason: ReportReason::FakeFollowers,
        details: "Thousands of followers appeared overnight and the reel got almost no comments. It looks like bought followers.",
        status: ReportStatus::Resolved,
        resolution_note: Some(
            "Follower jumps match bought followers. Warned the creator; their Real-ness score already shows it.",
        ),
        filed_hours_ago: 120,
        closed_hours_ago: Some(96),
    },
    DemoReport {
        reporter: Party::Creator("karachi.chatkhara"),
        target: Party::Brand("brand2@demo.pk"),
        deal: Some("Masala Box unboxing and cook-off"),
        reason: ReportReason::Other,
        details: "The brand cancelled the deal after I had already bought the ingredients for the shoot.",
        status: ReportStatus::Dismissed,
        resolution_note: Some(
            "Brands may cancel an accepted deal before delivery, and the chat shows no abuse. Nothing to act on.",
        ),
        filed_hours_ago: 72,
        closed_hours_ago: Some(48),
    },
];

/// A seeded (or already existing) demo report.
#[derive(Debug, Clone)]
pub struct ReportSummary {
    pub reason: ReportReason,
    pub status: ReportStatus,
    pub reporter: String,
    pub target: String,
    /// Created by this run.
    pub created: bool,
    /// Not created: its deal is missing, or the same report is already open.
    pub skipped: bool,
}

/// The seeded accounts and deals the reports refer to.
#[derive(Debug, Clone, Copy)]
pub struct Accounts<'a> {
    pub creators: &'a [CreatorSummary],
    pub brands: &'a [BrandSummary],
    pub deals: &'a [DealSummary],
    pub admin_id: Uuid,
}

impl Accounts<'_> {
    /// `(user id, name)` of a demo party.
    fn find(&self, party: Party) -> Result<(Uuid, &'static str), SeedError> {
        match party {
            Party::Brand(email) => self
                .brands
                .iter()
                .find(|b| b.email == email)
                .map(|b| (b.user_id, b.brand_name))
                .with_context(|| format!("demo brand {email} missing")),
            Party::Creator(username) => self
                .creators
                .iter()
                .find(|c| c.username == username)
                .map(|c| (c.user_id, c.display_name))
                .with_context(|| format!("demo creator {username} missing")),
        }
        .map_err(SeedError::from)
    }
}

/// Creates the demo reports that don't exist yet.
pub async fn seed(
    conn: &mut PgConnection,
    accounts: &Accounts<'_>,
    now: OffsetDateTime,
) -> Result<Vec<ReportSummary>, SeedError> {
    let mut summaries = Vec::with_capacity(DEMO_REPORTS.len());
    for demo in &DEMO_REPORTS {
        let (reporter_id, reporter_name) = accounts.find(demo.reporter)?;
        let (target_id, target_name) = accounts.find(demo.target)?;
        let mut summary = ReportSummary {
            reason: demo.reason,
            status: demo.status,
            reporter: reporter_name.to_owned(),
            target: target_name.to_owned(),
            created: false,
            skipped: false,
        };
        if repo::seed::find_report(&mut *conn, reporter_id, target_id, demo.details)
            .await?
            .is_some()
        {
            summaries.push(summary);
            continue;
        }
        let deal = match demo.deal {
            Some(title) => {
                let Some(deal) = accounts
                    .deals
                    .iter()
                    .find(|d| d.title == title)
                    .and_then(|d| d.id)
                else {
                    summary.skipped = true;
                    summaries.push(summary);
                    continue;
                };
                Some((deal, title))
            }
            None => None,
        };
        summary.created = create(conn, demo, accounts, deal, now).await?;
        summary.skipped = !summary.created;
        summaries.push(summary);
    }
    Ok(summaries)
}

async fn create(
    conn: &mut PgConnection,
    demo: &DemoReport,
    accounts: &Accounts<'_>,
    deal: Option<(Uuid, &'static str)>,
    now: OffsetDateTime,
) -> Result<bool, SeedError> {
    let (reporter_id, _) = accounts.find(demo.reporter)?;
    let (target_id, target_name) = accounts.find(demo.target)?;
    let id = Uuid::now_v7();
    let filed = now - Duration::hours(demo.filed_hours_ago);
    let closed = demo
        .closed_hours_ago
        .map(|hours| now - Duration::hours(hours));
    let open = demo.status == ReportStatus::Open;
    let inserted = repo::seed::insert_report(
        &mut *conn,
        &SeedUserReport {
            id,
            reporter_id,
            target_user_id: target_id,
            deal_id: deal.map(|(id, _)| id),
            reason: demo.reason.as_str(),
            details: demo.details,
            status: demo.status.as_str(),
            resolution_note: demo.resolution_note,
            resolved_by: (!open).then_some(accounts.admin_id),
            created_at: filed,
            updated_at: closed.unwrap_or(filed),
        },
    )
    .await?;
    if !inserted {
        return Ok(false);
    }
    repo::seed::insert_audit(
        &mut *conn,
        Some(reporter_id),
        "report.create",
        ("report", id),
        &json!({
            "target_user_id": target_id,
            "deal_id": deal.map(|(id, _)| id),
            "reason": demo.reason.as_str(),
        }),
        filed,
    )
    .await?;
    let Some(closed) = closed.filter(|_| !open) else {
        return Ok(true);
    };
    repo::seed::insert_audit(
        &mut *conn,
        Some(accounts.admin_id),
        "report.resolve",
        ("report", id),
        &json!({
            "status": demo.status.as_str(),
            "note": demo.resolution_note,
            "target_user_id": target_id,
        }),
        closed,
    )
    .await?;
    let (kind, outcome) = if demo.status == ReportStatus::Resolved {
        ("report_resolved", "We looked into it and took action.")
    } else {
        (
            "report_dismissed",
            "We looked into it and found no rule was broken this time.",
        )
    };
    let link = deal.map(|(deal_id, _)| {
        let side = match demo.reporter {
            Party::Brand(_) => DealSide::Brand,
            Party::Creator(_) => DealSide::Creator,
        };
        deal_path(side, deal_id)
    });
    let params = NotificationParams {
        other_party: Some(target_name.to_owned()),
        deal_title: deal.map(|(_, title)| title.to_owned()),
        ..NotificationParams::default()
    };
    let body = format!("Thanks for reporting {target_name}. {outcome}");
    repo::seed::insert_notification(
        &mut *conn,
        &SeedNotification {
            user_id: reporter_id,
            kind,
            title: "We reviewed your report",
            body: &body,
            link: link.as_deref().unwrap_or("/notifications"),
            params: params.to_json(),
            read_at: None,
            created_at: closed,
        },
    )
    .await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed::{DEMO_BRANDS, DEMO_CREATORS, DEMO_DEALS};

    #[test]
    fn demo_reports_fit_the_rules() {
        let mut open = 0;
        for demo in &DEMO_REPORTS {
            assert_ne!(demo.reporter, demo.target);
            let chars = demo.details.chars().count();
            assert!((10..=2000).contains(&chars), "{}", demo.details);
            assert_eq!(
                demo.status == ReportStatus::Open,
                demo.resolution_note.is_none()
            );
            assert_eq!(
                demo.closed_hours_ago.is_some(),
                demo.resolution_note.is_some()
            );
            for party in [demo.reporter, demo.target] {
                match party {
                    Party::Brand(email) => {
                        assert!(DEMO_BRANDS.iter().any(|b| b.email == email), "{email}");
                    }
                    Party::Creator(username) => assert!(
                        DEMO_CREATORS.iter().any(|c| c.username == username),
                        "{username}"
                    ),
                }
            }
            if let Some(title) = demo.deal {
                let deal = DEMO_DEALS
                    .iter()
                    .find(|d| d.title == title)
                    .unwrap_or_else(|| panic!("demo deal {title}"));
                let parties = [Party::Brand(deal.brand_email), Party::Creator(deal.creator)];
                assert!(parties.contains(&demo.reporter) && parties.contains(&demo.target));
            }
            open += usize::from(demo.status == ReportStatus::Open);
        }
        assert_eq!(open, 1);
    }
}
