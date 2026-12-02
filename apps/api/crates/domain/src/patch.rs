//! Partial updates (`PATCH`): a field can be left out, set to `null`, or given a value.

use serde::{Deserialize, Deserializer};

/// One field of a partial update. Use with `#[serde(default)]`, so a missing field is
/// [`Patch::Keep`] and an explicit `null` is [`Patch::Clear`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Patch<T> {
    /// Not sent: leave the field as it is.
    #[default]
    Keep,
    /// Sent as `null`.
    Clear,
    /// Sent with a value.
    Set(T),
}

impl<T> Patch<T> {
    /// `None` for [`Patch::Keep`], otherwise the new value (`None` = clear).
    pub fn into_change(self) -> Option<Option<T>> {
        match self {
            Self::Keep => None,
            Self::Clear => Some(None),
            Self::Set(value) => Some(Some(value)),
        }
    }

    /// Converts the value of [`Patch::Set`].
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Patch<U> {
        match self {
            Self::Keep => Patch::Keep,
            Self::Clear => Patch::Clear,
            Self::Set(value) => Patch::Set(f(value)),
        }
    }

    /// Whether the field was sent (as a value or `null`).
    pub const fn is_sent(&self) -> bool {
        !matches!(self, Self::Keep)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<T>::deserialize(deserializer)?.map_or(Self::Clear, Self::Set))
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Deserialize)]
    struct Body {
        #[serde(default)]
        a: Patch<i64>,
        #[serde(default)]
        b: Patch<i64>,
        #[serde(default)]
        c: Patch<i64>,
    }

    #[test]
    fn distinguishes_missing_null_and_value() {
        let body: Body = serde_json::from_str(r#"{"b": null, "c": 5}"#).unwrap();
        assert_eq!(body.a, Patch::Keep);
        assert_eq!(body.b, Patch::Clear);
        assert_eq!(body.c, Patch::Set(5));
        assert_eq!(body.c.into_change(), Some(Some(5)));
        assert!(serde_json::from_str::<Body>(r#"{"a": "x"}"#).is_err());
    }
}
