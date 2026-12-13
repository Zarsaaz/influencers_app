//! Password rules (SPEC §2): 10-128 characters, no control characters, and not on the
//! embedded common-password list. Hashing (argon2id) lives in the server crate.

use std::collections::HashSet;
use std::fmt;
use std::sync::LazyLock;

pub const PASSWORD_MIN_LEN: usize = 10;
pub const PASSWORD_MAX_LEN: usize = 128;

static COMMON_PASSWORDS: LazyLock<HashSet<String>> = LazyLock::new(|| {
    include_str!("common_passwords.txt")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_lowercase)
        .collect()
});

/// A new password that passed every rule. Never trimmed: spaces are significant.
///
/// `Debug` is redacted so the value can't end up in logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PasswordError {
    #[error("Password is required.")]
    Empty,
    #[error("Use at least {PASSWORD_MIN_LEN} characters.")]
    TooShort,
    #[error("Use at most {PASSWORD_MAX_LEN} characters.")]
    TooLong,
    #[error("Password contains characters that aren't allowed.")]
    ControlChars,
    #[error("This password is too easy to guess. Choose a less common one.")]
    TooCommon,
}

impl Password {
    /// Validates a new password (signup, reset, change, `create-admin`).
    pub fn parse(raw: &str) -> Result<Self, PasswordError> {
        if raw.is_empty() {
            return Err(PasswordError::Empty);
        }
        let len = raw.chars().count();
        if len < PASSWORD_MIN_LEN {
            return Err(PasswordError::TooShort);
        }
        if len > PASSWORD_MAX_LEN {
            return Err(PasswordError::TooLong);
        }
        if crate::text::has_control_chars(raw) {
            return Err(PasswordError::ControlChars);
        }
        if is_common(raw) {
            return Err(PasswordError::TooCommon);
        }
        Ok(Self(raw.to_owned()))
    }

    /// The plain-text password, for hashing only.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(<redacted>)")
    }
}

/// Whether `raw` is on the common-password list (case-insensitively) or is a single
/// character repeated (`aaaaaaaaaa`, `1111111111`).
pub fn is_common(raw: &str) -> bool {
    let mut chars = raw.chars();
    let repeated = chars.next().is_some_and(|first| chars.all(|c| c == first));
    repeated || COMMON_PASSWORDS.contains(&raw.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_reasonable_passwords() {
        for ok in [
            "correct horse battery",
            "Chai-Paratha-2026",
            "چائے پراٹھا مزہ",
            &"x1".repeat(64),
        ] {
            let password = Password::parse(ok).unwrap();
            assert_eq!(password.expose(), ok);
        }
    }

    #[test]
    fn length_is_counted_in_characters() {
        assert_eq!(Password::parse(""), Err(PasswordError::Empty));
        assert_eq!(Password::parse("Abcdef12!"), Err(PasswordError::TooShort));
        assert!(Password::parse("Abcdef12!x").is_ok());
        // 9 multi-byte characters are still too short.
        assert_eq!(
            Password::parse(&"ک".repeat(9)),
            Err(PasswordError::TooShort)
        );
        assert!(Password::parse(&"ab".repeat(64)).is_ok());
        assert_eq!(
            Password::parse(&format!("{}c", "ab".repeat(64))),
            Err(PasswordError::TooLong)
        );
    }

    #[test]
    fn rejects_common_passwords_case_insensitively() {
        for common in [
            "password123",
            "PASSWORD123",
            "Pakistan786",
            "qwertyuiop",
            "1234567890",
            "Bismillah786",
            "DealPakki123",
            "CollabSeal123",
        ] {
            assert_eq!(
                Password::parse(common),
                Err(PasswordError::TooCommon),
                "{common}"
            );
        }
    }

    #[test]
    fn rejects_a_single_repeated_character() {
        assert_eq!(
            Password::parse("zzzzzzzzzzzz"),
            Err(PasswordError::TooCommon)
        );
        assert_eq!(Password::parse("          "), Err(PasswordError::TooCommon));
    }

    #[test]
    fn spaces_are_kept_but_control_characters_rejected() {
        assert_eq!(
            Password::parse("  padded pass  ").unwrap().expose(),
            "  padded pass  "
        );
        assert_eq!(
            Password::parse("line1\nline2xx"),
            Err(PasswordError::ControlChars)
        );
    }

    #[test]
    fn the_embedded_list_is_loaded() {
        assert!(COMMON_PASSWORDS.len() >= 200);
        assert!(!COMMON_PASSWORDS.iter().any(|p| p.starts_with('#')));
    }

    #[test]
    fn debug_output_is_redacted() {
        let password = Password::parse("super secret value").unwrap();
        assert_eq!(format!("{password:?}"), "Password(<redacted>)");
    }
}
