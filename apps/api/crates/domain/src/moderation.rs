//! Reports and admin moderation (SPEC §1, §4, §9): what a report says, how admins close
//! reports and disputes, suspensions, Spark adjustments and the admin list filters.
//!
//! Every input type takes the raw request values and validates them all at once (422
//! with one error per field). Ids are parsed by the API layer.

use serde::{Deserialize, Serialize};

use crate::account::AccountStatus;
use crate::deal::DealAction;
use crate::discovery::parse_query;
use crate::pagination::PageRequest;
use crate::role::Role;
use crate::text::{
    CONTROL_CHARS_MESSAGE, has_control_chars, normalize_multi_line, normalize_single_line,
};
use crate::validation::ValidationErrors;

pub const REPORT_DETAILS_MIN_LEN: usize = 10;
pub const REPORT_DETAILS_MAX_LEN: usize = 2000;
pub const RESOLUTION_NOTE_MIN_LEN: usize = 3;
pub const RESOLUTION_NOTE_MAX_LEN: usize = 1000;
pub const SUSPEND_REASON_MIN_LEN: usize = 3;
pub const SUSPEND_REASON_MAX_LEN: usize = 500;
pub const SPARKS_NOTE_MIN_LEN: usize = 3;
pub const SPARKS_NOTE_MAX_LEN: usize = 200;
/// Largest Spark adjustment (either way) in one admin action.
pub const MAX_SPARKS_ADJUSTMENT: i64 = 1000;

/// Why a user reports another (`reports.reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReportReason {
    /// Bought followers or engagement.
    FakeFollowers,
    /// A brand did not pay (or deliver the product) for a completed job.
    NonPayment,
    Harassment,
    Spam,
    Other,
}

impl ReportReason {
    pub const ALL: [Self; 5] = [
        Self::FakeFollowers,
        Self::NonPayment,
        Self::Harassment,
        Self::Spam,
        Self::Other,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FakeFollowers => "fake_followers",
            Self::NonPayment => "non_payment",
            Self::Harassment => "harassment",
            Self::Spam => "spam",
            Self::Other => "other",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.as_str() == raw)
    }
}

/// `reports.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// Waiting for an admin.
    Open,
    /// An admin acted on it.
    Resolved,
    /// An admin found nothing to act on.
    Dismissed,
}

impl ReportStatus {
    pub const ALL: [Self; 3] = [Self::Open, Self::Resolved, Self::Dismissed];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Resolved => "resolved",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// A free-text value: blank counts as missing; `min`-`max` characters after
/// normalization (multi-line keeps line breaks, single-line collapses whitespace).
pub fn parse_text(
    raw: Option<&str>,
    min: usize,
    max: usize,
    multi_line: bool,
) -> Result<String, String> {
    let value = match raw {
        None => None,
        Some(raw) if multi_line => normalize_multi_line(raw)?,
        // Whitespace (line breaks too) collapses to spaces; other control characters
        // are refused.
        Some(raw) => match normalize_single_line(raw) {
            Some(value) if has_control_chars(&value) => {
                return Err(CONTROL_CHARS_MESSAGE.to_owned());
            }
            value => value,
        },
    };
    let Some(value) = value else {
        return Err("This field is required.".to_owned());
    };
    let len = value.chars().count();
    if len < min {
        Err(format!("Must be at least {min} characters."))
    } else if len > max {
        Err(format!("Must be at most {max} characters."))
    } else {
        Ok(value)
    }
}

fn present(raw: Option<&String>) -> Option<&str> {
    raw.map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

// ---------------------------------------------------------------- reports

/// The text parts of `POST /reports` (the ids are checked by the API).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportInput {
    pub reason: Option<String>,
    pub details: Option<String>,
}

/// A valid report body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportFields {
    pub reason: ReportReason,
    /// Multi-line, 10-2000 characters.
    pub details: String,
}

impl ReportInput {
    /// Validates the reason and details. `errors` collects problems the caller found in
    /// the other fields (ids), so the 422 lists everything at once.
    pub fn validate(self, mut errors: ValidationErrors) -> Result<ReportFields, ValidationErrors> {
        let reason = if let Some(raw) = present(self.reason.as_ref()) {
            ReportReason::parse(raw).or_else(|| {
                errors.push(
                    "reason",
                    "Choose fake_followers, non_payment, harassment, spam or other.",
                );
                None
            })
        } else {
            errors.push("reason", "Choose a reason.");
            None
        };
        let details = parse_text(
            self.details.as_deref(),
            REPORT_DETAILS_MIN_LEN,
            REPORT_DETAILS_MAX_LEN,
            true,
        )
        .map_err(|message| errors.push("details", message))
        .ok();
        match (reason, details) {
            (Some(reason), Some(details)) if errors.is_empty() => {
                Ok(ReportFields { reason, details })
            }
            _ => Err(errors),
        }
    }
}

/// How an admin closes a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportOutcome {
    Resolved,
    Dismissed,
}

impl ReportOutcome {
    pub const fn status(self) -> ReportStatus {
        match self {
            Self::Resolved => ReportStatus::Resolved,
            Self::Dismissed => ReportStatus::Dismissed,
        }
    }
}

/// `POST /admin/reports/{id}/resolve` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReportResolutionInput {
    pub status: Option<String>,
    pub note: Option<String>,
}

/// A valid report resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportResolution {
    pub outcome: ReportOutcome,
    /// Multi-line, 3-1000 characters (for admins only).
    pub note: String,
}

impl ReportResolutionInput {
    pub fn validate(self) -> Result<ReportResolution, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let outcome = match present(self.status.as_ref()) {
            Some("resolved") => Some(ReportOutcome::Resolved),
            Some("dismissed") => Some(ReportOutcome::Dismissed),
            _ => {
                errors.push("status", "Use resolved or dismissed.");
                None
            }
        };
        let note = resolution_note(self.note.as_deref(), &mut errors);
        match (outcome, note) {
            (Some(outcome), Some(note)) if errors.is_empty() => {
                Ok(ReportResolution { outcome, note })
            }
            _ => Err(errors),
        }
    }
}

fn resolution_note(raw: Option<&str>, errors: &mut ValidationErrors) -> Option<String> {
    parse_text(raw, RESOLUTION_NOTE_MIN_LEN, RESOLUTION_NOTE_MAX_LEN, true)
        .map_err(|message| errors.push("note", message))
        .ok()
}

// ---------------------------------------------------------------- disputes

/// How an admin closes a disputed deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisputeOutcome {
    /// The work counts as done: the deal is `completed` (reviews open).
    Completed,
    /// The deal is `cancelled`.
    Cancelled,
}

impl DisputeOutcome {
    /// The state machine action (actor: admin).
    pub const fn action(self) -> DealAction {
        match self {
            Self::Completed => DealAction::ResolveCompleted,
            Self::Cancelled => DealAction::ResolveCancelled,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }
}

/// `POST /admin/deals/{id}/resolve` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DisputeResolutionInput {
    pub status: Option<String>,
    pub note: Option<String>,
}

/// A valid dispute resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisputeResolution {
    pub outcome: DisputeOutcome,
    /// Multi-line, 3-1000 characters (shown to both parties).
    pub note: String,
}

impl DisputeResolutionInput {
    pub fn validate(self) -> Result<DisputeResolution, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let outcome = match present(self.status.as_ref()) {
            Some("completed") => Some(DisputeOutcome::Completed),
            Some("cancelled") => Some(DisputeOutcome::Cancelled),
            _ => {
                errors.push("status", "Use completed or cancelled.");
                None
            }
        };
        let note = resolution_note(self.note.as_deref(), &mut errors);
        match (outcome, note) {
            (Some(outcome), Some(note)) if errors.is_empty() => {
                Ok(DisputeResolution { outcome, note })
            }
            _ => Err(errors),
        }
    }
}

// ---------------------------------------------------------------- accounts

/// `POST /admin/users/{id}/suspend {reason}`: single-line, 3-500 characters.
pub fn parse_suspend_reason(raw: Option<&str>) -> Result<String, ValidationErrors> {
    parse_text(raw, SUSPEND_REASON_MIN_LEN, SUSPEND_REASON_MAX_LEN, false).map_err(|message| {
        let mut errors = ValidationErrors::new();
        errors.push("reason", message);
        errors
    })
}

/// `POST /admin/users/{id}/sparks` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SparksAdjustmentInput {
    pub delta: Option<i64>,
    pub note: Option<String>,
}

/// A valid Spark adjustment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparksAdjustment {
    /// Non-zero, at most 1000 either way.
    pub delta: i32,
    /// Single-line, 3-200 characters (stored on the ledger row; the brand sees it).
    pub note: String,
}

impl SparksAdjustmentInput {
    pub fn validate(self) -> Result<SparksAdjustment, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let delta = match self.delta {
            None => {
                errors.push("delta", "Enter how many Sparks to add or remove.");
                None
            }
            Some(0) => {
                errors.push("delta", "Must not be zero.");
                None
            }
            Some(delta) if delta.unsigned_abs() > MAX_SPARKS_ADJUSTMENT.unsigned_abs() => {
                errors.push(
                    "delta",
                    format!(
                        "Must be between -{MAX_SPARKS_ADJUSTMENT} and {MAX_SPARKS_ADJUSTMENT}."
                    ),
                );
                None
            }
            Some(delta) => i32::try_from(delta).ok(),
        };
        let note = parse_text(
            self.note.as_deref(),
            SPARKS_NOTE_MIN_LEN,
            SPARKS_NOTE_MAX_LEN,
            false,
        )
        .map_err(|message| errors.push("note", message))
        .ok();
        match (delta, note) {
            (Some(delta), Some(note)) if errors.is_empty() => Ok(SparksAdjustment { delta, note }),
            _ => Err(errors),
        }
    }
}

// ---------------------------------------------------------------- list filters

/// `GET /admin/users` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminUserSearch {
    pub q: Option<String>,
    pub role: Option<String>,
    pub status: Option<String>,
    pub verified: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
}

/// Valid user list filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminUserFilter {
    /// Part of the email, brand name, Instagram username or creator name.
    pub q: Option<String>,
    pub role: Option<Role>,
    pub status: Option<AccountStatus>,
    /// Brands with (`true`) or without (`false`) the verified badge; implies brands.
    pub verified: Option<bool>,
    pub page: PageRequest,
}

impl AdminUserSearch {
    pub fn validate(self) -> Result<AdminUserFilter, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let q = self
            .q
            .as_deref()
            .map(parse_query)
            .transpose()
            .map_err(|message| errors.push("q", message))
            .ok()
            .flatten()
            .flatten();
        let role = match present(self.role.as_ref()) {
            None => None,
            Some(raw) => raw.parse::<Role>().ok().or_else(|| {
                errors.push("role", "Use creator, brand or admin.");
                None
            }),
        };
        let status = match present(self.status.as_ref()) {
            None => None,
            Some(raw) => raw.parse::<AccountStatus>().ok().or_else(|| {
                errors.push("status", "Use active or suspended.");
                None
            }),
        };
        let verified = match present(self.verified.as_ref()) {
            None => None,
            Some("true" | "1") => Some(true),
            Some("false" | "0") => Some(false),
            Some(_) => {
                errors.push("verified", "Use true or false.");
                None
            }
        };
        if verified.is_some() && role.is_some_and(|role| role != Role::Brand) {
            errors.push("verified", "Only brands have the verified badge.");
        }
        let page = PageRequest::parse(self.page.as_deref(), self.per_page.as_deref())
            .map_err(|page_errors| errors.merge(page_errors))
            .unwrap_or_default();
        if errors.is_empty() {
            Ok(AdminUserFilter {
                q,
                role: if verified.is_some() {
                    Some(Role::Brand)
                } else {
                    role
                },
                status,
                verified,
                page,
            })
        } else {
            Err(errors)
        }
    }
}

/// Search text for admin lists (`q`): trimmed, collapsed, at most 100 characters;
/// blank is no search.
pub fn parse_search(raw: Option<&str>) -> Result<Option<String>, String> {
    raw.map(parse_query).transpose().map(Option::flatten)
}

/// An audit action filter: lowercase letters, digits, `_` and `.` (like the stored
/// actions), at most 80 characters; blank is no filter.
pub fn parse_audit_action(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let valid = raw.len() <= 80
        && raw.starts_with(|c: char| c.is_ascii_lowercase())
        && raw
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
    if valid {
        Ok(Some(raw.trim_end_matches('.').to_owned()))
    } else {
        Err("Use an action like report.create, or a prefix like report.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unnecessary_wraps, reason = "reads well in struct literals")]
    fn some(value: &str) -> Option<String> {
        Some(value.to_owned())
    }

    #[test]
    fn report_bodies() {
        let fields = ReportInput {
            reason: some("non_payment"),
            details: some("  Paid nothing   for the reel.\r\n\r\n\r\nIt has been a month. "),
        }
        .validate(ValidationErrors::new())
        .unwrap();
        assert_eq!(fields.reason, ReportReason::NonPayment);
        assert_eq!(
            fields.details,
            "Paid nothing for the reel.\n\nIt has been a month."
        );

        let errors = ReportInput::default()
            .validate(ValidationErrors::new())
            .unwrap_err();
        assert_eq!(errors.message_for("reason"), Some("Choose a reason."));
        assert_eq!(
            errors.message_for("details"),
            Some("This field is required.")
        );

        let errors = ReportInput {
            reason: some("rude"),
            details: some("too short"),
        }
        .validate(ValidationErrors::new())
        .unwrap_err();
        assert!(errors.message_for("reason").is_some());
        assert_eq!(
            errors.message_for("details"),
            Some("Must be at least 10 characters.")
        );
        let errors = ReportInput {
            reason: some("spam"),
            details: Some("x".repeat(2001)),
        }
        .validate(ValidationErrors::new())
        .unwrap_err();
        assert_eq!(
            errors.message_for("details"),
            Some("Must be at most 2000 characters.")
        );
        let errors = ReportInput {
            reason: some("spam"),
            details: some("Sends links\u{7} to everyone"),
        }
        .validate(ValidationErrors::new())
        .unwrap_err();
        assert_eq!(errors.message_for("details"), Some(CONTROL_CHARS_MESSAGE));

        // Errors found by the caller are kept.
        let mut id_errors = ValidationErrors::new();
        id_errors.push("target_user_id", "Not a valid id.");
        let errors = ReportInput {
            reason: some("spam"),
            details: some("Sends the same DM to everyone"),
        }
        .validate(id_errors)
        .unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors.message_for("target_user_id").is_some());
    }

    #[test]
    fn report_reasons_and_statuses_round_trip() {
        for reason in ReportReason::ALL {
            assert_eq!(ReportReason::parse(reason.as_str()), Some(reason));
        }
        for status in ReportStatus::ALL {
            assert_eq!(ReportStatus::parse(status.as_str()), Some(status));
        }
        assert_eq!(ReportReason::parse("Spam"), None);
    }

    #[test]
    fn resolutions() {
        let resolved = ReportResolutionInput {
            status: some("dismissed"),
            note: some(" No proof in the chat. "),
        }
        .validate()
        .unwrap();
        assert_eq!(resolved.outcome, ReportOutcome::Dismissed);
        assert_eq!(resolved.outcome.status(), ReportStatus::Dismissed);
        assert_eq!(resolved.note, "No proof in the chat.");
        let errors = ReportResolutionInput {
            status: some("open"),
            note: some("ok"),
        }
        .validate()
        .unwrap_err();
        assert!(errors.message_for("status").is_some());
        assert_eq!(
            errors.message_for("note"),
            Some("Must be at least 3 characters.")
        );

        let dispute = DisputeResolutionInput {
            status: some("cancelled"),
            note: some("The reel was deleted.\nRefund the product."),
        }
        .validate()
        .unwrap();
        assert_eq!(dispute.outcome.action(), DealAction::ResolveCancelled);
        assert_eq!(dispute.note, "The reel was deleted.\nRefund the product.");
        assert_eq!(
            DisputeOutcome::Completed.action(),
            DealAction::ResolveCompleted
        );
        let errors = DisputeResolutionInput {
            status: some("disputed"),
            note: Some("x".repeat(1001)),
        }
        .validate()
        .unwrap_err();
        assert!(errors.message_for("status").is_some());
        assert!(errors.message_for("note").is_some());
    }

    #[test]
    fn suspend_reasons_are_single_line() {
        assert_eq!(
            parse_suspend_reason(Some("  Fake \n followers ")).unwrap(),
            "Fake followers"
        );
        assert!(parse_suspend_reason(Some("no")).is_err());
        assert!(parse_suspend_reason(None).is_err());
        assert!(parse_suspend_reason(Some(&"x".repeat(501))).is_err());
        assert!(parse_suspend_reason(Some("bad\u{0}reason")).is_err());
    }

    #[test]
    fn spark_adjustments() {
        let ok = SparksAdjustmentInput {
            delta: Some(-5),
            note: some("Refund for a bug"),
        }
        .validate()
        .unwrap();
        assert_eq!(ok.delta, -5);
        assert_eq!(ok.note, "Refund for a bug");
        for delta in [None, Some(0), Some(1001), Some(-1001), Some(i64::MIN)] {
            let errors = SparksAdjustmentInput {
                delta,
                note: some("Goodwill"),
            }
            .validate()
            .unwrap_err();
            assert!(errors.message_for("delta").is_some(), "{delta:?}");
        }
        assert!(
            SparksAdjustmentInput {
                delta: Some(1000),
                note: some("Big launch"),
            }
            .validate()
            .is_ok()
        );
        let errors = SparksAdjustmentInput {
            delta: Some(1),
            note: Some("x".repeat(201)),
        }
        .validate()
        .unwrap_err();
        assert!(errors.message_for("note").is_some());
    }

    #[test]
    fn user_filters() {
        let filter = AdminUserSearch {
            q: some(" @Noor "),
            role: some("brand"),
            status: some("suspended"),
            ..AdminUserSearch::default()
        }
        .validate()
        .unwrap();
        assert_eq!(filter.q.as_deref(), Some("Noor"));
        assert_eq!(filter.role, Some(Role::Brand));
        assert_eq!(filter.status, Some(AccountStatus::Suspended));
        assert_eq!(filter.verified, None);

        let unverified = AdminUserSearch {
            verified: some("false"),
            ..AdminUserSearch::default()
        }
        .validate()
        .unwrap();
        assert_eq!(unverified.role, Some(Role::Brand));
        assert_eq!(unverified.verified, Some(false));

        let errors = AdminUserSearch {
            role: some("owner"),
            status: some("deleted"),
            verified: some("yes"),
            page: some("0"),
            ..AdminUserSearch::default()
        }
        .validate()
        .unwrap_err();
        for field in ["role", "status", "verified", "page"] {
            assert!(errors.message_for(field).is_some(), "{field}");
        }
        let errors = AdminUserSearch {
            role: some("creator"),
            verified: some("true"),
            ..AdminUserSearch::default()
        }
        .validate()
        .unwrap_err();
        assert!(errors.message_for("verified").is_some());
    }

    #[test]
    fn audit_actions() {
        assert_eq!(parse_audit_action(None), Ok(None));
        assert_eq!(parse_audit_action(Some(" ")), Ok(None));
        assert_eq!(
            parse_audit_action(Some("report.create")),
            Ok(Some("report.create".to_owned()))
        );
        assert_eq!(
            parse_audit_action(Some("report.")),
            Ok(Some("report".to_owned()))
        );
        assert!(parse_audit_action(Some("Report")).is_err());
        assert!(parse_audit_action(Some("a b")).is_err());
        assert!(parse_audit_action(Some(&"a".repeat(81))).is_err());
        assert_eq!(parse_search(Some("  ")), Ok(None));
        assert!(parse_search(Some(&"x".repeat(101))).is_err());
    }
}
