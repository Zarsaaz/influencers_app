//! Email token rules (SPEC §2): verify / reset links.
//!
//! A token is 32 random bytes sent to the user as unpadded base64url (43 characters);
//! only its SHA-256 hash is stored. Tokens are single use. Verification links last 24h
//! (they only confirm an address), reset links 1h (they grant account access).

use std::fmt;
use std::str::FromStr;

use time::{Duration, OffsetDateTime};

/// Random bytes per token (256 bits).
pub const TOKEN_BYTES: usize = 32;
/// Length of [`TOKEN_BYTES`] encoded as unpadded base64url.
pub const TOKEN_ENCODED_LEN: usize = 43;

/// Whether `raw` looks like a token we issued: 43 base64url characters.
///
/// Cheap pre-check so garbage never reaches the database or Redis.
pub fn is_well_formed(raw: &str) -> bool {
    raw.len() == TOKEN_ENCODED_LEN
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What an email token is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmailTokenPurpose {
    /// Confirms the email address (brands must verify before offers, buying, campaigns).
    Verify,
    /// Lets the owner choose a new password.
    Reset,
}

impl EmailTokenPurpose {
    pub const ALL: [Self; 2] = [Self::Verify, Self::Reset];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verify => "verify",
            Self::Reset => "reset",
        }
    }

    /// How long a freshly issued token stays valid.
    pub const fn ttl(self) -> Duration {
        match self {
            Self::Verify => Duration::hours(24),
            Self::Reset => Duration::hours(1),
        }
    }

    /// Expiry for a token issued at `now`.
    pub fn expires_at(self, now: OffsetDateTime) -> OffsetDateTime {
        now + self.ttl()
    }
}

impl fmt::Display for EmailTokenPurpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EmailTokenPurpose {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|purpose| purpose.as_str() == s)
            .ok_or_else(|| format!("unknown email token purpose `{s}`"))
    }
}

/// Why a stored token can't be used any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TokenRejection {
    #[error("the token was already used")]
    Used,
    #[error("the token has expired")]
    Expired,
}

/// Single use + expiry check for a stored token at time `now`.
pub fn check_usable(
    expires_at: OffsetDateTime,
    used_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Result<(), TokenRejection> {
    if used_at.is_some() {
        Err(TokenRejection::Used)
    } else if now >= expires_at {
        Err(TokenRejection::Expired)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    #[test]
    fn well_formed_tokens_are_43_base64url_chars() {
        assert!(is_well_formed(&"A".repeat(43)));
        assert!(is_well_formed(
            "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ0123-_Q"
        ));
        for bad in [
            String::new(),
            "A".repeat(42),
            "A".repeat(44),
            format!("{}=", "A".repeat(42)),
            format!("{}+", "A".repeat(42)),
            format!("{}/", "A".repeat(42)),
            format!("{} ", "A".repeat(42)),
            format!("{}ک", "A".repeat(41)),
        ] {
            assert!(!is_well_formed(&bad), "{bad:?}");
        }
    }

    #[test]
    fn verify_lasts_a_day_and_reset_an_hour() {
        let now = datetime!(2026-12-02 10:00 UTC);
        assert_eq!(
            EmailTokenPurpose::Verify.expires_at(now),
            datetime!(2026-12-03 10:00 UTC)
        );
        assert_eq!(
            EmailTokenPurpose::Reset.expires_at(now),
            datetime!(2026-12-02 11:00 UTC)
        );
    }

    #[test]
    fn purposes_round_trip() {
        for purpose in EmailTokenPurpose::ALL {
            assert_eq!(purpose.as_str().parse(), Ok(purpose));
        }
        assert!("login".parse::<EmailTokenPurpose>().is_err());
    }

    #[test]
    fn tokens_are_single_use_and_expire() {
        let now = datetime!(2026-12-02 10:00 UTC);
        let later = datetime!(2026-12-02 10:30 UTC);
        assert_eq!(check_usable(later, None, now), Ok(()));
        assert_eq!(
            check_usable(later, Some(now), now),
            Err(TokenRejection::Used)
        );
        assert_eq!(check_usable(now, None, now), Err(TokenRejection::Expired));
        assert_eq!(check_usable(now, None, later), Err(TokenRejection::Expired));
    }
}
