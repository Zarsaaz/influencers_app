//! Field-level validation errors shared by every use case.
//!
//! Rules are declared with [`garde`]; [`validate`] runs them with this crate's
//! user-facing messages and converts the report into [`ValidationErrors`].

use std::borrow::Cow;
use std::fmt::Display;

use garde::i18n::{I18n, InvalidCreditCard, InvalidEmail, InvalidPhoneNumber, InvalidUrl, IpKind};
use serde::Serialize;

/// One invalid input field and a human-readable explanation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// Name of the offending field as it appears in the request payload.
    pub field: String,
    pub message: String,
}

/// A non-empty list of field errors.
#[derive(Debug, Clone, Default, PartialEq, Eq, thiserror::Error)]
#[error("validation failed for {} field(s)", .0.len())]
pub struct ValidationErrors(Vec<FieldError>);

impl ValidationErrors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.0.push(FieldError {
            field: field.into(),
            message: message.into(),
        });
    }

    /// Appends every error from `other`.
    pub fn merge(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &FieldError> {
        self.0.iter()
    }

    /// The first message reported for `field`, if any.
    pub fn message_for(&self, field: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|e| e.field == field)
            .map(|e| e.message.as_str())
    }

    pub fn into_vec(self) -> Vec<FieldError> {
        self.0
    }
}

impl From<garde::Report> for ValidationErrors {
    fn from(report: garde::Report) -> Self {
        Self(
            report
                .into_inner()
                .into_iter()
                .map(|(path, error)| FieldError {
                    field: path.to_string(),
                    message: error.message().to_owned(),
                })
                .collect(),
        )
    }
}

/// Validates `value` using this crate's user-facing error messages.
pub fn validate<T>(value: &T) -> Result<(), ValidationErrors>
where
    T: garde::Validate,
    T::Context: Default,
{
    garde::with_i18n(Messages, || value.validate()).map_err(ValidationErrors::from)
}

/// Friendly, end-user facing messages for garde's built-in rules.
struct Messages;

impl I18n for Messages {
    fn length_lower_than(&self, min: usize) -> Cow<'static, str> {
        format!("Must be at least {min} characters.").into()
    }

    fn length_greater_than(&self, max: usize) -> Cow<'static, str> {
        format!("Must be at most {max} characters.").into()
    }

    fn range_lower_than(&self, min: &dyn Display) -> Cow<'static, str> {
        format!("Must be at least {min}.").into()
    }

    fn range_greater_than(&self, max: &dyn Display) -> Cow<'static, str> {
        format!("Must be at most {max}.").into()
    }

    fn credit_card_invalid(&self, _reason: InvalidCreditCard) -> Cow<'static, str> {
        "Enter a valid card number.".into()
    }

    fn pattern_no_match(&self, _pattern: &dyn Display) -> Cow<'static, str> {
        "Has an invalid format.".into()
    }

    fn contains_missing(&self, pattern: &dyn Display) -> Cow<'static, str> {
        format!("Must contain \"{pattern}\".").into()
    }

    fn url_invalid(&self, _reason: InvalidUrl) -> Cow<'static, str> {
        "Enter a valid URL.".into()
    }

    fn prefix_missing(&self, pattern: &dyn Display) -> Cow<'static, str> {
        format!("Must start with \"{pattern}\".").into()
    }

    fn suffix_missing(&self, pattern: &dyn Display) -> Cow<'static, str> {
        format!("Must end with \"{pattern}\".").into()
    }

    fn phone_number_invalid(&self, _reason: InvalidPhoneNumber) -> Cow<'static, str> {
        "Enter a valid phone number.".into()
    }

    fn ip_invalid(&self, _kind: IpKind) -> Cow<'static, str> {
        "Enter a valid IP address.".into()
    }

    fn matches_field_mismatch(&self, field: &dyn Display) -> Cow<'static, str> {
        format!("Must match {field}.").into()
    }

    fn email_invalid(&self, _reason: InvalidEmail) -> Cow<'static, str> {
        "Enter a valid email address.".into()
    }

    fn ascii_invalid(&self) -> Cow<'static, str> {
        "Must only contain ASCII characters.".into()
    }

    fn alphanumeric_invalid(&self) -> Cow<'static, str> {
        "Must only contain letters and numbers.".into()
    }

    fn required_not_set(&self) -> Cow<'static, str> {
        "This field is required.".into()
    }
}
