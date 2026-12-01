//! Account roles on the marketplace.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// What kind of account a user has (SPEC §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// A micro-influencer who signs in with Instagram only.
    Creator,
    /// A brand that signs in with email + password and spends Sparks on deal offers.
    Brand,
    /// Staff, created by the `create-admin` CLI. No public signup.
    Admin,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Creator, Self::Brand, Self::Admin];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Creator => "creator",
            Self::Brand => "brand",
            Self::Admin => "admin",
        }
    }

    /// Whether this role signs in with email + password (creators use Instagram only).
    pub const fn uses_password(self) -> bool {
        matches!(self, Self::Brand | Self::Admin)
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown role `{0}`; expected one of: creator, brand, admin")]
pub struct UnknownRole(pub String);

impl FromStr for Role {
    type Err = UnknownRole;

    /// Parses the canonical lowercase representation (`creator` / `brand` / `admin`).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|role| role.as_str() == s)
            .ok_or_else(|| UnknownRole(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_str() {
        for role in Role::ALL {
            assert_eq!(role.as_str().parse::<Role>(), Ok(role));
        }
    }

    #[test]
    fn rejects_unknown_roles() {
        assert!("staff".parse::<Role>().is_err());
        assert!("Creator".parse::<Role>().is_err());
    }

    #[test]
    fn only_brands_and_admins_use_passwords() {
        assert!(!Role::Creator.uses_password());
        assert!(Role::Brand.uses_password());
        assert!(Role::Admin.uses_password());
    }
}
