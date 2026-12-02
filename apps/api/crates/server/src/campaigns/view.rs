//! What the API shows of campaigns and applications: [`Campaign`] (lists and detail,
//! built for one viewer), [`Application`] (what the campaign's brand reviews) and
//! [`MyApplication`] (a creator's own applications).

use anyhow::Context as _;
use domain::Paisa;
use domain::campaign::{
    ApplicationAction, ApplicationQuota, ApplicationStatus, CampaignFields, CampaignStatus,
    accepts_applications,
};
use domain::deal::PaysOnTime;
use domain::offer::{Compensation, Deliverable};
use domain::realness::Band;
use domain::review::Rating;
use serde::Serialize;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::AppError;
use crate::repo::applications::{ApplicationRow, MyApplicationRow};
use crate::repo::campaigns::{CampaignRow, CampaignState};
use crate::routes::creators::CreatorRates;

/// `/brand/campaigns/{id}`: a campaign's page for its brand.
pub fn brand_campaign_path(id: Uuid) -> String {
    format!("/brand/campaigns/{id}")
}

/// `/creator/campaigns/{id}`: a campaign's page for creators.
pub fn creator_campaign_path(id: Uuid) -> String {
    format!("/creator/campaigns/{id}")
}

/// The brand behind a campaign.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CampaignBrand {
    pub id: Uuid,
    #[schema(example = "Noor Threads")]
    pub brand_name: String,
    /// Admin-verified badge.
    pub verified: bool,
    pub pays_on_time: PaysOnTime,
    /// Stars from the creators it worked with.
    pub rating: Rating,
}

/// How many applications a campaign has in each status (its brand only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct ApplicantCounts {
    pub pending: i64,
    pub shortlisted: i64,
    pub rejected: i64,
    pub converted: i64,
}

/// The viewing creator's application to a campaign.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct CampaignApplicationRef {
    pub id: Uuid,
    pub status: ApplicationStatus,
    pub pitch: String,
    /// The offer the brand sent from it (`converted`).
    #[schema(required = true)]
    pub deal_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
}

/// A campaign as one viewer sees it. Every key is always present; `applicant_counts` is
/// `null` except for the campaign's brand, the application keys are empty except for
/// creators.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Campaign {
    pub id: Uuid,
    pub brand: CampaignBrand,
    #[schema(example = "Winter shawl styling")]
    pub title: String,
    /// Multi-line.
    pub description: String,
    /// Niche key from `GET /options`.
    #[schema(example = "fashion")]
    pub niche: String,
    /// City key from `GET /options`; `null` = any city.
    #[schema(required = true, example = "lahore")]
    pub city: Option<String>,
    pub compensation: Compensation,
    /// Integer paisa per creator; `null` for barter.
    #[schema(required = true, example = 2_000_000)]
    pub budget_per_creator_paisa: Option<i64>,
    /// What creators get (multi-line): set for `barter` and `paid_plus_product`,
    /// `null` for `paid`.
    #[schema(required = true, example = "One Noor Threads shawl (worth Rs 6,000).")]
    pub product_details: Option<String>,
    pub deliverables: Vec<Deliverable>,
    /// Last day to apply (Asia/Karachi).
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    pub status: CampaignStatus,
    /// Takes applications now: `open` and the deadline has not passed.
    pub is_open: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    /// Applications per status: the campaign's brand only (`null` for creators).
    #[schema(required = true)]
    pub applicant_counts: Option<ApplicantCounts>,
    /// The viewing creator applied (always `false` for brands).
    pub has_applied: bool,
    /// The viewing creator's application status (`null` if none, and for brands).
    #[schema(required = true)]
    pub my_application_status: Option<ApplicationStatus>,
    /// The viewing creator's application (`null` if none, and for brands).
    #[schema(required = true)]
    pub my_application: Option<CampaignApplicationRef>,
}

impl Campaign {
    /// `owner`: the viewer is the campaign's brand. `today` is the Asia/Karachi date.
    pub fn build(
        row: CampaignRow,
        owner: bool,
        pays_on_time: PaysOnTime,
        today: Date,
    ) -> Result<Self, AppError> {
        let status = campaign_status_of(row.id, &row.status)?;
        let my_application = match (row.my_application_id, row.my_application_status) {
            (Some(id), Some(raw)) if !owner => Some(CampaignApplicationRef {
                id,
                status: application_status_of(id, &raw)?,
                pitch: row.my_application_pitch.unwrap_or_default(),
                deal_id: row.my_application_deal_id,
                created_at: row.my_application_created_at.unwrap_or(row.created_at),
            }),
            _ => None,
        };
        Ok(Self {
            id: row.id,
            brand: CampaignBrand {
                id: row.brand_id,
                brand_name: row.brand_name,
                verified: row.brand_verified_at.is_some(),
                pays_on_time,
                rating: Rating::from_totals(row.brand_rating_count, row.brand_rating_sum),
            },
            title: row.title,
            description: row.description,
            niche: row.niche,
            city: row.city,
            compensation: compensation_of(row.id, &row.compensation)?,
            budget_per_creator_paisa: row.budget_per_creator_paisa,
            product_details: row.product_details,
            deliverables: deliverables_of(row.id, row.deliverables),
            deadline: row.deadline.to_string(),
            status,
            is_open: accepts_applications(status, row.deadline, today),
            created_at: row.created_at,
            applicant_counts: owner.then_some(ApplicantCounts {
                pending: row.pending_count,
                shortlisted: row.shortlisted_count,
                rejected: row.rejected_count,
                converted: row.converted_count,
            }),
            has_applied: my_application.is_some(),
            my_application_status: my_application.as_ref().map(|a| a.status),
            my_application,
        })
    }
}

/// A stored campaign's content and status, as the domain rules see them.
pub fn stored_fields(row: &CampaignState) -> Result<(CampaignFields, CampaignStatus), AppError> {
    let fields = CampaignFields {
        title: row.title.clone(),
        description: row.description.clone(),
        niche: row.niche.clone(),
        city: row.city.clone(),
        compensation: compensation_of(row.id, &row.compensation)?,
        budget: row.budget_per_creator_paisa.map(Paisa::new),
        product_details: row.product_details.clone(),
        deliverables: deliverables_of(row.id, row.deliverables.clone()),
        deadline: row.deadline,
    };
    Ok((fields, campaign_status_of(row.id, &row.status)?))
}

/// The applicant on an application: their discovery card details.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Applicant {
    pub id: Uuid,
    /// Instagram username (`null` only if the account was deleted).
    #[schema(required = true, example = "ayesha.threads")]
    pub username: Option<String>,
    #[schema(required = true, example = "Ayesha Tariq")]
    pub display_name: Option<String>,
    #[schema(required = true)]
    pub profile_picture_url: Option<String>,
    #[schema(required = true)]
    pub followers_count: Option<i32>,
    /// Percentage, e.g. `4.25`.
    #[schema(required = true)]
    pub engagement_rate: Option<f64>,
    /// Real-ness estimate 0-100.
    #[schema(required = true)]
    pub realness: Option<i16>,
    #[schema(required = true)]
    pub band: Option<Band>,
    /// Niche key from `GET /options`.
    #[schema(required = true)]
    pub niche: Option<String>,
    /// City key from `GET /options`.
    #[schema(required = true)]
    pub city: Option<String>,
    /// Only accepts paid offers.
    pub paid_only: bool,
    pub rates: CreatorRates,
    /// Stars from the brands they worked with.
    pub rating: Rating,
}

/// An application to a campaign, with the applicant.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Application {
    pub id: Uuid,
    pub campaign_id: Uuid,
    pub status: ApplicationStatus,
    /// Multi-line, up to 500 characters.
    pub pitch: String,
    /// The offer sent from this application (`converted`).
    #[schema(required = true)]
    pub deal_id: Option<Uuid>,
    /// What the campaign's brand can do next (empty for the applicant).
    pub allowed_actions: Vec<ApplicationAction>,
    pub creator: Applicant,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

impl Application {
    /// `owner`: the viewer is the campaign's brand.
    pub fn build(row: ApplicationRow, owner: bool) -> Result<Self, AppError> {
        let status = application_status_of(row.id, &row.status)?;
        Ok(Self {
            id: row.id,
            campaign_id: row.campaign_id,
            status,
            pitch: row.pitch,
            deal_id: row.deal_id,
            allowed_actions: if owner {
                status.allowed_actions()
            } else {
                Vec::new()
            },
            creator: Applicant {
                id: row.creator_id,
                username: row.username,
                display_name: row.display_name,
                profile_picture_url: row.profile_picture_url,
                followers_count: row.followers_count,
                engagement_rate: row.engagement_rate,
                band: row
                    .realness
                    .and_then(|score| u8::try_from(score).ok())
                    .map(Band::for_score),
                realness: row.realness,
                niche: row.niche,
                city: row.city,
                paid_only: row.paid_only.unwrap_or(false),
                rates: CreatorRates {
                    reel_paisa: row.rate_reel_paisa,
                    story_paisa: row.rate_story_paisa,
                    post_paisa: row.rate_post_paisa,
                },
                rating: Rating::from_totals(row.rating_count, row.rating_sum),
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

/// The brand of a campaign in a creator's application list.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyApplicationBrand {
    pub id: Uuid,
    #[schema(example = "Noor Threads")]
    pub brand_name: String,
    /// Admin-verified badge.
    pub verified: bool,
}

/// The campaign of one of the creator's applications.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyApplicationCampaign {
    pub id: Uuid,
    #[schema(example = "Winter shawl styling")]
    pub title: String,
    pub brand: MyApplicationBrand,
    /// Niche key from `GET /options`.
    pub niche: String,
    /// City key; `null` = any city.
    #[schema(required = true)]
    pub city: Option<String>,
    pub compensation: Compensation,
    /// Integer paisa per creator; `null` for barter.
    #[schema(required = true)]
    pub budget_per_creator_paisa: Option<i64>,
    /// Asia/Karachi date.
    #[schema(format = Date, example = "2026-12-20")]
    pub deadline: String,
    pub status: CampaignStatus,
    /// Still takes applications.
    pub is_open: bool,
}

/// One of the creator's applications.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyApplication {
    pub id: Uuid,
    pub status: ApplicationStatus,
    pub pitch: String,
    /// The offer the brand sent from it (`converted`); open it at `/creator/deals/{id}`.
    #[schema(required = true)]
    pub deal_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    pub campaign: MyApplicationCampaign,
}

impl MyApplication {
    pub fn build(row: MyApplicationRow, today: Date) -> Result<Self, AppError> {
        let campaign_status = campaign_status_of(row.campaign_id, &row.campaign_status)?;
        Ok(Self {
            id: row.id,
            status: application_status_of(row.id, &row.status)?,
            pitch: row.pitch,
            deal_id: row.deal_id,
            created_at: row.created_at,
            campaign: MyApplicationCampaign {
                id: row.campaign_id,
                title: row.campaign_title,
                brand: MyApplicationBrand {
                    id: row.brand_id,
                    brand_name: row.brand_name,
                    verified: row.brand_verified_at.is_some(),
                },
                niche: row.campaign_niche,
                city: row.campaign_city,
                compensation: compensation_of(row.campaign_id, &row.campaign_compensation)?,
                budget_per_creator_paisa: row.campaign_budget_per_creator_paisa,
                deadline: row.campaign_deadline.to_string(),
                status: campaign_status,
                is_open: accepts_applications(campaign_status, row.campaign_deadline, today),
            },
        })
    }
}

/// `GET /me/applications`: one page of the creator's applications plus this month's
/// quota (a `Page<MyApplication>` with an extra `quota` key).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MyApplications {
    pub items: Vec<MyApplication>,
    /// 1-based.
    #[schema(minimum = 1, example = 1)]
    pub page: u32,
    #[schema(minimum = 1, maximum = 50, example = 20)]
    pub per_page: u32,
    #[schema(minimum = 0, example = 3)]
    pub total: i64,
    pub quota: ApplicationQuota,
}

fn campaign_status_of(id: Uuid, raw: &str) -> Result<CampaignStatus, AppError> {
    CampaignStatus::parse(raw)
        .with_context(|| format!("campaign {id} has unknown status {raw}"))
        .map_err(AppError::from)
}

fn application_status_of(id: Uuid, raw: &str) -> Result<ApplicationStatus, AppError> {
    ApplicationStatus::parse(raw)
        .with_context(|| format!("application {id} has unknown status {raw}"))
        .map_err(AppError::from)
}

fn compensation_of(id: Uuid, raw: &str) -> Result<Compensation, AppError> {
    Compensation::parse(raw)
        .with_context(|| format!("campaign {id} has unknown compensation {raw}"))
        .map_err(AppError::from)
}

fn deliverables_of(id: Uuid, raw: serde_json::Value) -> Vec<Deliverable> {
    serde_json::from_value(raw)
        .map_err(
            |error| tracing::warn!(campaign_id = %id, %error, "stored deliverables are unreadable"),
        )
        .unwrap_or_default()
}
