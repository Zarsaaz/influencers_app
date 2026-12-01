//! A validated, normalized email address.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Maximum length of an email address in octets (RFC 5321 path limit minus brackets).
pub const MAX_EMAIL_LEN: usize = 254;

/// A syntactically valid email address, normalized to trimmed lowercase.
///
/// Lowercasing the whole address (not just the domain) is a deliberate product decision:
/// virtually every real-world mailbox provider treats the local part case-insensitively,
/// and it lets us de-duplicate sign-ups reliably.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Email(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EmailError {
    #[error("Email is required.")]
    Empty,
    #[error("Email must be at most {MAX_EMAIL_LEN} characters.")]
    TooLong,
    #[error("Enter a valid email address.")]
    Invalid,
}

impl Email {
    /// Normalizes raw user input without validating it.
    pub fn normalize(raw: &str) -> String {
        raw.trim().to_lowercase()
    }

    /// Normalizes and validates an email address.
    pub fn parse(raw: &str) -> Result<Self, EmailError> {
        let email = Self::normalize(raw);
        if email.is_empty() {
            return Err(EmailError::Empty);
        }
        if email.len() > MAX_EMAIL_LEN {
            return Err(EmailError::TooLong);
        }
        garde::rules::email::parse_email(&email).map_err(|_| EmailError::Invalid)?;
        // HTML5 syntax allows dotless domains such as `user@localhost`; real sign-ups never
        // use them, so require at least one dot in a well-formed domain.
        let domain = email.rsplit_once('@').map_or("", |(_, domain)| domain);
        if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
            return Err(EmailError::Invalid);
        }
        Ok(Self(email))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }
}

impl fmt::Display for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Email {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for Email {
    type Err = EmailError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for Email {
    type Error = EmailError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Email> for String {
    fn from(email: Email) -> Self {
        email.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_case_and_whitespace() {
        let email = Email::parse("  Ayesha.Khan@Example.PK \n").unwrap();
        assert_eq!(email.as_str(), "ayesha.khan@example.pk");
    }

    #[test]
    fn accepts_plus_addressing_and_subdomains() {
        assert!(Email::parse("ali+brands@mail.example.com.pk").is_ok());
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(Email::parse("   "), Err(EmailError::Empty));
    }

    #[test]
    fn rejects_malformed_addresses() {
        for raw in [
            "not-an-email",
            "@example.com",
            "user@",
            "user@localhost",
            "user@.example.com",
            "user@example.com.",
            "a b@example.com",
            "user@exa mple.com",
        ] {
            assert_eq!(Email::parse(raw), Err(EmailError::Invalid), "{raw}");
        }
    }

    #[test]
    fn rejects_overlong_addresses() {
        let raw = format!("{}@example.com", "a".repeat(250));
        assert_eq!(Email::parse(&raw), Err(EmailError::TooLong));
    }

    #[test]
    fn try_from_string_validates() {
        let email = Email::try_from("X@Example.com".to_owned()).unwrap();
        assert_eq!(email.as_str(), "x@example.com");
        assert!(Email::try_from("nope".to_owned()).is_err());
    }
}
