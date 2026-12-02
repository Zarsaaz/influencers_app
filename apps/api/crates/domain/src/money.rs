//! Money is always stored as an integer number of paisa (1 PKR = 100 paisa).
//!
//! Floating point never touches money: amounts are `i64` paisa end to end (Rust, Postgres
//! `bigint`, JSON integers) and only formatted as rupees for display.

use std::fmt;

use serde::{Deserialize, Serialize};

/// An amount of Pakistani rupees expressed in paisa.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Paisa(i64);

impl Paisa {
    pub const ZERO: Self = Self(0);
    pub const PER_RUPEE: i64 = 100;

    pub const fn new(paisa: i64) -> Self {
        Self(paisa)
    }

    /// Whole rupees to paisa; `None` on overflow.
    pub const fn from_rupees(rupees: i64) -> Option<Self> {
        match rupees.checked_mul(Self::PER_RUPEE) {
            Some(paisa) => Some(Self(paisa)),
            None => None,
        }
    }

    pub const fn as_i64(self) -> i64 {
        self.0
    }

    pub const fn is_negative(self) -> bool {
        self.0 < 0
    }

    #[must_use]
    pub const fn checked_add(self, other: Self) -> Option<Self> {
        match self.0.checked_add(other.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    #[must_use]
    pub const fn checked_sub(self, other: Self) -> Option<Self> {
        match self.0.checked_sub(other.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
}

/// Formats as `Rs 1,234` or `Rs 1,234.50`: thousands grouped, whole rupees without
/// decimals, two decimals only when there are paisa.
impl fmt::Display for Paisa {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let rupees = (abs / 100).to_string();
        let paisa = abs % 100;

        let mut grouped = String::with_capacity(rupees.len() + rupees.len() / 3);
        for (i, ch) in rupees.chars().enumerate() {
            if i > 0 && (rupees.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(ch);
        }
        if paisa == 0 {
            write!(f, "{sign}Rs {grouped}")
        } else {
            write!(f, "{sign}Rs {grouped}.{paisa:02}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rupees() {
        assert_eq!(Paisa::from_rupees(1_500), Some(Paisa::new(150_000)));
        assert_eq!(Paisa::from_rupees(i64::MAX), None);
    }

    #[test]
    fn checked_arithmetic() {
        let a = Paisa::new(250);
        assert_eq!(a.checked_add(Paisa::new(50)), Some(Paisa::new(300)));
        assert_eq!(a.checked_sub(Paisa::new(300)), Some(Paisa::new(-50)));
        assert_eq!(Paisa::new(i64::MAX).checked_add(Paisa::new(1)), None);
    }

    #[test]
    fn displays_as_rupees() {
        assert_eq!(Paisa::new(0).to_string(), "Rs 0");
        assert_eq!(Paisa::new(5).to_string(), "Rs 0.05");
        assert_eq!(Paisa::new(123_456).to_string(), "Rs 1,234.56");
        assert_eq!(Paisa::new(100_000_000).to_string(), "Rs 1,000,000");
        assert_eq!(Paisa::new(2_000_000).to_string(), "Rs 20,000");
        assert_eq!(Paisa::new(2_000_010).to_string(), "Rs 20,000.10");
        assert_eq!(Paisa::new(-100).to_string(), "-Rs 1");
        assert_eq!(Paisa::new(-99_950).to_string(), "-Rs 999.50");
        assert_eq!(
            Paisa::new(i64::MIN).to_string(),
            "-Rs 92,233,720,368,547,758.08"
        );
    }
}
