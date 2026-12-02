//! The platform owner's people tools (owner console, C11): the people list filters,
//! messages the owner sends to a brand or creator, and the reason for an owner deletion.
//!
//! Every input type takes the raw request values and validates them all at once (422
//! with one error per field). Ids are parsed by the API layer.

use serde::{Deserialize, Serialize};

use crate::discovery::parse_query;
use crate::moderation::parse_text;
use crate::pagination::PageRequest;
use crate::role::Role;
use crate::validation::ValidationErrors;

pub const MESSAGE_SUBJECT_MIN_LEN: usize = 3;
pub const MESSAGE_SUBJECT_MAX_LEN: usize = 120;
pub const MESSAGE_BODY_MIN_LEN: usize = 10;
pub const MESSAGE_BODY_MAX_LEN: usize = 5000;
pub const DELETE_REASON_MIN_LEN: usize = 3;
pub const DELETE_REASON_MAX_LEN: usize = 500;

/// How serious an owner message is (`owner_messages.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(as = PlatformMessageKind))]
#[serde(rename_all = "snake_case")]
pub enum OwnerMessageKind {
    /// A friendly note.
    Info,
    /// Something must change.
    Warning,
    /// The last notice before a suspension.
    FinalWarning,
}

impl OwnerMessageKind {
    pub const ALL: [Self; 3] = [Self::Info, Self::Warning, Self::FinalWarning];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::FinalWarning => "final_warning",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// `POST /platform/users/{id}/messages` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OwnerMessageInput {
    pub kind: Option<String>,
    pub subject: Option<String>,
    pub body: Option<String>,
}

/// A valid owner message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnerMessage {
    pub kind: OwnerMessageKind,
    /// Single line, 3-120 characters.
    pub subject: String,
    /// Plain text, multi-line, 10-5000 characters.
    pub body: String,
}

impl OwnerMessageInput {
    pub fn validate(self) -> Result<OwnerMessage, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let kind = match self.kind.as_deref().map(str::trim) {
            None | Some("") => {
                errors.push("kind", "Choose info, warning or final_warning.");
                None
            }
            Some(raw) => OwnerMessageKind::parse(raw).or_else(|| {
                errors.push("kind", "Use info, warning or final_warning.");
                None
            }),
        };
        let subject = parse_text(
            self.subject.as_deref(),
            MESSAGE_SUBJECT_MIN_LEN,
            MESSAGE_SUBJECT_MAX_LEN,
            false,
        )
        .map_err(|message| errors.push("subject", message))
        .ok();
        let body = parse_text(
            self.body.as_deref(),
            MESSAGE_BODY_MIN_LEN,
            MESSAGE_BODY_MAX_LEN,
            true,
        )
        .map_err(|message| errors.push("body", message))
        .ok();
        match (kind, subject, body) {
            (Some(kind), Some(subject), Some(body)) if errors.is_empty() => Ok(OwnerMessage {
                kind,
                subject,
                body,
            }),
            _ => Err(errors),
        }
    }
}

/// `DELETE /platform/users/{id} {reason}`: single line, 3-500 characters (kept in the
/// audit log).
pub fn parse_delete_reason(raw: Option<&str>) -> Result<String, ValidationErrors> {
    parse_text(raw, DELETE_REASON_MIN_LEN, DELETE_REASON_MAX_LEN, false).map_err(|message| {
        let mut errors = ValidationErrors::new();
        errors.push("reason", message);
        errors
    })
}

/// Which accounts the people list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeopleStatus {
    Active,
    Suspended,
    /// Anonymized accounts (deleted by themselves or the owner).
    Deleted,
}

impl PeopleStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Deleted => "deleted",
        }
    }
}

/// The people list order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PeopleSort {
    /// Newest sign-ups first.
    #[default]
    Newest,
    /// Lowest average rating first (accounts without reviews last).
    Rating,
    /// Most open reports against them first (then most reports overall).
    Reports,
    /// Most recently active first.
    Active,
}

impl PeopleSort {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Rating => "rating",
            Self::Reports => "reports",
            Self::Active => "active",
        }
    }
}

/// `GET /platform/people` as received.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeopleSearch {
    pub q: Option<String>,
    pub role: Option<String>,
    pub status: Option<String>,
    pub verified: Option<String>,
    pub sort: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
}

/// Valid people list filters. Without a `status`, every live (not deleted) account.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeopleFilter {
    /// Part of the email, brand name, Instagram username or creator name.
    pub q: Option<String>,
    /// `Brand` or `Creator` (never admins: they have their own list).
    pub role: Option<Role>,
    pub status: Option<PeopleStatus>,
    /// Brands with (`true`) or without (`false`) the verified badge; implies brands.
    pub verified: Option<bool>,
    pub sort: PeopleSort,
    pub page: PageRequest,
}

fn present(raw: Option<&String>) -> Option<&str> {
    raw.map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

impl PeopleSearch {
    pub fn validate(self) -> Result<PeopleFilter, ValidationErrors> {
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
            Some("brand") => Some(Role::Brand),
            Some("creator") => Some(Role::Creator),
            Some(_) => {
                errors.push("role", "Use brand or creator.");
                None
            }
        };
        let status = match present(self.status.as_ref()) {
            None => None,
            Some("active") => Some(PeopleStatus::Active),
            Some("suspended") => Some(PeopleStatus::Suspended),
            Some("deleted") => Some(PeopleStatus::Deleted),
            Some(_) => {
                errors.push("status", "Use active, suspended or deleted.");
                None
            }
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
        if verified.is_some() && role == Some(Role::Creator) {
            errors.push("verified", "Only brands have the verified badge.");
        }
        let sort = match present(self.sort.as_ref()) {
            None | Some("newest") => PeopleSort::Newest,
            Some("rating") => PeopleSort::Rating,
            Some("reports") => PeopleSort::Reports,
            Some("active") => PeopleSort::Active,
            Some(_) => {
                errors.push("sort", "Use newest, rating, reports or active.");
                PeopleSort::Newest
            }
        };
        let page = PageRequest::parse(self.page.as_deref(), self.per_page.as_deref())
            .map_err(|page_errors| errors.merge(page_errors))
            .unwrap_or_default();
        if errors.is_empty() {
            Ok(PeopleFilter {
                q,
                role: if verified.is_some() {
                    Some(Role::Brand)
                } else {
                    role
                },
                status,
                verified,
                sort,
                page,
            })
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: &str, subject: &str, body: &str) -> OwnerMessageInput {
        OwnerMessageInput {
            kind: Some(kind.to_owned()),
            subject: Some(subject.to_owned()),
            body: Some(body.to_owned()),
        }
    }

    fn fields(errors: &ValidationErrors) -> Vec<String> {
        errors.iter().map(|e| e.field.clone()).collect()
    }

    #[test]
    fn a_valid_message_keeps_its_lines() {
        let valid = message(
            "final_warning",
            "  About   your   reviews ",
            "Hi,\r\n\r\n\r\nPlease   reply to brands.\nThanks",
        )
        .validate()
        .unwrap();
        assert_eq!(valid.kind, OwnerMessageKind::FinalWarning);
        assert_eq!(valid.subject, "About your reviews");
        assert_eq!(valid.body, "Hi,\n\nPlease reply to brands.\nThanks");
    }

    #[test]
    fn message_rules() {
        let errors = OwnerMessageInput::default().validate().unwrap_err();
        assert_eq!(fields(&errors), ["kind", "subject", "body"]);
        let errors = message("urgent", "Hi", "short").validate().unwrap_err();
        assert_eq!(fields(&errors), ["kind", "subject", "body"]);
        let errors = message("info", &"s".repeat(121), &"b".repeat(5001))
            .validate()
            .unwrap_err();
        assert_eq!(fields(&errors), ["subject", "body"]);
        let errors = message("info", "Bell \u{7}", "Ten chars \u{7} here")
            .validate()
            .unwrap_err();
        assert_eq!(fields(&errors), ["subject", "body"]);
        assert!(
            message("warning", "abc", &"b".repeat(5000))
                .validate()
                .is_ok()
        );
    }

    #[test]
    fn delete_reasons() {
        assert_eq!(
            parse_delete_reason(Some(" Fake  account ")).unwrap(),
            "Fake account"
        );
        assert!(parse_delete_reason(None).is_err());
        assert!(parse_delete_reason(Some("no")).is_err());
        assert!(parse_delete_reason(Some(&"x".repeat(501))).is_err());
    }

    #[test]
    fn people_filters() {
        let filter = PeopleSearch {
            q: Some(" @noor ".into()),
            verified: Some("true".into()),
            sort: Some("rating".into()),
            ..PeopleSearch::default()
        }
        .validate()
        .unwrap();
        assert_eq!(filter.q.as_deref(), Some("noor"));
        assert_eq!(filter.role, Some(Role::Brand));
        assert_eq!(filter.sort, PeopleSort::Rating);
        assert_eq!(filter.status, None);

        let errors = PeopleSearch {
            role: Some("admin".into()),
            status: Some("gone".into()),
            sort: Some("cheapest".into()),
            page: Some("0".into()),
            ..PeopleSearch::default()
        }
        .validate()
        .unwrap_err();
        assert_eq!(fields(&errors), ["role", "status", "sort", "page"]);

        let errors = PeopleSearch {
            role: Some("creator".into()),
            verified: Some("false".into()),
            ..PeopleSearch::default()
        }
        .validate()
        .unwrap_err();
        assert_eq!(fields(&errors), ["verified"]);
    }
}
