//! Campaigns and applications (SPEC §3, §6, §9).
//!
//! A brand with an active Brand Pass posts a campaign; creators apply with a short
//! pitch; the brand shortlists, rejects, or turns an application into an offer.
//!
//! - [`CampaignInput::validate`]: `POST /campaigns`. `title` 3-120 (single line),
//!   `description` 1-4000 (multi-line), `niche` (and optional `city`) from the catalog,
//!   `compensation` like offers with `budget_per_creator_paisa` (1 to 10,000,000) for
//!   the paid kinds and none for barter, `product_details` (multi-line, ≤500) required
//!   for barter and paid + product and refused for paid (like offers), `deliverables`
//!   exactly like offers, `deadline` from tomorrow (Asia/Karachi) up to 180 days ahead.
//! - [`CampaignPatch::apply`]: `PATCH /campaigns/{id}`, the same rules per field plus
//!   `status open|closed`. Content can change only while the campaign is (or is being
//!   re-) opened; reopening needs a deadline that has not passed.
//! - [`ApplicationInput::validate`]: `pitch` 1-500 (multi-line).
//! - [`ApplicationStatus::after`]: `pending → shortlisted | rejected | converted`,
//!   `shortlisted → rejected | converted`; `rejected` and `converted` are final.
//! - [`ApplicationQuota`]: 5 applications per Asia/Karachi calendar month, 30 with an
//!   active Creator Pass, counted by when the applications were created.
//! - [`CampaignSearch::validate`]: `GET /campaigns` filters.

use std::fmt;

use serde::{Deserialize, Serialize};
use time::{Date, Month};

use crate::creator::{parse_city, parse_niche};
use crate::discovery::parse_query;
use crate::money::Paisa;
use crate::offer::{
    self, Compensation, Deliverable, DeliverableInput, parse_compensation, parse_deadline,
    parse_deliverables,
};
use crate::pagination::PageRequest;
use crate::patch::Patch;
use crate::text::{
    CONTROL_CHARS_MESSAGE, has_control_chars, normalize_multi_line, normalize_single_line,
};
use crate::validation::ValidationErrors;

pub const TITLE_MIN_LEN: usize = 3;
pub const TITLE_MAX_LEN: usize = 120;
pub const DESCRIPTION_MAX_LEN: usize = 4000;
pub const PITCH_MAX_LEN: usize = 500;
/// Highest budget per creator: Rs 100,000 (the offer maximum).
pub const MAX_BUDGET: Paisa = offer::MAX_AMOUNT;
/// Applications per calendar month without a Creator Pass.
pub const FREE_MONTHLY_APPLICATIONS: u32 = 5;
/// Applications per calendar month with an active Creator Pass (SPEC §6).
pub const PASS_MONTHLY_APPLICATIONS: u32 = 30;

// ---------------------------------------------------------------- campaigns

/// `campaigns.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum CampaignStatus {
    /// Takes applications until its deadline.
    Open,
    /// Closed by the brand (no new applications).
    Closed,
}

impl CampaignStatus {
    pub const ALL: [Self; 2] = [Self::Open, Self::Closed];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// Whether a campaign takes applications on `today` (Asia/Karachi): it is open and its
/// deadline has not passed (applying on the deadline day still works).
pub fn accepts_applications(status: CampaignStatus, deadline: Date, today: Date) -> bool {
    status == CampaignStatus::Open && deadline >= today
}

/// `POST /campaigns` as received (every field optional so all problems are reported).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CampaignInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub niche: Option<String>,
    pub city: Option<String>,
    pub compensation: Option<String>,
    pub budget_per_creator_paisa: Option<i64>,
    pub product_details: Option<String>,
    pub deliverables: Option<Vec<DeliverableInput>>,
    pub deadline: Option<String>,
}

/// A campaign's content (everything but its status), validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignFields {
    pub title: String,
    pub description: String,
    /// Niche key.
    pub niche: String,
    /// City key; `None` = any city.
    pub city: Option<String>,
    pub compensation: Compensation,
    /// Set exactly when the compensation includes cash.
    pub budget: Option<Paisa>,
    /// What creators get; set exactly when the compensation includes a product.
    pub product_details: Option<String>,
    pub deliverables: Vec<Deliverable>,
    pub deadline: Date,
}

impl CampaignInput {
    /// Validates every field; `today` is the current Asia/Karachi date.
    pub fn validate(self, today: Date) -> Result<CampaignFields, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let e = &mut errors;
        let title = take(e, "title", parse_title(self.title.as_deref()));
        let description = take(
            e,
            "description",
            parse_description(self.description.as_deref()),
        );
        let niche = take(e, "niche", parse_required_niche(self.niche.as_deref()));
        let city = take(e, "city", parse_optional_city(self.city.as_deref()));
        let compensation = take(
            e,
            "compensation",
            parse_compensation(self.compensation.as_deref()),
        );
        let budget = match compensation {
            Some(compensation) => take(
                e,
                "budget_per_creator_paisa",
                parse_budget(compensation, self.budget_per_creator_paisa),
            ),
            None => None,
        };
        let product_details = match compensation {
            Some(compensation) => take(
                e,
                "product_details",
                parse_product(compensation, self.product_details.as_deref()),
            ),
            None => None,
        };
        let deadline = take(
            e,
            "deadline",
            parse_deadline(self.deadline.as_deref(), today),
        );
        let deliverables = parse_deliverables(self.deliverables, &mut errors);
        match (
            (title, description, niche, city),
            (compensation, budget, product_details),
            deliverables,
            deadline,
        ) {
            (
                (Some(title), Some(description), Some(niche), Some(city)),
                (Some(compensation), Some(budget), Some(product_details)),
                Some(deliverables),
                Some(deadline),
            ) if errors.is_empty() => Ok(CampaignFields {
                title,
                description,
                niche,
                city,
                compensation,
                budget,
                product_details,
                deliverables,
                deadline,
            }),
            _ => Err(errors),
        }
    }
}

/// `PATCH /campaigns/{id}` as received: a missing field keeps its value; `null` clears
/// `city` (any city), `budget_per_creator_paisa` (barter only) and `product_details`
/// (paid only) and is an error for the required fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CampaignPatch {
    pub title: Patch<String>,
    pub description: Patch<String>,
    pub niche: Patch<String>,
    pub city: Patch<String>,
    pub compensation: Patch<String>,
    pub budget_per_creator_paisa: Patch<i64>,
    pub product_details: Patch<String>,
    pub deliverables: Patch<Vec<DeliverableInput>>,
    pub deadline: Patch<String>,
    pub status: Patch<String>,
}

/// What a valid patch leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchedCampaign {
    pub fields: CampaignFields,
    pub status: CampaignStatus,
    /// The content differs from before (not just the status).
    pub content_changed: bool,
    /// A closed campaign is opened again (the caller must check the Brand Pass).
    pub reopened: bool,
}

/// Why a patch can't be applied.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CampaignPatchError {
    /// 422 with field errors.
    #[error(transparent)]
    Invalid(#[from] ValidationErrors),
    /// The content of a closed campaign can't change (unless it is reopened too).
    #[error("a closed campaign can't be edited")]
    Closed,
}

impl CampaignPatch {
    /// Applies the patch to the campaign's current content and status. `today` is the
    /// current Asia/Karachi date.
    ///
    /// Switching `compensation` to `barter` drops the budget; switching to a paid kind
    /// needs a budget (sent now or already stored). Likewise switching to `paid` drops
    /// the product details, and a kind with a product needs them. A new `deadline` follows the create
    /// rules; reopening keeps the stored deadline only if it has not passed.
    pub fn apply(
        self,
        current: &CampaignFields,
        status: CampaignStatus,
        today: Date,
    ) -> Result<PatchedCampaign, CampaignPatchError> {
        let mut errors = ValidationErrors::new();
        let e = &mut errors;
        let title = patched(e, "title", self.title, &current.title, parse_title);
        let description = patched(
            e,
            "description",
            self.description,
            &current.description,
            parse_description,
        );
        let niche = patched(e, "niche", self.niche, &current.niche, parse_required_niche);
        let city = match self.city {
            Patch::Keep => current.city.clone(),
            Patch::Clear => None,
            Patch::Set(raw) => take(e, "city", parse_optional_city(Some(&raw))).flatten(),
        };
        let compensation = patched(
            e,
            "compensation",
            self.compensation,
            &current.compensation,
            parse_compensation,
        );
        let budget = patched_budget(e, &self.budget_per_creator_paisa, compensation, current);
        let product_details = patched_product(e, self.product_details, compensation, current);
        let deliverables = match self.deliverables {
            Patch::Keep => current.deliverables.clone(),
            Patch::Clear => parse_deliverables(None, e).unwrap_or_default(),
            Patch::Set(items) => parse_deliverables(Some(items), e).unwrap_or_default(),
        };
        let deadline = patched(e, "deadline", self.deadline, &current.deadline, |raw| {
            parse_deadline(raw, today)
        });
        let next_status = match self.status {
            Patch::Keep => status,
            Patch::Clear => {
                e.push("status", "Choose open or closed.");
                status
            }
            Patch::Set(raw) => CampaignStatus::parse(&raw).unwrap_or_else(|| {
                e.push("status", "Choose open or closed.");
                status
            }),
        };
        let reopened = status == CampaignStatus::Closed && next_status == CampaignStatus::Open;
        if reopened && deadline < today && !errors.iter().any(|err| err.field == "deadline") {
            errors.push(
                "deadline",
                "The deadline has passed. Choose a new deadline to reopen the campaign.",
            );
        }
        if !errors.is_empty() {
            return Err(errors.into());
        }
        let fields = CampaignFields {
            title,
            description,
            niche,
            city,
            compensation,
            budget,
            product_details,
            deliverables,
            deadline,
        };
        let content_changed = fields != *current;
        if content_changed && status == CampaignStatus::Closed && !reopened {
            return Err(CampaignPatchError::Closed);
        }
        Ok(PatchedCampaign {
            fields,
            status: next_status,
            content_changed,
            reopened,
        })
    }
}

/// The budget after a patch: kept, replaced or cleared, following `compensation`
/// (a kind with cash needs one; barter has none).
fn patched_budget(
    errors: &mut ValidationErrors,
    patch: &Patch<i64>,
    compensation: Compensation,
    current: &CampaignFields,
) -> Option<Paisa> {
    const FIELD: &str = "budget_per_creator_paisa";
    match *patch {
        Patch::Set(paisa) => take(errors, FIELD, parse_budget(compensation, Some(paisa))).flatten(),
        Patch::Clear => take(errors, FIELD, parse_budget(compensation, None)).flatten(),
        Patch::Keep if compensation.has_cash() => {
            if current.budget.is_none() {
                errors.push(FIELD, "Enter the budget per creator.");
            }
            current.budget
        }
        Patch::Keep => None,
    }
}

/// The product details after a patch, following `compensation` like the budget
/// (barter and paid + product need them; paid has none).
fn patched_product(
    errors: &mut ValidationErrors,
    patch: Patch<String>,
    compensation: Compensation,
    current: &CampaignFields,
) -> Option<String> {
    const FIELD: &str = "product_details";
    match patch {
        Patch::Set(raw) => take(errors, FIELD, parse_product(compensation, Some(&raw))).flatten(),
        Patch::Clear => take(errors, FIELD, parse_product(compensation, None)).flatten(),
        Patch::Keep if compensation.has_product() => {
            if current.product_details.is_none() {
                errors.push(FIELD, PRODUCT_MISSING);
            }
            current.product_details.clone()
        }
        Patch::Keep => None,
    }
}

/// The patched value of a required field: kept, or parsed from the new value (`null`
/// reports the field's "missing" message). On error the current value stands in, so
/// the remaining checks still run.
fn patched<T: Clone>(
    errors: &mut ValidationErrors,
    field: &str,
    patch: Patch<String>,
    current: &T,
    parse: impl FnOnce(Option<&str>) -> Result<T, String>,
) -> T {
    let raw = match patch {
        Patch::Keep => return current.clone(),
        Patch::Clear => None,
        Patch::Set(raw) => Some(raw),
    };
    take(errors, field, parse(raw.as_deref())).unwrap_or_else(|| current.clone())
}

/// `Some(value)`, or `None` after recording the error under `field`.
fn take<T>(errors: &mut ValidationErrors, field: &str, result: Result<T, String>) -> Option<T> {
    result.map_err(|message| errors.push(field, message)).ok()
}

fn parse_title(raw: Option<&str>) -> Result<String, String> {
    let Some(title) = raw.and_then(normalize_single_line) else {
        return Err("Give the campaign a title.".to_owned());
    };
    if has_control_chars(&title) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    let len = title.chars().count();
    if len < TITLE_MIN_LEN {
        Err(format!("Must be at least {TITLE_MIN_LEN} characters."))
    } else if len > TITLE_MAX_LEN {
        Err(format!("Must be at most {TITLE_MAX_LEN} characters."))
    } else {
        Ok(title)
    }
}

fn parse_description(raw: Option<&str>) -> Result<String, String> {
    let Some(description) = raw.map(normalize_multi_line).transpose()?.flatten() else {
        return Err("Describe the campaign and what creators should make.".to_owned());
    };
    if description.chars().count() > DESCRIPTION_MAX_LEN {
        return Err(format!("Must be at most {DESCRIPTION_MAX_LEN} characters."));
    }
    Ok(description)
}

fn parse_required_niche(raw: Option<&str>) -> Result<String, String> {
    match raw.map(str::trim).filter(|raw| !raw.is_empty()) {
        Some(raw) => parse_niche(raw),
        None => Err("Choose a niche.".to_owned()),
    }
}

/// A city key, or `None` (any city) when blank or missing.
fn parse_optional_city(raw: Option<&str>) -> Result<Option<String>, String> {
    raw.map(str::trim)
        .filter(|raw| !raw.is_empty())
        .map(parse_city)
        .transpose()
}

fn parse_budget(compensation: Compensation, raw: Option<i64>) -> Result<Option<Paisa>, String> {
    match (compensation.has_cash(), raw) {
        (false, None) => Ok(None),
        (false, Some(_)) => Err("Barter campaigns have no cash budget.".to_owned()),
        (true, None) => Err("Enter the budget per creator.".to_owned()),
        (true, Some(paisa)) => {
            let budget = Paisa::new(paisa);
            if budget <= Paisa::ZERO {
                Err("Enter a budget above zero.".to_owned())
            } else if budget > MAX_BUDGET {
                Err(format!("Must be at most {MAX_BUDGET}."))
            } else {
                Ok(Some(budget))
            }
        }
    }
}

const PRODUCT_MISSING: &str = "Describe the product creators get.";

/// `product_details`: required (multi-line, at most 500 characters) when the
/// compensation includes a product, refused for `paid`.
fn parse_product(compensation: Compensation, raw: Option<&str>) -> Result<Option<String>, String> {
    let details = raw.map(normalize_multi_line).transpose()?.flatten();
    match (compensation.has_product(), details) {
        (false, None) => Ok(None),
        (false, Some(_)) => {
            Err("Only barter and paid + product campaigns include a product.".to_owned())
        }
        (true, None) => Err(PRODUCT_MISSING.to_owned()),
        (true, Some(details)) if details.chars().count() > offer::PRODUCT_DETAILS_MAX_LEN => {
            Err(format!(
                "Must be at most {} characters.",
                offer::PRODUCT_DETAILS_MAX_LEN
            ))
        }
        (true, Some(details)) => Ok(Some(details)),
    }
}

// ---------------------------------------------------------------- listing

/// `GET /campaigns` order. Ties are broken by id, so paging is stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CampaignSort {
    /// Most recently posted first (default).
    #[default]
    Newest,
    /// Soonest deadline first.
    Deadline,
}

impl CampaignSort {
    pub const ALL: [Self; 2] = [Self::Newest, Self::Deadline];

    /// The query value (also what the SQL `ORDER BY` switches on).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Deadline => "deadline",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|sort| sort.as_str() == raw)
    }
}

impl fmt::Display for CampaignSort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `GET /campaigns` query values, exactly as received. Blank values count as missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CampaignSearch {
    pub niche: Option<String>,
    pub city: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
    /// Brands only (their own campaigns); creators always see open ones.
    pub status: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
}

/// Validated `GET /campaigns` filters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignFilter {
    pub niche: Option<String>,
    /// Campaigns for this city or for any city.
    pub city: Option<String>,
    /// Trimmed, whitespace collapsed, without a leading `@`.
    pub q: Option<String>,
    pub sort: CampaignSort,
    pub status: Option<CampaignStatus>,
    pub page: PageRequest,
}

fn present(raw: Option<&String>) -> Option<&str> {
    raw.map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

impl CampaignSearch {
    /// Validates every value, reporting all problems at once.
    pub fn validate(self) -> Result<CampaignFilter, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let niche = present(self.niche.as_ref())
            .map(parse_niche)
            .transpose()
            .map_err(|message| errors.push("niche", message))
            .ok()
            .flatten();
        let city = present(self.city.as_ref())
            .map(parse_city)
            .transpose()
            .map_err(|message| errors.push("city", message))
            .ok()
            .flatten();
        let q = self
            .q
            .as_deref()
            .map(parse_query)
            .transpose()
            .map_err(|message| errors.push("q", message))
            .ok()
            .flatten()
            .flatten();
        let sort = match present(self.sort.as_ref()) {
            None => CampaignSort::default(),
            Some(raw) => CampaignSort::parse(raw).unwrap_or_else(|| {
                errors.push("sort", "Use newest or deadline.");
                CampaignSort::default()
            }),
        };
        let status = match present(self.status.as_ref()) {
            None => None,
            Some(raw) => CampaignStatus::parse(raw).or_else(|| {
                errors.push("status", "Use open or closed.");
                None
            }),
        };
        let page = PageRequest::parse(self.page.as_deref(), self.per_page.as_deref())
            .map_err(|page_errors| errors.merge(page_errors))
            .unwrap_or_default();
        if errors.is_empty() {
            Ok(CampaignFilter {
                niche,
                city,
                q,
                sort,
                status,
                page,
            })
        } else {
            Err(errors)
        }
    }
}

// ---------------------------------------------------------------- applications

/// `applications.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum ApplicationStatus {
    /// Waiting for the brand.
    Pending,
    /// The brand is interested.
    Shortlisted,
    /// Final: the brand went with other creators.
    Rejected,
    /// Final: the brand sent this creator an offer (`deal_id`).
    Converted,
}

impl ApplicationStatus {
    pub const ALL: [Self; 4] = [
        Self::Pending,
        Self::Shortlisted,
        Self::Rejected,
        Self::Converted,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Shortlisted => "shortlisted",
            Self::Rejected => "rejected",
            Self::Converted => "converted",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }

    /// No further changes.
    pub const fn is_final(self) -> bool {
        matches!(self, Self::Rejected | Self::Converted)
    }

    /// The status after the brand does `action`, or `None` if it isn't allowed now.
    pub const fn after(self, action: ApplicationAction) -> Option<Self> {
        match (self, action) {
            (Self::Pending, ApplicationAction::Shortlist) => Some(Self::Shortlisted),
            (Self::Pending | Self::Shortlisted, ApplicationAction::Reject) => Some(Self::Rejected),
            (Self::Pending | Self::Shortlisted, ApplicationAction::Convert) => {
                Some(Self::Converted)
            }
            _ => None,
        }
    }

    /// What the brand can do next, in API (URL) form.
    pub fn allowed_actions(self) -> Vec<ApplicationAction> {
        ApplicationAction::ALL
            .into_iter()
            .filter(|action| self.after(*action).is_some())
            .collect()
    }
}

/// What a campaign's brand does with an application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum ApplicationAction {
    /// `POST /applications/{id}/shortlist`.
    Shortlist,
    /// `POST /applications/{id}/reject`.
    Reject,
    /// `POST /applications/{id}/offer`: send the applicant an offer.
    #[serde(rename = "offer")]
    Convert,
}

impl ApplicationAction {
    pub const ALL: [Self; 3] = [Self::Shortlist, Self::Reject, Self::Convert];

    /// The URL segment.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Shortlist => "shortlist",
            Self::Reject => "reject",
            Self::Convert => "offer",
        }
    }
}

/// `POST /campaigns/{id}/applications` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplicationInput {
    pub pitch: Option<String>,
}

impl ApplicationInput {
    /// The pitch: 1-500 characters, line breaks kept.
    pub fn validate(self) -> Result<String, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let pitch = match self.pitch.as_deref().map(normalize_multi_line) {
            None | Some(Ok(None)) => {
                errors.push("pitch", "Tell the brand why you're a good fit.");
                None
            }
            Some(Ok(Some(pitch))) if pitch.chars().count() > PITCH_MAX_LEN => {
                errors.push(
                    "pitch",
                    format!("Must be at most {PITCH_MAX_LEN} characters."),
                );
                None
            }
            Some(Ok(Some(pitch))) => Some(pitch),
            Some(Err(message)) => {
                errors.push("pitch", message);
                None
            }
        };
        match pitch {
            Some(pitch) if errors.is_empty() => Ok(pitch),
            _ => Err(errors),
        }
    }
}

// ---------------------------------------------------------------- quota

/// How many applications a creator may send per calendar month.
pub const fn monthly_application_limit(has_creator_pass: bool) -> u32 {
    if has_creator_pass {
        PASS_MONTHLY_APPLICATIONS
    } else {
        FREE_MONTHLY_APPLICATIONS
    }
}

/// The first day of `today`'s month.
pub fn month_start(today: Date) -> Date {
    today.replace_day(1).unwrap_or(today)
}

/// The first day of the month after `today`'s.
pub fn next_month_start(today: Date) -> Date {
    let (year, month) = match today.month() {
        Month::December => (today.year() + 1, Month::January),
        month => (today.year(), month.next()),
    };
    Date::from_calendar_date(year, month, 1).unwrap_or(today)
}

/// A creator's applications this Asia/Karachi calendar month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ApplicationQuota {
    /// Applications sent this month (any status).
    pub used: u32,
    /// 5, or 30 with an active Creator Pass.
    #[cfg_attr(feature = "openapi", schema(example = 5))]
    pub limit: u32,
    /// When the count starts again: the first day of next month (Asia/Karachi).
    #[serde(serialize_with = "serialize_date")]
    #[cfg_attr(
        feature = "openapi",
        schema(value_type = String, format = Date, example = "2027-01-01")
    )]
    pub resets_on: Date,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `serialize_with` signature"
)]
fn serialize_date<S: serde::Serializer>(date: &Date, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(date)
}

impl ApplicationQuota {
    /// From this month's application count; `today` is the Asia/Karachi date.
    pub fn new(used: i64, has_creator_pass: bool, today: Date) -> Self {
        Self {
            used: u32::try_from(used.max(0)).unwrap_or(u32::MAX),
            limit: monthly_application_limit(has_creator_pass),
            resets_on: next_month_start(today),
        }
    }

    pub const fn remaining(&self) -> u32 {
        self.limit.saturating_sub(self.used)
    }

    /// No application left this month.
    pub const fn is_exhausted(&self) -> bool {
        self.used >= self.limit
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::offer::DeliverableKind;

    const TODAY: Date = date!(2026 - 12 - 02);

    fn valid() -> CampaignInput {
        CampaignInput {
            title: Some("  Winter   shawl styling ".into()),
            description: Some("Style our shawls.\r\n\r\n\r\nTag @noorthreads.".into()),
            niche: Some(" Fashion ".into()),
            city: Some("LAHORE".into()),
            compensation: Some("paid".into()),
            budget_per_creator_paisa: Some(2_000_000),
            product_details: None,
            deliverables: Some(vec![DeliverableInput {
                kind: Some("reel".into()),
                count: Some(1),
                notes: Some(" 30 seconds ".into()),
            }]),
            deadline: Some("2026-12-20".into()),
        }
    }

    fn fields() -> CampaignFields {
        valid().validate(TODAY).unwrap()
    }

    fn invalid(result: Result<PatchedCampaign, CampaignPatchError>) -> ValidationErrors {
        match result {
            Err(CampaignPatchError::Invalid(errors)) => errors,
            other => panic!("expected validation errors, got {other:?}"),
        }
    }

    #[test]
    fn a_valid_campaign_is_normalized() {
        let campaign = fields();
        assert_eq!(campaign.title, "Winter shawl styling");
        assert_eq!(
            campaign.description,
            "Style our shawls.\n\nTag @noorthreads."
        );
        assert_eq!(campaign.niche, "fashion");
        assert_eq!(campaign.city.as_deref(), Some("lahore"));
        assert_eq!(campaign.compensation, Compensation::Paid);
        assert_eq!(campaign.budget, Some(Paisa::new(2_000_000)));
        assert_eq!(
            campaign.deliverables,
            [Deliverable {
                kind: DeliverableKind::Reel,
                count: 1,
                notes: Some("30 seconds".into()),
            }]
        );
        assert_eq!(campaign.deadline, date!(2026 - 12 - 20));
    }

    #[test]
    fn city_is_optional_and_barter_has_no_budget() {
        let campaign = CampaignInput {
            city: Some("  ".into()),
            compensation: Some("barter".into()),
            budget_per_creator_paisa: None,
            product_details: Some("  A shawl \r\n\r\n\r\nworth Rs 6,000 ".into()),
            ..valid()
        }
        .validate(TODAY)
        .unwrap();
        assert_eq!(campaign.city, None);
        assert_eq!(campaign.budget, None);
        assert_eq!(
            campaign.product_details.as_deref(),
            Some("A shawl\n\nworth Rs 6,000")
        );
        let errors = CampaignInput {
            compensation: Some("barter".into()),
            ..valid()
        }
        .validate(TODAY)
        .unwrap_err();
        assert_eq!(
            errors.message_for("budget_per_creator_paisa"),
            Some("Barter campaigns have no cash budget.")
        );
        assert_eq!(
            errors.message_for("product_details"),
            Some("Describe the product creators get.")
        );
    }

    #[test]
    fn product_details_follow_the_compensation() {
        // Paid campaigns have no product.
        let errors = CampaignInput {
            product_details: Some("A shawl".into()),
            ..valid()
        }
        .validate(TODAY)
        .unwrap_err();
        assert_eq!(
            errors.message_for("product_details"),
            Some("Only barter and paid + product campaigns include a product.")
        );
        let both = CampaignInput {
            compensation: Some("paid_plus_product".into()),
            product_details: Some("Two lawn suits".into()),
            ..valid()
        }
        .validate(TODAY)
        .unwrap();
        assert_eq!(both.product_details.as_deref(), Some("Two lawn suits"));
        let errors = CampaignInput {
            compensation: Some("paid_plus_product".into()),
            product_details: Some("x".repeat(501)),
            ..valid()
        }
        .validate(TODAY)
        .unwrap_err();
        assert_eq!(
            errors.message_for("product_details"),
            Some("Must be at most 500 characters.")
        );

        // Patches: clearing needs a paid campaign; switching to paid drops it.
        let errors = invalid(
            CampaignPatch {
                product_details: Patch::Clear,
                ..CampaignPatch::default()
            }
            .apply(&both, CampaignStatus::Open, TODAY),
        );
        assert!(errors.message_for("product_details").is_some());
        let paid = CampaignPatch {
            compensation: Patch::Set("paid".into()),
            ..CampaignPatch::default()
        }
        .apply(&both, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(paid.fields.product_details, None);
        let changed = CampaignPatch {
            product_details: Patch::Set(" One lawn suit ".into()),
            ..CampaignPatch::default()
        }
        .apply(&both, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(
            changed.fields.product_details.as_deref(),
            Some("One lawn suit")
        );
        assert!(changed.content_changed);
    }

    #[test]
    fn an_empty_body_reports_every_required_field() {
        let errors = CampaignInput::default().validate(TODAY).unwrap_err();
        let fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        assert_eq!(
            fields,
            [
                "title",
                "description",
                "niche",
                "compensation",
                "deadline",
                "deliverables"
            ]
        );
    }

    #[test]
    fn rejects_out_of_range_values() {
        let errors = CampaignInput {
            title: Some("ab".into()),
            description: Some("x".repeat(DESCRIPTION_MAX_LEN + 1)),
            niche: Some("crypto".into()),
            city: Some("london".into()),
            compensation: Some("paid_plus_product".into()),
            budget_per_creator_paisa: Some(10_000_001),
            product_details: Some("A lawn suit".into()),
            deliverables: Some(vec![DeliverableInput {
                kind: Some("tweet".into()),
                count: Some(11),
                notes: None,
            }]),
            deadline: Some("2026-12-02".into()),
        }
        .validate(TODAY)
        .unwrap_err();
        assert_eq!(
            errors.message_for("title"),
            Some("Must be at least 3 characters.")
        );
        assert_eq!(
            errors.message_for("description"),
            Some("Must be at most 4000 characters.")
        );
        assert_eq!(
            errors.message_for("niche"),
            Some("Choose a niche from the list.")
        );
        assert_eq!(
            errors.message_for("city"),
            Some("Choose a city from the list.")
        );
        assert_eq!(
            errors.message_for("budget_per_creator_paisa"),
            Some("Must be at most Rs 100,000.")
        );
        assert!(errors.message_for("deliverables[0].kind").is_some());
        assert!(errors.message_for("deliverables[0].count").is_some());
        assert_eq!(
            errors.message_for("deadline"),
            Some("The deadline must be tomorrow or later.")
        );
        let errors = CampaignInput {
            budget_per_creator_paisa: Some(0),
            deadline: Some("2027-06-01".into()),
            title: Some("Bad\u{7}title".into()),
            ..valid()
        }
        .validate(TODAY)
        .unwrap_err();
        assert_eq!(
            errors.message_for("budget_per_creator_paisa"),
            Some("Enter a budget above zero.")
        );
        assert_eq!(
            errors.message_for("deadline"),
            Some("The deadline can be at most 180 days away.")
        );
        assert!(errors.message_for("title").is_some());
        // The furthest allowed deadline.
        assert!(
            CampaignInput {
                deadline: Some("2027-05-31".into()),
                ..valid()
            }
            .validate(TODAY)
            .is_ok()
        );
    }

    #[test]
    fn open_campaigns_take_applications_until_the_deadline_day() {
        let open = CampaignStatus::Open;
        assert!(accepts_applications(open, TODAY, TODAY));
        assert!(accepts_applications(open, date!(2026 - 12 - 03), TODAY));
        assert!(!accepts_applications(open, date!(2026 - 12 - 01), TODAY));
        assert!(!accepts_applications(
            CampaignStatus::Closed,
            date!(2026 - 12 - 20),
            TODAY
        ));
        assert_eq!(
            CampaignStatus::parse(" Closed "),
            Some(CampaignStatus::Closed)
        );
        assert_eq!(CampaignStatus::parse("archived"), None);
    }

    #[test]
    fn an_empty_patch_changes_nothing() {
        let current = fields();
        let patched = CampaignPatch::default()
            .apply(&current, CampaignStatus::Open, TODAY)
            .unwrap();
        assert_eq!(patched.fields, current);
        assert_eq!(patched.status, CampaignStatus::Open);
        assert!(!patched.content_changed && !patched.reopened);
    }

    #[test]
    fn patches_validate_each_sent_field() {
        let current = fields();
        let patched = CampaignPatch {
            title: Patch::Set(" Shawls,  again ".into()),
            city: Patch::Clear,
            deadline: Patch::Set("2027-01-10".into()),
            ..CampaignPatch::default()
        }
        .apply(&current, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(patched.fields.title, "Shawls, again");
        assert_eq!(patched.fields.city, None);
        assert_eq!(patched.fields.deadline, date!(2027 - 01 - 10));
        assert!(patched.content_changed);

        let errors = invalid(
            CampaignPatch {
                title: Patch::Clear,
                niche: Patch::Set("crypto".into()),
                deliverables: Patch::Set(Vec::new()),
                deadline: Patch::Set("2026-12-01".into()),
                status: Patch::Set("archived".into()),
                ..CampaignPatch::default()
            }
            .apply(&current, CampaignStatus::Open, TODAY),
        );
        let fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        assert_eq!(
            fields,
            ["title", "niche", "deliverables", "deadline", "status"]
        );
    }

    #[test]
    fn compensation_changes_carry_the_budget_rules() {
        let current = fields();
        // Paid -> barter drops the budget (and needs the product).
        let errors = invalid(
            CampaignPatch {
                compensation: Patch::Set("barter".into()),
                ..CampaignPatch::default()
            }
            .apply(&current, CampaignStatus::Open, TODAY),
        );
        assert!(errors.message_for("product_details").is_some());
        let barter = CampaignPatch {
            compensation: Patch::Set("barter".into()),
            product_details: Patch::Set("A shawl".into()),
            ..CampaignPatch::default()
        }
        .apply(&current, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(barter.fields.compensation, Compensation::Barter);
        assert_eq!(barter.fields.budget, None);
        // Barter -> paid needs a budget.
        let errors = invalid(
            CampaignPatch {
                compensation: Patch::Set("paid".into()),
                ..CampaignPatch::default()
            }
            .apply(&barter.fields, CampaignStatus::Open, TODAY),
        );
        assert_eq!(
            errors.message_for("budget_per_creator_paisa"),
            Some("Enter the budget per creator.")
        );
        let paid = CampaignPatch {
            compensation: Patch::Set("paid_plus_product".into()),
            budget_per_creator_paisa: Patch::Set(900_000),
            ..CampaignPatch::default()
        }
        .apply(&barter.fields, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(paid.fields.budget, Some(Paisa::new(900_000)));
        // A budget can't be cleared while the campaign pays cash.
        let errors = invalid(
            CampaignPatch {
                budget_per_creator_paisa: Patch::Clear,
                ..CampaignPatch::default()
            }
            .apply(&current, CampaignStatus::Open, TODAY),
        );
        assert!(errors.message_for("budget_per_creator_paisa").is_some());
    }

    #[test]
    fn closed_campaigns_only_close_or_reopen() {
        let current = fields();
        // Editing a closed campaign is refused...
        let edit = CampaignPatch {
            title: Patch::Set("A new title".into()),
            ..CampaignPatch::default()
        };
        assert_eq!(
            edit.clone()
                .apply(&current, CampaignStatus::Closed, TODAY)
                .unwrap_err(),
            CampaignPatchError::Closed
        );
        // ...unless the values are unchanged...
        let same = CampaignPatch {
            title: Patch::Set(current.title.clone()),
            status: Patch::Set("closed".into()),
            ..CampaignPatch::default()
        }
        .apply(&current, CampaignStatus::Closed, TODAY)
        .unwrap();
        assert!(!same.content_changed && !same.reopened);
        // ...or the campaign is reopened in the same request.
        let reopened = CampaignPatch {
            status: Patch::Set("open".into()),
            ..edit.clone()
        }
        .apply(&current, CampaignStatus::Closed, TODAY)
        .unwrap();
        assert!(reopened.reopened && reopened.content_changed);
        assert_eq!(reopened.status, CampaignStatus::Open);
        // An open campaign can be edited and closed at once.
        let closed = CampaignPatch {
            status: Patch::Set("closed".into()),
            ..edit
        }
        .apply(&current, CampaignStatus::Open, TODAY)
        .unwrap();
        assert_eq!(closed.status, CampaignStatus::Closed);
        assert!(!closed.reopened);
    }

    #[test]
    fn reopening_needs_a_deadline_that_has_not_passed() {
        let past = CampaignFields {
            deadline: date!(2026 - 11 - 30),
            ..fields()
        };
        let reopen = CampaignPatch {
            status: Patch::Set("open".into()),
            ..CampaignPatch::default()
        };
        let errors = invalid(reopen.clone().apply(&past, CampaignStatus::Closed, TODAY));
        assert!(
            errors
                .message_for("deadline")
                .is_some_and(|m| m.starts_with("The deadline has passed"))
        );
        let today = CampaignFields {
            deadline: TODAY,
            ..fields()
        };
        assert!(
            reopen
                .clone()
                .apply(&today, CampaignStatus::Closed, TODAY)
                .unwrap()
                .reopened
        );
        let moved = CampaignPatch {
            deadline: Patch::Set("2026-12-24".into()),
            ..reopen
        }
        .apply(&past, CampaignStatus::Closed, TODAY)
        .unwrap();
        assert_eq!(moved.fields.deadline, date!(2026 - 12 - 24));
        // Opening an open campaign is not a reopen.
        let again = CampaignPatch {
            status: Patch::Set("open".into()),
            ..CampaignPatch::default()
        }
        .apply(&past, CampaignStatus::Open, TODAY)
        .unwrap();
        assert!(!again.reopened);
    }

    #[test]
    fn application_transitions_follow_the_spec() {
        use ApplicationAction::{Convert, Reject, Shortlist};
        use ApplicationStatus::{Converted, Pending, Rejected, Shortlisted};
        assert_eq!(Pending.after(Shortlist), Some(Shortlisted));
        assert_eq!(Pending.after(Reject), Some(Rejected));
        assert_eq!(Pending.after(Convert), Some(Converted));
        assert_eq!(Shortlisted.after(Shortlist), None);
        assert_eq!(Shortlisted.after(Reject), Some(Rejected));
        assert_eq!(Shortlisted.after(Convert), Some(Converted));
        for status in [Rejected, Converted] {
            assert!(status.is_final());
            assert!(status.allowed_actions().is_empty());
            for action in ApplicationAction::ALL {
                assert_eq!(status.after(action), None);
            }
        }
        assert_eq!(Pending.allowed_actions(), [Shortlist, Reject, Convert]);
        assert_eq!(Shortlisted.allowed_actions(), [Reject, Convert]);
        assert_eq!(
            ApplicationAction::ALL.map(ApplicationAction::as_str),
            ["shortlist", "reject", "offer"]
        );
        assert_eq!(serde_json_string(&Convert), "\"offer\"");
        assert_eq!(ApplicationStatus::parse("Shortlisted"), Some(Shortlisted));
        assert_eq!(ApplicationStatus::parse("accepted"), None);
    }

    fn serde_json_string<T: Serialize>(value: &T) -> String {
        serde_json::to_string(value).unwrap()
    }

    #[test]
    fn pitches_are_one_to_500_characters() {
        let pitch = ApplicationInput {
            pitch: Some("  I make  shawl reels.\r\n\r\n\r\nLahore based. ".into()),
        }
        .validate()
        .unwrap();
        assert_eq!(pitch, "I make shawl reels.\n\nLahore based.");
        for raw in [None, Some(" \n ".to_owned())] {
            let errors = ApplicationInput { pitch: raw }.validate().unwrap_err();
            assert_eq!(
                errors.message_for("pitch"),
                Some("Tell the brand why you're a good fit.")
            );
        }
        let errors = ApplicationInput {
            pitch: Some("x".repeat(PITCH_MAX_LEN + 1)),
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            errors.message_for("pitch"),
            Some("Must be at most 500 characters.")
        );
        assert!(
            ApplicationInput {
                pitch: Some("x".repeat(PITCH_MAX_LEN)),
            }
            .validate()
            .is_ok()
        );
        assert!(
            ApplicationInput {
                pitch: Some("a\u{0}b".into()),
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn quota_is_five_or_thirty_per_calendar_month() {
        assert_eq!(monthly_application_limit(false), 5);
        assert_eq!(monthly_application_limit(true), 30);
        let quota = ApplicationQuota::new(4, false, TODAY);
        assert_eq!(quota.remaining(), 1);
        assert!(!quota.is_exhausted());
        assert_eq!(quota.resets_on, date!(2027 - 01 - 01));
        let full = ApplicationQuota::new(5, false, TODAY);
        assert!(full.is_exhausted());
        assert_eq!(full.remaining(), 0);
        let pass = ApplicationQuota::new(5, true, TODAY);
        assert!(!pass.is_exhausted());
        assert_eq!(pass.remaining(), 25);
        assert_eq!(ApplicationQuota::new(-3, false, TODAY).used, 0);
        assert_eq!(
            serde_json_string(&quota),
            r#"{"used":4,"limit":5,"resets_on":"2027-01-01"}"#
        );
    }

    #[test]
    fn months_start_on_the_first() {
        assert_eq!(month_start(TODAY), date!(2026 - 12 - 01));
        assert_eq!(next_month_start(TODAY), date!(2027 - 01 - 01));
        assert_eq!(
            next_month_start(date!(2027 - 01 - 31)),
            date!(2027 - 02 - 01)
        );
        assert_eq!(month_start(date!(2027 - 02 - 28)), date!(2027 - 02 - 01));
    }

    #[test]
    fn search_filters_are_validated() {
        let filter = CampaignSearch::default().validate().unwrap();
        assert_eq!(
            filter,
            CampaignFilter {
                niche: None,
                city: None,
                q: None,
                sort: CampaignSort::Newest,
                status: None,
                page: PageRequest::default(),
            }
        );
        let filter = CampaignSearch {
            niche: Some("Fashion".into()),
            city: Some(" lahore".into()),
            q: Some("  @Shawl   reels ".into()),
            sort: Some("DEADLINE".into()),
            status: Some("closed".into()),
            page: Some("2".into()),
            per_page: Some("10".into()),
        }
        .validate()
        .unwrap();
        assert_eq!(filter.niche.as_deref(), Some("fashion"));
        assert_eq!(filter.city.as_deref(), Some("lahore"));
        assert_eq!(filter.q.as_deref(), Some("Shawl reels"));
        assert_eq!(filter.sort, CampaignSort::Deadline);
        assert_eq!(filter.status, Some(CampaignStatus::Closed));
        assert_eq!(filter.page.offset(), 10);
        let errors = CampaignSearch {
            niche: Some("crypto".into()),
            city: Some("london".into()),
            q: Some("x".repeat(101)),
            sort: Some("popular".into()),
            status: Some("archived".into()),
            page: Some("0".into()),
            per_page: None,
        }
        .validate()
        .unwrap_err();
        let fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        assert_eq!(fields, ["niche", "city", "q", "sort", "status", "page"]);
    }
}
