//! Account rules: brand signup, sign-in input, password changes, account status and
//! account deletion.

use std::fmt;
use std::str::FromStr;

use crate::email::Email;
use crate::password::Password;
use crate::role::Role;
use crate::text::{CONTROL_CHARS_MESSAGE, has_control_chars, normalize_single_line};
use crate::validation::ValidationErrors;

pub const BRAND_NAME_MIN_LEN: usize = 2;
pub const BRAND_NAME_MAX_LEN: usize = 80;

/// Whether an account may be used (SPEC §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountStatus {
    Active,
    /// Every request and sign-in returns 403 `account_suspended`; hidden from discovery.
    Suspended,
}

impl AccountStatus {
    pub const ALL: [Self; 2] = [Self::Active, Self::Suspended];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
        }
    }
}

impl fmt::Display for AccountStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for AccountStatus {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == s)
            .ok_or_else(|| format!("unknown account status `{s}`"))
    }
}

/// Untrusted brand signup input, exactly as submitted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrandSignup {
    pub email: String,
    pub password: String,
    pub brand_name: String,
}

/// A validated brand signup, safe to persist (after hashing the password).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBrand {
    pub email: Email,
    pub password: Password,
    /// Trimmed, inner whitespace collapsed, 2-80 characters.
    pub brand_name: String,
}

impl BrandSignup {
    /// Normalizes and validates the signup, returning every problem at once.
    pub fn validate(self) -> Result<NewBrand, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let email = Email::parse(&self.email)
            .map_err(|e| errors.push("email", e.to_string()))
            .ok();
        let password = Password::parse(&self.password)
            .map_err(|e| errors.push("password", e.to_string()))
            .ok();
        let brand_name = parse_brand_name(&self.brand_name)
            .map_err(|message| errors.push("brand_name", message))
            .ok();
        match (email, password, brand_name) {
            (Some(email), Some(password), Some(brand_name)) if errors.is_empty() => Ok(NewBrand {
                email,
                password,
                brand_name,
            }),
            _ => Err(errors),
        }
    }
}

/// Validates a brand name: trimmed, whitespace collapsed, 2-80 characters, no control characters.
pub fn parse_brand_name(raw: &str) -> Result<String, String> {
    let Some(name) = normalize_single_line(raw) else {
        return Err("Brand name is required.".to_owned());
    };
    if has_control_chars(&name) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    let len = name.chars().count();
    if len < BRAND_NAME_MIN_LEN {
        return Err(format!("Must be at least {BRAND_NAME_MIN_LEN} characters."));
    }
    if len > BRAND_NAME_MAX_LEN {
        return Err(format!("Must be at most {BRAND_NAME_MAX_LEN} characters."));
    }
    Ok(name)
}

/// Untrusted sign-in input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SignIn {
    pub email: String,
    pub password: String,
}

/// Sign-in input with the email normalized. Neither field is checked against the
/// signup rules: a wrong-but-well-formed attempt must look the same as any other
/// wrong attempt (401 `invalid_credentials`).
#[derive(Clone, PartialEq, Eq)]
pub struct SignInAttempt {
    /// Trimmed + lowercased (not necessarily a valid address).
    pub email: String,
    pub password: String,
}

impl fmt::Debug for SignInAttempt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignInAttempt").finish_non_exhaustive()
    }
}

impl SignIn {
    /// Only checks that both fields are present.
    pub fn validate(self) -> Result<SignInAttempt, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let email = Email::normalize(&self.email);
        if email.is_empty() {
            errors.push("email", "Email is required.");
        }
        if self.password.is_empty() {
            errors.push("password", "Password is required.");
        }
        if errors.is_empty() {
            Ok(SignInAttempt {
                email,
                password: self.password,
            })
        } else {
            Err(errors)
        }
    }
}

/// Untrusted `POST /me/password` input.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PasswordChange {
    pub current_password: String,
    pub new_password: String,
}

/// A password change with a valid new password. The current password still has to
/// be checked against the stored hash.
#[derive(Clone, PartialEq, Eq)]
pub struct ValidPasswordChange {
    pub current_password: String,
    pub new_password: Password,
}

impl fmt::Debug for ValidPasswordChange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidPasswordChange")
            .finish_non_exhaustive()
    }
}

impl PasswordChange {
    pub fn validate(self) -> Result<ValidPasswordChange, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if self.current_password.is_empty() {
            errors.push("current_password", "Enter your current password.");
        }
        let new_password = Password::parse(&self.new_password)
            .map_err(|e| errors.push("new_password", e.to_string()))
            .ok();
        if new_password.is_some() && self.new_password == self.current_password {
            errors.push(
                "new_password",
                "Choose a password that is different from your current one.",
            );
        }
        match new_password {
            Some(new_password) if errors.is_empty() => Ok(ValidPasswordChange {
                current_password: self.current_password,
                new_password,
            }),
            _ => Err(errors),
        }
    }
}

/// Validates a new password for `field` (reset, create-admin), as a field error list.
pub fn parse_new_password(field: &str, raw: &str) -> Result<Password, ValidationErrors> {
    Password::parse(raw).map_err(|e| {
        let mut errors = ValidationErrors::new();
        errors.push(field, e.to_string());
        errors
    })
}

/// Validates an email for `field` (forgot password, create-admin), as a field error list.
pub fn parse_email(field: &str, raw: &str) -> Result<Email, ValidationErrors> {
    Email::parse(raw).map_err(|e| {
        let mut errors = ValidationErrors::new();
        errors.push(field, e.to_string());
        errors
    })
}

/// What a creator types to confirm `DELETE /me` (they have no password to re-enter).
pub const DELETE_CONFIRMATION: &str = "DELETE";

/// Untrusted `DELETE /me` input: brands re-enter their password, creators type
/// [`DELETE_CONFIRMATION`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountDeletion {
    pub password: Option<String>,
    pub confirm: Option<String>,
}

/// A deletion request with the right kind of proof for the role. A password still has
/// to be checked against the stored hash.
#[derive(Clone, PartialEq, Eq)]
pub enum DeletionProof {
    /// Brands (and any role that signs in with a password).
    Password(String),
    /// Creators typed the confirmation word.
    Confirmed,
}

impl fmt::Debug for DeletionProof {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Password(_) => f.write_str("Password(<redacted>)"),
            Self::Confirmed => f.write_str("Confirmed"),
        }
    }
}

impl AccountDeletion {
    /// Brands need a non-empty `password` (never trimmed); creators need `confirm` to
    /// be exactly `DELETE` (surrounding spaces are ignored, case is not).
    pub fn validate(self, role: Role) -> Result<DeletionProof, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        if role.uses_password() {
            match self.password {
                Some(password) if !password.is_empty() => {
                    return Ok(DeletionProof::Password(password));
                }
                _ => errors.push("password", "Enter your password to delete your account."),
            }
        } else if self.confirm.as_deref().map(str::trim) == Some(DELETE_CONFIRMATION) {
            return Ok(DeletionProof::Confirmed);
        } else {
            errors.push(
                "confirm",
                format!(
                    "Type {DELETE_CONFIRMATION} to confirm that you want to delete your account."
                ),
            );
        }
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signup() -> BrandSignup {
        BrandSignup {
            email: "  Hello@Chai-Co.PK ".into(),
            password: "Chai-Paratha-2026".into(),
            brand_name: "  Chai   Co. ".into(),
        }
    }

    #[test]
    fn valid_signup_is_normalized() {
        let brand = signup().validate().unwrap();
        assert_eq!(brand.email.as_str(), "hello@chai-co.pk");
        assert_eq!(brand.brand_name, "Chai Co.");
        assert_eq!(brand.password.expose(), "Chai-Paratha-2026");
    }

    #[test]
    fn signup_reports_every_invalid_field() {
        let errors = BrandSignup {
            email: "nope".into(),
            password: "short".into(),
            brand_name: "X".into(),
        }
        .validate()
        .unwrap_err();
        let mut fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        fields.sort_unstable();
        assert_eq!(fields, ["brand_name", "email", "password"]);
        assert_eq!(
            errors.message_for("password"),
            Some("Use at least 10 characters.")
        );
        assert_eq!(
            errors.message_for("brand_name"),
            Some("Must be at least 2 characters.")
        );
    }

    #[test]
    fn signup_requires_every_field() {
        let errors = BrandSignup::default().validate().unwrap_err();
        assert_eq!(errors.message_for("email"), Some("Email is required."));
        assert_eq!(
            errors.message_for("password"),
            Some("Password is required.")
        );
        assert_eq!(
            errors.message_for("brand_name"),
            Some("Brand name is required.")
        );
    }

    #[test]
    fn signup_rejects_common_passwords() {
        let errors = BrandSignup {
            password: "Password123".into(),
            ..signup()
        }
        .validate()
        .unwrap_err();
        assert_eq!(errors.len(), 1);
        assert!(errors.message_for("password").unwrap().contains("guess"));
    }

    #[test]
    fn brand_name_rules() {
        assert_eq!(parse_brand_name(&"ک".repeat(80)), Ok("ک".repeat(80)));
        assert_eq!(
            parse_brand_name(&"b".repeat(81)),
            Err("Must be at most 80 characters.".to_owned())
        );
        assert_eq!(
            parse_brand_name("Chai\u{0}Co"),
            Err(CONTROL_CHARS_MESSAGE.to_owned())
        );
    }

    #[test]
    fn sign_in_only_requires_presence() {
        let attempt = SignIn {
            email: " Brand@Example.com ".into(),
            password: "x".into(),
        }
        .validate()
        .unwrap();
        assert_eq!(attempt.email, "brand@example.com");
        assert_eq!(attempt.password, "x");

        let errors = SignIn::default().validate().unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(!format!("{attempt:?}").contains('x'));
    }

    #[test]
    fn password_change_rules() {
        let ok = PasswordChange {
            current_password: "old one".into(),
            new_password: "Brand-New-Secret-1".into(),
        }
        .validate()
        .unwrap();
        assert_eq!(ok.new_password.expose(), "Brand-New-Secret-1");

        let errors = PasswordChange::default().validate().unwrap_err();
        assert!(errors.message_for("current_password").is_some());
        assert!(errors.message_for("new_password").is_some());

        let same = PasswordChange {
            current_password: "Brand-New-Secret-1".into(),
            new_password: "Brand-New-Secret-1".into(),
        }
        .validate()
        .unwrap_err();
        assert!(
            same.message_for("new_password")
                .unwrap()
                .contains("different")
        );
    }

    #[test]
    fn statuses_round_trip() {
        for status in AccountStatus::ALL {
            assert_eq!(status.as_str().parse(), Ok(status));
        }
        assert!("banned".parse::<AccountStatus>().is_err());
    }

    #[test]
    fn field_helpers_name_the_field() {
        let errors = parse_new_password("password", "short").unwrap_err();
        assert_eq!(
            errors.message_for("password"),
            Some("Use at least 10 characters.")
        );
        let errors = parse_email("email", "nope").unwrap_err();
        assert_eq!(
            errors.message_for("email"),
            Some("Enter a valid email address.")
        );
    }

    #[test]
    fn account_deletion_needs_the_password_or_the_confirmation_word() {
        let brand = |password: Option<&str>| {
            AccountDeletion {
                password: password.map(str::to_owned),
                confirm: Some("DELETE".into()),
            }
            .validate(Role::Brand)
        };
        assert_eq!(
            brand(Some(" pass word ")),
            Ok(DeletionProof::Password(" pass word ".into())),
            "never trimmed"
        );
        for missing in [None, Some("")] {
            let errors = brand(missing).unwrap_err();
            assert_eq!(errors.iter().next().unwrap().field, "password");
        }

        let creator = |confirm: Option<&str>| {
            AccountDeletion {
                password: Some("ignored".into()),
                confirm: confirm.map(str::to_owned),
            }
            .validate(Role::Creator)
        };
        assert_eq!(creator(Some("DELETE")), Ok(DeletionProof::Confirmed));
        assert_eq!(creator(Some("  DELETE ")), Ok(DeletionProof::Confirmed));
        for wrong in [None, Some(""), Some("delete"), Some("DELETE ME")] {
            let errors = creator(wrong).unwrap_err();
            assert_eq!(errors.iter().next().unwrap().field, "confirm");
        }
        assert_eq!(
            format!("{:?}", DeletionProof::Password("secret".into())),
            "Password(<redacted>)"
        );
    }
}
