//! `server seed-demo` (SPEC §13): demo data for local development, and for a
//! staging/production demo deployment that opted into the mock providers
//! (`ALLOW_MOCK_PROVIDERS=true`, see [`ensure_allowed`]).
//!
//! Idempotent: every step looks its rows up by a natural key (Instagram username,
//! email) and only creates what is missing, so a second run changes nothing and still
//! reports the credentials. Steps, in order:
//!
//! 1. [`creators`]: 12 onboarded creators with mock-Instagram data, 30 days of
//!    snapshots, rates, two with an active Creator Pass, two that look suspicious.
//! 2. [`brands`]: `brand1@demo.pk` … `brand4@demo.pk` with verified emails, profiles and
//!    Sparks (ledger + wallet); brand1 holds an active Brand Pass.
//! 3. [`deals`]: demo offers and deals between them (offered, accepted with chat,
//!    declined, withdrawn, expired, cancelled), with ledger rows and notifications.
//! 4. [`campaigns`]: brand1's campaigns (one closed) with applications in every status;
//!    the converted one goes through the offer path. One creator is near the free
//!    monthly quota.
//! 5. The admin from `ADMIN_EMAIL` / `ADMIN_PASSWORD` (via [`create_admin`]).
//! 6. [`reports`]: an open report, a resolved and a dismissed one (closed by that
//!    admin), with their audit entries and notifications.
//!
//! Steps 1-4 share one transaction, which also fills `params` on older deal and order
//! notifications stored without them; step 6 has its own (it needs the admin). Later phases append their own step modules (more deal
//! statuses, reviews, an open report) after `deals::seed`, taking the seeded accounts
//! from [`SeedReport`]-style summaries and checking for their own existing rows the same
//! way.

pub mod brands;
pub mod campaigns;
pub mod creators;
pub mod deals;
pub mod reports;

use std::fmt;
use std::io::{self, Write};

use domain::{Email, Role};
use serde_json::json;
use sqlx::PgPool;
use time::OffsetDateTime;

use crate::admin::{CreateAdminError, CreateAdminOutcome, create_admin};
use crate::auth::password;
use crate::config::{AppEnv, Config, ProviderMode};
use crate::crypto::TokenCipher;
use crate::repo;

pub use brands::{BrandSummary, DEMO_BRAND_PASSWORD, DEMO_BRANDS};
pub use campaigns::DEMO_CAMPAIGNS;
pub use creators::{CreatorSummary, DEMO_CREATORS};
pub use deals::DEMO_DEALS;
pub use reports::DEMO_REPORTS;

/// Used when `ADMIN_EMAIL` is unset or blank.
pub const DEFAULT_ADMIN_EMAIL: &str = "admin@demo.pk";
/// Used when `ADMIN_PASSWORD` is unset or blank.
pub const DEFAULT_ADMIN_PASSWORD: &str = "DealPakki-admin-1";

#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(
        "seed-demo only runs with APP_ENV=development, or on a staging/production demo \
         deployment with ALLOW_MOCK_PROVIDERS=true (this is {0})"
    )]
    NotDevelopment(AppEnv),
    #[error("seed-demo needs INSTAGRAM_PROVIDER=mock (demo creators carry mock Instagram tokens)")]
    LiveInstagram,
    #[error(
        "seed-demo on a deployed server needs its own ADMIN_PASSWORD (the development \
         default is public)"
    )]
    DefaultAdminPassword,
    #[error("{email} already belongs to a {role} account; demo brands need their own email")]
    EmailInUse { email: &'static str, role: String },
    #[error("admin: {0}")]
    Admin(#[from] CreateAdminError),
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// Allows development, and a staging/production demo deployment that opted into the
/// mock providers (`ALLOW_MOCK_PROVIDERS=true`: anyone can already sign in as any
/// creator there). Both need the mock Instagram provider; a deployed server also needs
/// an `ADMIN_PASSWORD` of its own, since the development default is public.
pub fn ensure_allowed(config: &Config, options: &SeedOptions) -> Result<(), SeedError> {
    let demo_deployment = config.app_env.is_deployed() && config.allow_mock_providers;
    if !config.app_env.is_development() && !demo_deployment {
        return Err(SeedError::NotDevelopment(config.app_env));
    }
    if config.instagram.provider != ProviderMode::Mock {
        return Err(SeedError::LiveInstagram);
    }
    if demo_deployment && options.admin_password == DEFAULT_ADMIN_PASSWORD {
        return Err(SeedError::DefaultAdminPassword);
    }
    Ok(())
}

/// Inputs from the environment.
#[derive(Clone, PartialEq, Eq)]
pub struct SeedOptions {
    pub admin_email: String,
    pub admin_password: String,
}

impl fmt::Debug for SeedOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SeedOptions")
            .field("admin_email", &self.admin_email)
            .finish_non_exhaustive()
    }
}

impl Default for SeedOptions {
    fn default() -> Self {
        Self {
            admin_email: DEFAULT_ADMIN_EMAIL.to_owned(),
            admin_password: DEFAULT_ADMIN_PASSWORD.to_owned(),
        }
    }
}

impl SeedOptions {
    /// `ADMIN_EMAIL` / `ADMIN_PASSWORD`, falling back to the dev defaults.
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let value = |key: &str, default: &str| {
            lookup(key)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| default.to_owned())
        };
        Self {
            admin_email: value("ADMIN_EMAIL", DEFAULT_ADMIN_EMAIL),
            admin_password: value("ADMIN_PASSWORD", DEFAULT_ADMIN_PASSWORD),
        }
    }
}

/// What happened to the admin account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminStatus {
    Created,
    /// It existed with another password (or was suspended): reset and reactivated.
    Reset,
    Unchanged,
}

#[derive(Debug, Clone)]
pub struct AdminSummary {
    pub email: String,
    pub password: String,
    pub status: AdminStatus,
}

/// Everything `seed-demo` made or found.
#[derive(Debug, Clone)]
pub struct SeedReport {
    pub creators: Vec<CreatorSummary>,
    pub brands: Vec<BrandSummary>,
    pub deals: Vec<deals::DealSummary>,
    pub campaigns: Vec<campaigns::CampaignSummary>,
    pub admin: AdminSummary,
    pub reports: Vec<reports::ReportSummary>,
    /// Older notifications that got their `params` filled in by this run.
    pub backfilled_notifications: u64,
}

impl SeedReport {
    /// Whether this run wrote anything.
    pub fn changed_anything(&self) -> bool {
        self.creators.iter().any(|c| c.created)
            || self.brands.iter().any(|b| b.created)
            || self.deals.iter().any(|d| d.created)
            || self
                .campaigns
                .iter()
                .any(|c| c.created || c.new_applications > 0)
            || self.admin.status != AdminStatus::Unchanged
            || self.reports.iter().any(|r| r.created)
            || self.backfilled_notifications > 0
    }

    /// The credentials table printed at the end of `seed-demo`.
    pub fn write_table(&self, out: &mut impl Write, signin_url: &str) -> io::Result<()> {
        let status = |created: bool| if created { "created" } else { "existed" };
        writeln!(out)?;
        writeln!(out, "CollabSeal demo data")?;
        writeln!(out, "Sign in at {signin_url}")?;
        writeln!(out)?;
        writeln!(out, "Brands (password for all: {DEMO_BRAND_PASSWORD})")?;
        writeln!(
            out,
            "  {:<18} {:<16} {:>6}  {:<10} {:<8}  STATUS",
            "EMAIL", "BRAND", "SPARKS", "BRAND PASS", "VERIFIED"
        )?;
        for brand in &self.brands {
            writeln!(
                out,
                "  {:<18} {:<16} {:>6}  {:<10} {:<8}  {}",
                brand.email,
                brand.brand_name,
                brand.sparks,
                if brand.brand_pass { "active" } else { "-" },
                if brand.verified { "yes" } else { "no" },
                status(brand.created),
            )?;
        }
        writeln!(out)?;
        writeln!(out, "Admin")?;
        let admin_status = match self.admin.status {
            AdminStatus::Created => "created",
            AdminStatus::Reset => "password reset",
            AdminStatus::Unchanged => "existed",
        };
        writeln!(
            out,
            "  {} / {}  ({admin_status})",
            self.admin.email, self.admin.password
        )?;
        writeln!(out)?;
        writeln!(
            out,
            "Creators: \"Continue with Instagram\", then on the mock page enter the username \
             (keep the follower count and style shown here to keep their stats)"
        )?;
        writeln!(
            out,
            "  {:<20} {:<16} {:<12} {:<11} {:>9}  {:<13} {:>9}  {:<12} STATUS",
            "USERNAME", "NAME", "NICHE", "CITY", "FOLLOWERS", "TYPE", "REAL-NESS", "CREATOR PASS"
        )?;
        for creator in &self.creators {
            writeln!(
                out,
                "  {:<20} {:<16} {:<12} {:<11} {:>9}  {:<13} {:>9}  {:<12} {}",
                creator.username,
                creator.display_name,
                creator.niche,
                creator.city,
                creator.followers,
                creator.account_type.as_str(),
                creator
                    .realness
                    .map_or_else(|| "-".to_owned(), |score| score.to_string()),
                if creator.creator_pass { "active" } else { "-" },
                status(creator.created),
            )?;
            if creator.style != integrations::instagram::MockStyle::Natural {
                writeln!(out, "  {:<20} style: {}", "", creator.style.as_str())?;
            }
        }
        writeln!(out)?;
        writeln!(out, "Deals")?;
        writeln!(
            out,
            "  {:<16} {:<20} {:<36} {:<10} STATUS",
            "BRAND", "CREATOR", "TITLE", "DEAL"
        )?;
        for deal in &self.deals {
            let state = if deal.skipped {
                "skipped (another open offer)"
            } else {
                status(deal.created)
            };
            writeln!(
                out,
                "  {:<16} {:<20} {:<36} {:<10} {}",
                deal.brand_email,
                deal.creator,
                deal.title,
                deal.status.as_str(),
                state,
            )?;
        }
        writeln!(out)?;
        self.write_campaigns(out)?;
        writeln!(out)?;
        self.write_reports(out)?;
        if !self.changed_anything() {
            writeln!(out, "Nothing to do: the demo data already exists.")?;
        }
        Ok(())
    }

    /// The reports part of [`write_table`](Self::write_table).
    fn write_reports(&self, out: &mut impl Write) -> io::Result<()> {
        writeln!(out, "Reports (admins review them at /admin/reports)")?;
        writeln!(
            out,
            "  {:<20} {:<20} {:<15} {:<10} STATUS",
            "REPORTER", "ABOUT", "REASON", "REPORT"
        )?;
        for report in &self.reports {
            let state = if report.skipped {
                "skipped"
            } else if report.created {
                "created"
            } else {
                "existed"
            };
            writeln!(
                out,
                "  {:<20} {:<20} {:<15} {:<10} {state}",
                report.reporter,
                report.target,
                report.reason.as_str(),
                report.status.as_str(),
            )?;
        }
        writeln!(out)?;
        if self.backfilled_notifications > 0 {
            writeln!(
                out,
                "Filled in params on {} older notifications.\n",
                self.backfilled_notifications
            )?;
        }
        Ok(())
    }

    /// The campaigns part of [`write_table`](Self::write_table).
    fn write_campaigns(&self, out: &mut impl Write) -> io::Result<()> {
        let status = |created: bool| if created { "created" } else { "existed" };
        writeln!(
            out,
            "Campaigns ({} by {}; {} has {} of {} free applications this month)",
            campaigns::DEMO_CAMPAIGNS.len(),
            campaigns::CAMPAIGN_BRAND,
            campaigns::NEAR_QUOTA_CREATOR,
            domain::campaign::FREE_MONTHLY_APPLICATIONS - 1,
            domain::campaign::FREE_MONTHLY_APPLICATIONS,
        )?;
        writeln!(
            out,
            "  {:<38} {:<8} {:>8}  STATUS",
            "TITLE", "CAMPAIGN", "NEW APPS"
        )?;
        for campaign in &self.campaigns {
            writeln!(
                out,
                "  {:<38} {:<8} {:>8}  {}",
                campaign.title,
                campaign.status.as_str(),
                campaign.new_applications,
                status(campaign.created),
            )?;
        }
        Ok(())
    }
}

/// Seeds everything that is missing. See the module docs.
pub async fn run(
    db: &PgPool,
    cipher: &TokenCipher,
    options: &SeedOptions,
) -> Result<SeedReport, SeedError> {
    let now = OffsetDateTime::now_utc();
    let mut tx = db.begin().await?;
    repo::seed::lock(&mut *tx).await?;
    let creators = creators::seed(&mut tx, cipher, now).await?;
    let mut brands = brands::seed(&mut tx, now).await?;
    let deals = deals::seed(&mut tx, &creators, &brands, now).await?;
    let campaigns = campaigns::seed(&mut tx, &creators, &brands, now).await?;
    let backfilled_notifications = repo::seed::backfill_notification_params(&mut *tx).await?
        + repo::seed::backfill_order_notification_params(&mut *tx).await?;
    // Show balances after the offers the deals took.
    for brand in &mut brands {
        brand.sparks = repo::profiles::wallet_sparks(&mut *tx, brand.user_id)
            .await?
            .unwrap_or(0);
    }
    // Later phases: more deal statuses, reviews and reports go here, in this transaction.
    let created_creators = creators.iter().filter(|c| c.created).count();
    let created_brands = brands.iter().filter(|b| b.created).count();
    let created_deals = deals.iter().filter(|d| d.created).count();
    let created_campaigns = campaigns.iter().filter(|c| c.created).count();
    let created_applications: usize = campaigns.iter().map(|c| c.new_applications).sum();
    if created_creators + created_brands + created_deals + created_campaigns + created_applications
        > 0
    {
        repo::audit::record(
            &mut *tx,
            None,
            "seed.demo",
            None,
            &json!({
                "source": "cli",
                "creators": created_creators,
                "brands": created_brands,
                "deals": created_deals,
                "campaigns": created_campaigns,
                "applications": created_applications,
            }),
        )
        .await?;
    }
    tx.commit().await?;

    let admin = seed_admin(db, options).await?;
    let admin_id = repo::users::password_account_by_email(db, &admin.email)
        .await?
        .map(|account| account.id)
        .ok_or_else(|| anyhow::anyhow!("the demo admin {} is missing", admin.email))?;
    let mut tx = db.begin().await?;
    repo::seed::lock(&mut *tx).await?;
    let reports = reports::seed(
        &mut tx,
        &reports::Accounts {
            creators: &creators,
            brands: &brands,
            deals: &deals,
            admin_id,
        },
        now,
    )
    .await?;
    tx.commit().await?;
    tracing::info!(
        creators = created_creators,
        brands = created_brands,
        deals = created_deals,
        campaigns = created_campaigns,
        applications = created_applications,
        reports = reports.iter().filter(|r| r.created).count(),
        backfilled_notifications,
        "demo data seeded"
    );
    Ok(SeedReport {
        creators,
        brands,
        deals,
        campaigns,
        admin,
        reports,
        backfilled_notifications,
    })
}

/// Leaves a working admin alone; otherwise creates it or resets its password.
async fn seed_admin(db: &PgPool, options: &SeedOptions) -> Result<AdminSummary, SeedError> {
    let email = Email::parse(&options.admin_email)
        .map_err(|error| anyhow::anyhow!("ADMIN_EMAIL is not a valid email address: {error}"))?;
    let existing = repo::users::password_account_by_email(db, email.as_str()).await?;
    let usable = match existing {
        Some(account)
            if account.role == Role::Admin.as_str()
                && account.status == "active"
                && account.deleted_at.is_none() =>
        {
            password::verify(options.admin_password.clone(), account.password_hash).await?
        }
        _ => false,
    };
    let status = if usable {
        AdminStatus::Unchanged
    } else {
        match create_admin(db, email.as_str(), &options.admin_password).await? {
            CreateAdminOutcome::Created(_) => AdminStatus::Created,
            CreateAdminOutcome::Updated(_) => AdminStatus::Reset,
        }
    };
    Ok(AdminSummary {
        email: email.as_str().to_owned(),
        password: options.admin_password.clone(),
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_fall_back_to_dev_defaults() {
        assert_eq!(SeedOptions::from_lookup(|_| None), SeedOptions::default());
        let options = SeedOptions::from_lookup(|key| match key {
            "ADMIN_EMAIL" => Some(" boss@demo.pk ".to_owned()),
            "ADMIN_PASSWORD" => Some("  ".to_owned()),
            _ => None,
        });
        assert_eq!(options.admin_email, "boss@demo.pk");
        assert_eq!(options.admin_password, DEFAULT_ADMIN_PASSWORD);
        assert!(!format!("{options:?}").contains(DEFAULT_ADMIN_PASSWORD));
    }
}
