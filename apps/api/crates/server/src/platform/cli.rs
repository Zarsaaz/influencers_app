//! `server platform-admin-hash --email <e> --password <p>` (SPEC §17): prints the two
//! env lines that enable the owner console. Needs no database, Redis or config.
//!
//! The password hash is an argon2id PHC string, which contains `$`; it is printed in
//! single quotes so it pastes safely into a `.env` file (dotenv and Docker Compose
//! read single-quoted values literally, without `$` expansion). In a secret manager
//! that takes raw values, paste it without the quotes (quotes are tolerated too).

use std::fmt;

use argon2::PasswordHasher as _;
use domain::{Email, Password};

use crate::admin::parse_email_password;
use crate::config::platform_email_hash;

pub const PLATFORM_ADMIN_HASH_USAGE: &str =
    "usage: server platform-admin-hash --email <email> --password <password>";

/// The owner console password is longer than account passwords.
pub const OWNER_PASSWORD_MIN_LEN: usize = 14;

/// Parsed `platform-admin-hash` arguments.
#[derive(Clone, PartialEq, Eq)]
pub struct PlatformAdminHashArgs {
    pub email: String,
    pub password: String,
}

impl fmt::Debug for PlatformAdminHashArgs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformAdminHashArgs")
            .finish_non_exhaustive()
    }
}

impl PlatformAdminHashArgs {
    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, String> {
        let (email, password) = parse_email_password(args, PLATFORM_ADMIN_HASH_USAGE)?;
        Ok(Self { email, password })
    }
}

/// The two values that enable the console.
#[derive(Clone, PartialEq, Eq)]
pub struct PlatformAdminHashes {
    /// Hex SHA-256 of the normalized email.
    pub email_hash: String,
    /// argon2id PHC string.
    pub password_hash: String,
}

impl PlatformAdminHashes {
    /// `KEY=value` lines for a `.env` file (the PHC string single-quoted).
    pub fn env_lines(&self) -> String {
        format!(
            "PLATFORM_ADMIN_EMAIL_HASH={}\nPLATFORM_ADMIN_PASSWORD_HASH='{}'\n",
            self.email_hash, self.password_hash
        )
    }
}

impl fmt::Debug for PlatformAdminHashes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlatformAdminHashes")
            .field("email_hash", &self.email_hash)
            .finish_non_exhaustive()
    }
}

/// Validates the email and the password (at least [`OWNER_PASSWORD_MIN_LEN`]
/// characters, plus the account password rules) and hashes both.
pub fn hash(email: &str, password: &str) -> Result<PlatformAdminHashes, String> {
    let email = Email::parse(email).map_err(|e| format!("--email: {e}"))?;
    let password = Password::parse(password).map_err(|e| format!("--password: {e}"))?;
    if password.expose().chars().count() < OWNER_PASSWORD_MIN_LEN {
        return Err(format!(
            "--password: Use at least {OWNER_PASSWORD_MIN_LEN} characters."
        ));
    }
    let password_hash = argon2::Argon2::default()
        .hash_password(password.expose().as_bytes())
        .map_err(|e| format!("argon2 hashing failed: {e}"))?
        .to_string();
    Ok(PlatformAdminHashes {
        email_hash: hex::encode(platform_email_hash(email.as_str())),
        password_hash,
    })
}

#[cfg(test)]
mod tests {
    use argon2::PasswordVerifier as _;

    use super::*;

    #[test]
    fn hashes_verify() {
        let hashes = hash("  Owner@Gmail.com ", "Chai-Paratha-Owner-2026").unwrap();
        assert_eq!(
            hashes.email_hash,
            hex::encode(platform_email_hash("owner@gmail.com"))
        );
        let phc = argon2::PasswordHash::new(&hashes.password_hash).unwrap();
        assert_eq!(phc.algorithm.as_str(), "argon2id");
        assert!(
            argon2::Argon2::default()
                .verify_password(b"Chai-Paratha-Owner-2026", &phc)
                .is_ok()
        );
        let lines = hashes.env_lines();
        assert!(lines.starts_with(&format!(
            "PLATFORM_ADMIN_EMAIL_HASH={}\n",
            hashes.email_hash
        )));
        assert!(lines.contains(&format!(
            "PLATFORM_ADMIN_PASSWORD_HASH='{}'\n",
            hashes.password_hash
        )));
        assert!(!format!("{hashes:?}").contains("argon2"));
    }

    #[test]
    fn rejects_weak_input() {
        assert!(hash("not-an-email", "Chai-Paratha-Owner-2026").is_err());
        let err = hash("owner@gmail.com", "Chai-Para-26").unwrap_err();
        assert!(err.contains("at least 14"), "{err}");
        let err = hash("owner@gmail.com", "aaaaaaaaaaaaaaaa").unwrap_err();
        assert!(err.contains("too easy"), "{err}");
    }

    #[test]
    fn parses_flags() {
        let args = PlatformAdminHashArgs::parse(
            ["--email", "a@b.pk", "--password=x y"].map(str::to_owned),
        )
        .unwrap();
        assert_eq!(args.email, "a@b.pk");
        assert_eq!(args.password, "x y");
        assert!(!format!("{args:?}").contains("x y"));
        let err = PlatformAdminHashArgs::parse(["--email".to_owned()]).unwrap_err();
        assert!(err.contains("platform-admin-hash"), "{err}");
    }
}
