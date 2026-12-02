//! Campaigns and applications (SPEC §6, §9). The rules come from `domain::campaign`;
//! this module applies them to the database:
//!
//! - **Posting** needs a verified brand with an active Brand Pass (checked by the
//!   route). Editing locks the campaign row (`FOR UPDATE`); reopening a closed campaign
//!   checks the Brand Pass again.
//! - **Applying** locks the campaign `FOR SHARE` (so a close waits for it, and vice
//!   versa) and the creator's applications with an advisory lock, then checks "once per
//!   campaign" and the monthly quota (Asia/Karachi calendar month, 5 or 30 with a
//!   Creator Pass) before inserting. The brand gets an `application_received`
//!   notification in the same transaction.
//! - **Shortlist / reject** lock the application and follow
//!   [`ApplicationStatus::after`]; the creator is notified.
//! - **Offer from an application** goes through the offer path
//!   ([`deals::place_offer`]: 1 Spark, paid-only and duplicate-offer rules, the
//!   creator's notification) and marks the application `converted` with the deal in
//!   the same transaction, so a refused offer leaves the application as it was.

pub mod view;

use anyhow::Context as _;
use domain::Role;
use domain::calendar::karachi_midnight;
use domain::campaign::{
    ApplicationAction, ApplicationQuota, ApplicationStatus, CampaignFields, CampaignPatch,
    CampaignPatchError, CampaignStatus, accepts_applications, month_start, next_month_start,
};
use domain::offer::Offer;
use domain::{Paisa, ValidationErrors};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use self::view::{
    Application, Campaign, brand_campaign_path, creator_campaign_path, stored_fields,
};
use crate::auth::AuthUser;
use crate::deals::{self, OfferSource};
use crate::error::{AppError, Conflict, Forbidden};
use crate::repo;
use crate::repo::campaigns::{CampaignUpdate, NewCampaign};
use crate::repo::notifications::{NewNotification, NotificationParams};
use crate::repo::passes::PassKind;
use crate::state::AppState;

/// Longest pitch preview in an `application_received` notification.
const PITCH_PREVIEW_CHARS: usize = 140;

// ---------------------------------------------------------------- campaigns

/// Posts a campaign for `brand` (the route checked the email and the Brand Pass).
pub async fn create(
    db: &PgPool,
    brand: &AuthUser,
    fields: &CampaignFields,
) -> Result<Uuid, AppError> {
    let id = Uuid::now_v7();
    let deliverables =
        serde_json::to_value(&fields.deliverables).context("serialize deliverables")?;
    repo::campaigns::insert(
        db,
        &NewCampaign {
            id,
            brand_id: brand.id,
            title: &fields.title,
            description: &fields.description,
            niche: &fields.niche,
            city: fields.city.as_deref(),
            compensation: fields.compensation.as_str(),
            budget_per_creator_paisa: fields.budget.map(Paisa::as_i64),
            product_details: fields.product_details.as_deref(),
            deliverables,
            deadline: fields.deadline,
        },
    )
    .await?;
    tracing::info!(campaign_id = %id, niche = %fields.niche, "campaign posted");
    Ok(id)
}

/// Applies `patch` to one of `brand`'s campaigns.
///
/// 404 if it is not theirs; 422 for invalid values (including reopening with a passed
/// deadline); 409 `invalid_state` for content changes to a closed campaign; 403
/// `pass_required` to reopen without an active Brand Pass.
pub async fn update(
    db: &PgPool,
    brand: &AuthUser,
    id: Uuid,
    patch: CampaignPatch,
    today: Date,
) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    let stored = repo::campaigns::lock_for_owner(&mut tx, id, brand.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (current, status) = stored_fields(&stored)?;
    let patched = patch
        .apply(&current, status, today)
        .map_err(|error| match error {
            CampaignPatchError::Invalid(errors) => AppError::Validation(errors),
            CampaignPatchError::Closed => AppError::Conflict(Conflict::CampaignClosed),
        })?;
    if patched.reopened
        && !repo::passes::has_active(&mut *tx, brand.id, PassKind::BrandPass).await?
    {
        return Err(AppError::Forbidden(Forbidden::PassRequired));
    }
    if patched.content_changed || patched.status != status {
        let fields = &patched.fields;
        repo::campaigns::update(
            &mut *tx,
            id,
            &CampaignUpdate {
                title: &fields.title,
                description: &fields.description,
                niche: &fields.niche,
                city: fields.city.as_deref(),
                compensation: fields.compensation.as_str(),
                budget_per_creator_paisa: fields.budget.map(Paisa::as_i64),
                product_details: fields.product_details.as_deref(),
                deliverables: serde_json::to_value(&fields.deliverables)
                    .context("serialize deliverables")?,
                deadline: fields.deadline,
                status: patched.status.as_str(),
            },
        )
        .await?;
    }
    tx.commit().await?;
    tracing::info!(
        campaign_id = %id,
        from = status.as_str(),
        to = patched.status.as_str(),
        content_changed = patched.content_changed,
        "campaign updated"
    );
    Ok(())
}

/// The campaign as `viewer` sees it: its brand always; a creator while it takes
/// applications or once they applied. Anyone else gets 404.
pub async fn load_view(db: &PgPool, id: Uuid, viewer: &AuthUser) -> Result<Campaign, AppError> {
    let today = deals::karachi_today();
    let row = repo::campaigns::find_view(db, id, viewer.id, viewer.role == Role::Creator, today)
        .await?
        .ok_or(AppError::NotFound)?;
    let owner = row.brand_id == viewer.id;
    let pays_on_time = deals::pays_on_time(db, row.brand_id).await?;
    Campaign::build(row, owner, pays_on_time, today)
}

// ---------------------------------------------------------------- applications

/// The creator's application quota this month (Asia/Karachi), read on `conn`.
pub async fn quota(
    conn: &mut PgConnection,
    creator_id: Uuid,
    today: Date,
) -> Result<ApplicationQuota, AppError> {
    let has_pass = repo::passes::has_active(&mut *conn, creator_id, PassKind::CreatorPass).await?;
    let used = repo::applications::count_created_between(
        &mut *conn,
        creator_id,
        karachi_midnight(month_start(today)),
        karachi_midnight(next_month_start(today)),
    )
    .await?;
    Ok(ApplicationQuota::new(used, has_pass, today))
}

/// [`quota`] on a pooled connection.
pub async fn quota_for(db: &PgPool, creator_id: Uuid) -> Result<ApplicationQuota, AppError> {
    let mut conn = db.acquire().await?;
    quota(&mut conn, creator_id, deals::karachi_today()).await
}

/// Sends `creator`'s application (pitch already validated) to a campaign and notifies
/// its brand. Returns the application id.
///
/// 403 `onboarding_required` until the creator is onboarded; 404 for an unknown
/// campaign (or a suspended brand); 409 `invalid_state` when it is closed or past its
/// deadline; 409 `already_applied` the second time; 429 `quota_exceeded` once this
/// month's applications are used.
pub async fn apply(
    db: &PgPool,
    creator: &AuthUser,
    campaign_id: Uuid,
    pitch: &str,
) -> Result<Uuid, AppError> {
    let today = deals::karachi_today();
    let mut tx = db.begin().await?;
    if !repo::creators::is_onboarded(&mut *tx, creator.id).await? {
        return Err(AppError::Forbidden(Forbidden::OnboardingRequired));
    }
    let campaign = repo::applications::lock_campaign_for_apply(&mut tx, campaign_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let status = CampaignStatus::parse(&campaign.status)
        .with_context(|| format!("campaign {} has unknown status", campaign.id))?;
    if !accepts_applications(status, campaign.deadline, today) {
        return Err(AppError::Conflict(Conflict::CampaignNotOpen));
    }
    repo::applications::lock_creator(&mut tx, creator.id).await?;
    if repo::applications::exists(&mut *tx, campaign.id, creator.id).await? {
        return Err(AppError::Conflict(Conflict::AlreadyApplied));
    }
    let quota = quota(&mut tx, creator.id, today).await?;
    if quota.is_exhausted() {
        tracing::info!(user_id = %creator.id, limit = quota.limit, "application quota used");
        return Err(AppError::QuotaExceeded {
            limit: quota.limit,
            resets_on: quota.resets_on,
        });
    }
    let id = Uuid::now_v7();
    if !repo::applications::insert(&mut *tx, id, campaign.id, creator.id, pitch).await? {
        return Err(AppError::Conflict(Conflict::AlreadyApplied));
    }

    let contact = repo::users::contact(&mut *tx, creator.id).await?;
    let creator_name = deals::name_of(contact.as_ref(), "A creator");
    let preview = deals::truncate(pitch, PITCH_PREVIEW_CHARS);
    let link = brand_campaign_path(campaign.id);
    let params = NotificationParams {
        campaign_title: Some(campaign.title.clone()),
        other_party: Some(creator_name.clone()),
        text: Some(preview.clone()),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: campaign.brand_id,
            kind: "application_received",
            title: &deals::truncate(&format!("New application from {creator_name}"), 200),
            body: &format!("\"{}\": {preview}", campaign.title),
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    tx.commit().await?;
    tracing::info!(application_id = %id, campaign_id = %campaign.id, "application sent");
    Ok(id)
}

/// Shortlists or rejects an application on one of `brand`'s campaigns and notifies the
/// creator. 404 if the campaign is not theirs; 409 `invalid_state` when the status
/// doesn't allow it.
pub async fn decide(
    db: &PgPool,
    brand: &AuthUser,
    application_id: Uuid,
    action: ApplicationAction,
) -> Result<(), AppError> {
    let mut tx = db.begin().await?;
    let application = repo::applications::lock_for_owner(&mut tx, application_id, brand.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let next = next_status(&application.status, application.id, action)?;
    let contact = repo::users::contact(&mut *tx, brand.id).await?;
    let brand_name = deals::name_of(contact.as_ref(), "The brand");
    let campaign = &application.campaign_title;
    let (kind, title, body) = match action {
        ApplicationAction::Shortlist => (
            "application_shortlisted",
            format!("{brand_name} shortlisted you"),
            format!("You're on the shortlist for \"{campaign}\". The brand may send you an offer."),
        ),
        ApplicationAction::Reject | ApplicationAction::Convert => (
            "application_rejected",
            format!("{brand_name} went with other creators"),
            format!("Your application to \"{campaign}\" wasn't picked this time."),
        ),
    };
    repo::applications::set_status(&mut *tx, application.id, next.as_str(), None).await?;
    let link = creator_campaign_path(application.campaign_id);
    let params = NotificationParams {
        campaign_title: Some(application.campaign_title.clone()),
        other_party: Some(brand_name),
        ..NotificationParams::default()
    };
    repo::notifications::insert(
        &mut *tx,
        &NewNotification {
            user_id: application.creator_id,
            kind,
            title: &deals::truncate(&title, 200),
            body: &body,
            link: Some(&link),
            params: Some(&params),
        },
    )
    .await?;
    tx.commit().await?;
    tracing::info!(
        application_id = %application.id,
        action = action.as_str(),
        to = next.as_str(),
        "application decided"
    );
    Ok(())
}

/// Sends the applicant `offer` through the offer path and marks the application
/// `converted` with the new deal, in one transaction. Returns the deal id.
///
/// 404 if the campaign is not `brand`'s (or the creator can no longer get offers); 409
/// `invalid_state` unless the application is pending or shortlisted; then the offer
/// rules: 422 `creator_paid_only`, 409 `duplicate_open_offer`, 402
/// `insufficient_sparks`. Nothing changes on error.
pub async fn convert(
    state: &AppState,
    brand: &AuthUser,
    application_id: Uuid,
    offer: &Offer,
) -> Result<Uuid, AppError> {
    let mut tx = state.db.begin().await?;
    let application = repo::applications::lock_for_owner(&mut tx, application_id, brand.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let next = next_status(
        &application.status,
        application.id,
        ApplicationAction::Convert,
    )?;
    let target = repo::deals::offer_target_by_id(&mut *tx, application.creator_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let placed = deals::place_offer(
        &mut tx,
        brand.id,
        &target,
        offer,
        Some(OfferSource {
            campaign_id: application.campaign_id,
            campaign_title: &application.campaign_title,
        }),
    )
    .await?;
    repo::applications::set_status(&mut *tx, application.id, next.as_str(), Some(placed.id))
        .await?;
    tx.commit().await?;
    tracing::info!(
        application_id = %application.id,
        deal_id = %placed.id,
        "application turned into an offer"
    );
    placed.send_email(state, offer);
    Ok(placed.id)
}

/// The status after `action`, or 409 `invalid_state`.
fn next_status(
    raw: &str,
    id: Uuid,
    action: ApplicationAction,
) -> Result<ApplicationStatus, AppError> {
    let status = ApplicationStatus::parse(raw)
        .with_context(|| format!("application {id} has unknown status {raw}"))?;
    status.after(action).ok_or_else(|| {
        tracing::info!(application_id = %id, from = raw, action = action.as_str(), "application action refused");
        AppError::Conflict(Conflict::ApplicationState)
    })
}

/// One application with its applicant (`owner`: the viewer is the campaign's brand,
/// which adds `allowed_actions`). Callers checked access.
pub async fn load_application(db: &PgPool, id: Uuid, owner: bool) -> Result<Application, AppError> {
    let row = repo::applications::find_view(db, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Application::build(row, owner)
}

/// Field errors for an unknown application status filter.
pub fn parse_statuses(raw: Option<&str>) -> Result<Vec<String>, ValidationErrors> {
    let mut statuses = Vec::new();
    for part in raw.unwrap_or_default().split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some(status) = ApplicationStatus::parse(part) else {
            let mut errors = ValidationErrors::new();
            errors.push(
                "status",
                format!(
                    "Unknown status `{part}`. Use: {}.",
                    ApplicationStatus::ALL
                        .map(ApplicationStatus::as_str)
                        .join(", ")
                ),
            );
            return Err(errors);
        };
        if !statuses.iter().any(|s| s == status.as_str()) {
            statuses.push(status.as_str().to_owned());
        }
    }
    Ok(statuses)
}
