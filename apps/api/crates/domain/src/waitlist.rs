//! Waitlist sign-up rules: normalization, validation and the validated entry type.

use std::sync::LazyLock;

use regex::Regex;

use crate::email::Email;
use crate::role::Role;
use crate::validation::{self, ValidationErrors};

pub const INSTAGRAM_HANDLE_MAX_LEN: usize = 30;
pub const BRAND_NAME_MIN_LEN: usize = 2;
pub const BRAND_NAME_MAX_LEN: usize = 80;
pub const CITY_MAX_LEN: usize = 60;

static INSTAGRAM_HANDLE: LazyLock<Regex> = LazyLock::new(|| {
    #[allow(clippy::expect_used)]
    Regex::new(r"^[A-Za-z0-9._]{1,30}$").expect("static regex is valid")
});

/// Untrusted sign-up input, exactly as submitted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaitlistSignup {
    pub email: String,
    pub role: String,
    pub instagram_handle: Option<String>,
    pub brand_name: Option<String>,
    pub city: Option<String>,
}

/// A normalized, validated waitlist entry that is safe to persist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewWaitlistEntry {
    pub email: Email,
    pub role: Role,
    /// Lowercase handle without the leading `@`. Required for creators, optional for brands.
    pub instagram_handle: Option<String>,
    /// Required for brands, optional for creators.
    pub brand_name: Option<String>,
    pub city: Option<String>,
}

impl WaitlistSignup {
    /// Normalizes and validates the sign-up, returning every problem at once.
    ///
    /// Normalization rules:
    /// - email: trimmed and lowercased;
    /// - role: trimmed and lowercased;
    /// - `instagram_handle`: trimmed, one optional leading `@` stripped, lowercased
    ///   (Instagram usernames are case-insensitive);
    /// - `brand_name` / `city`: trimmed with inner whitespace runs collapsed;
    /// - blank optional values become `None`.
    pub fn validate(self) -> Result<NewWaitlistEntry, ValidationErrors> {
        let normalized = NormalizedSignup::from(self);
        validation::validate(&normalized)?;
        normalized.into_entry()
    }
}

#[derive(Debug, garde::Validate)]
struct NormalizedSignup {
    #[garde(custom(valid_email))]
    email: String,
    #[garde(custom(valid_role))]
    role: String,
    #[garde(
        custom(required_for_role(&self.role, Role::Creator, "Instagram handle is required for creators.")),
        inner(custom(valid_instagram_handle))
    )]
    instagram_handle: Option<String>,
    #[garde(
        custom(required_for_role(&self.role, Role::Brand, "Brand name is required for brands.")),
        inner(length(chars, min = BRAND_NAME_MIN_LEN, max = BRAND_NAME_MAX_LEN), custom(no_control_chars))
    )]
    brand_name: Option<String>,
    #[garde(inner(length(chars, max = CITY_MAX_LEN), custom(no_control_chars)))]
    city: Option<String>,
}

impl From<WaitlistSignup> for NormalizedSignup {
    fn from(input: WaitlistSignup) -> Self {
        Self {
            email: Email::normalize(&input.email),
            role: input.role.trim().to_lowercase(),
            instagram_handle: input
                .instagram_handle
                .as_deref()
                .map(normalize_instagram_handle)
                .filter(|h| !h.is_empty()),
            brand_name: input.brand_name.as_deref().and_then(normalize_text),
            city: input.city.as_deref().and_then(normalize_text),
        }
    }
}

impl NormalizedSignup {
    /// Converts already-validated fields into strong types. Re-parsing keeps this total
    /// without `unwrap`, and guards against the rules above drifting apart.
    fn into_entry(self) -> Result<NewWaitlistEntry, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let email = Email::parse(&self.email)
            .map_err(|e| errors.push("email", e.to_string()))
            .ok();
        let role = self
            .role
            .parse::<Role>()
            .map_err(|_| errors.push("role", ROLE_MESSAGE))
            .ok();
        match (email, role) {
            (Some(email), Some(role)) if errors.is_empty() => Ok(NewWaitlistEntry {
                email,
                role,
                instagram_handle: self.instagram_handle,
                brand_name: self.brand_name,
                city: self.city,
            }),
            _ => Err(errors),
        }
    }
}

const ROLE_MESSAGE: &str = "Choose either \"creator\" or \"brand\".";

/// Trims, strips one optional leading `@`, and lowercases an Instagram handle.
pub fn normalize_instagram_handle(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('@')
        .unwrap_or(trimmed)
        .trim()
        .to_lowercase()
}

/// Trims and collapses internal whitespace; blank input becomes `None`.
fn normalize_text(raw: &str) -> Option<String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then_some(collapsed)
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "garde custom rules receive the context by reference"
)]
fn valid_email(value: &str, (): &()) -> garde::Result {
    Email::parse(value)
        .map(drop)
        .map_err(|e| garde::Error::new(e.to_string()))
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "garde custom rules receive the context by reference"
)]
fn valid_role(value: &str, (): &()) -> garde::Result {
    if value.is_empty() {
        return Err(garde::Error::new("Role is required."));
    }
    value
        .parse::<Role>()
        .map(drop)
        .map_err(|_| garde::Error::new(ROLE_MESSAGE))
}

fn required_for_role<'a>(
    role: &'a str,
    required_for: Role,
    message: &'static str,
) -> impl FnOnce(&Option<String>, &()) -> garde::Result + 'a {
    move |value, ()| {
        if role == required_for.as_str() && value.is_none() {
            Err(garde::Error::new(message))
        } else {
            Ok(())
        }
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "garde custom rules receive the context by reference"
)]
fn valid_instagram_handle(value: &str, (): &()) -> garde::Result {
    if value.chars().count() > INSTAGRAM_HANDLE_MAX_LEN {
        return Err(garde::Error::new(format!(
            "Instagram handles are at most {INSTAGRAM_HANDLE_MAX_LEN} characters."
        )));
    }
    if INSTAGRAM_HANDLE.is_match(value) {
        Ok(())
    } else {
        Err(garde::Error::new(
            "Use only letters, numbers, periods and underscores.",
        ))
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "garde custom rules receive the context by reference"
)]
fn no_control_chars(value: &str, (): &()) -> garde::Result {
    if value.chars().any(char::is_control) {
        Err(garde::Error::new(
            "Contains characters that aren't allowed.",
        ))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creator() -> WaitlistSignup {
        WaitlistSignup {
            email: "Sana@Example.com".into(),
            role: "creator".into(),
            instagram_handle: Some("@Sana.Styles_".into()),
            brand_name: None,
            city: Some("  Lahore ".into()),
        }
    }

    fn brand() -> WaitlistSignup {
        WaitlistSignup {
            email: "hello@chai-co.pk".into(),
            role: "brand".into(),
            instagram_handle: None,
            brand_name: Some("  Chai   Co. ".into()),
            city: None,
        }
    }

    #[test]
    fn valid_creator_is_normalized() {
        let entry = creator().validate().unwrap();
        assert_eq!(entry.email.as_str(), "sana@example.com");
        assert_eq!(entry.role, Role::Creator);
        assert_eq!(entry.instagram_handle.as_deref(), Some("sana.styles_"));
        assert_eq!(entry.city.as_deref(), Some("Lahore"));
        assert_eq!(entry.brand_name, None);
    }

    #[test]
    fn valid_brand_is_normalized() {
        let entry = brand().validate().unwrap();
        assert_eq!(entry.role, Role::Brand);
        assert_eq!(entry.brand_name.as_deref(), Some("Chai Co."));
        assert_eq!(entry.instagram_handle, None);
    }

    #[test]
    fn brand_may_include_instagram_handle() {
        let entry = WaitlistSignup {
            instagram_handle: Some("chaico".into()),
            ..brand()
        }
        .validate()
        .unwrap();
        assert_eq!(entry.instagram_handle.as_deref(), Some("chaico"));
    }

    #[test]
    fn role_is_trimmed_and_case_insensitive() {
        let entry = WaitlistSignup {
            role: " Brand ".into(),
            ..brand()
        }
        .validate()
        .unwrap();
        assert_eq!(entry.role, Role::Brand);
    }

    #[test]
    fn creator_requires_instagram_handle() {
        for handle in [None, Some(String::new()), Some("  @ ".into())] {
            let errors = WaitlistSignup {
                instagram_handle: handle,
                ..creator()
            }
            .validate()
            .unwrap_err();
            assert_eq!(
                errors.message_for("instagram_handle"),
                Some("Instagram handle is required for creators.")
            );
            assert_eq!(errors.len(), 1);
        }
    }

    #[test]
    fn brand_requires_brand_name() {
        let errors = WaitlistSignup {
            brand_name: Some("   ".into()),
            ..brand()
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            errors.message_for("brand_name"),
            Some("Brand name is required for brands.")
        );
    }

    #[test]
    fn instagram_handle_format() {
        for ok in ["a", "ali_khan", "ali.khan.99", &"x".repeat(30), "@Ali"] {
            assert!(
                WaitlistSignup {
                    instagram_handle: Some(ok.into()),
                    ..creator()
                }
                .validate()
                .is_ok(),
                "{ok}"
            );
        }
        for bad in [
            "ali khan",
            "ali-khan",
            "@@ali",
            "علی",
            &"x".repeat(31),
            "ali!",
        ] {
            let errors = WaitlistSignup {
                instagram_handle: Some(bad.into()),
                ..creator()
            }
            .validate()
            .unwrap_err();
            assert!(errors.message_for("instagram_handle").is_some(), "{bad}");
        }
    }

    #[test]
    fn brand_name_length_is_counted_in_characters() {
        let too_short = WaitlistSignup {
            brand_name: Some("X".into()),
            ..brand()
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            too_short.message_for("brand_name"),
            Some("Must be at least 2 characters.")
        );

        let too_long = WaitlistSignup {
            brand_name: Some("b".repeat(81)),
            ..brand()
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            too_long.message_for("brand_name"),
            Some("Must be at most 80 characters.")
        );

        // 80 multi-byte characters are fine.
        assert!(
            WaitlistSignup {
                brand_name: Some("ک".repeat(80)),
                ..brand()
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn city_is_optional_but_bounded() {
        assert!(
            WaitlistSignup {
                city: None,
                ..creator()
            }
            .validate()
            .is_ok()
        );
        let errors = WaitlistSignup {
            city: Some("c".repeat(61)),
            ..creator()
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            errors.message_for("city"),
            Some("Must be at most 60 characters.")
        );
    }

    #[test]
    fn control_characters_are_rejected() {
        let errors = WaitlistSignup {
            brand_name: Some("Chai\u{0}Co".into()),
            ..brand()
        }
        .validate()
        .unwrap_err();
        assert!(errors.message_for("brand_name").is_some());
    }

    #[test]
    fn reports_every_invalid_field_at_once() {
        let errors = WaitlistSignup {
            email: "nope".into(),
            role: "admin".into(),
            instagram_handle: Some("bad handle".into()),
            brand_name: Some("x".into()),
            city: Some("c".repeat(61)),
        }
        .validate()
        .unwrap_err();
        let mut fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            ["brand_name", "city", "email", "instagram_handle", "role"]
        );
        assert_eq!(errors.message_for("role"), Some(ROLE_MESSAGE));
    }

    #[test]
    fn missing_email_and_role_are_required() {
        let errors = WaitlistSignup::default().validate().unwrap_err();
        assert_eq!(errors.message_for("email"), Some("Email is required."));
        assert_eq!(errors.message_for("role"), Some("Role is required."));
    }

    #[test]
    fn normalizes_instagram_handles() {
        assert_eq!(normalize_instagram_handle("  @Ali.Khan "), "ali.khan");
        assert_eq!(normalize_instagram_handle("@@ali"), "@ali");
        assert_eq!(normalize_instagram_handle("ali"), "ali");
    }
}
