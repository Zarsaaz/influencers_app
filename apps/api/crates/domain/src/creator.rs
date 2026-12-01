//! Creator profile rules (SPEC §1, §3): editing the profile and when onboarding is done.

use crate::catalog;
use crate::money::Paisa;
use crate::patch::Patch;
use crate::text::{
    CONTROL_CHARS_MESSAGE, has_control_chars, normalize_multi_line, normalize_single_line,
};
use crate::validation::ValidationErrors;

pub const DISPLAY_NAME_MAX_LEN: usize = 60;
pub const BIO_MAX_LEN: usize = 1000;
/// Highest rate a creator may ask per deliverable: Rs 100,000.
pub const MAX_RATE: Paisa = Paisa::new(10_000_000);

/// The editable part of a creator profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatorProfileFields {
    pub display_name: String,
    pub niche: Option<String>,
    pub city: Option<String>,
    pub bio: Option<String>,
    pub rate_reel: Option<Paisa>,
    pub rate_story: Option<Paisa>,
    pub rate_post: Option<Paisa>,
    pub paid_only: bool,
}

impl CreatorProfileFields {
    /// Onboarding is done once niche + city are set and the creator either accepts
    /// barter (`paid_only = false`) or has at least one rate.
    pub fn is_complete(&self) -> bool {
        self.niche.is_some()
            && self.city.is_some()
            && (!self.paid_only
                || self.rate_reel.is_some()
                || self.rate_story.is_some()
                || self.rate_post.is_some())
    }
}

/// Untrusted `PATCH /me/creator-profile` input; `None` / [`Patch::Keep`] fields stay
/// unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreatorProfilePatch {
    pub display_name: Option<String>,
    pub niche: Patch<String>,
    pub city: Patch<String>,
    pub bio: Patch<String>,
    pub rate_reel_paisa: Patch<i64>,
    pub rate_story_paisa: Patch<i64>,
    pub rate_post_paisa: Patch<i64>,
    pub paid_only: Option<bool>,
}

impl CreatorProfilePatch {
    /// Validates the patch and applies it to `current`. `onboarded` says whether the
    /// creator already finished onboarding: then the result must stay complete.
    pub fn apply(
        self,
        current: &CreatorProfileFields,
        onboarded: bool,
    ) -> Result<CreatorProfileFields, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let mut next = current.clone();

        if let Some(raw) = self.display_name {
            match parse_display_name(&raw) {
                Ok(name) => next.display_name = name,
                Err(message) => errors.push("display_name", message),
            }
        }
        if let Some(raw) = self.niche.into_change() {
            match raw.as_deref().map(parse_niche) {
                Some(Ok(niche)) => next.niche = Some(niche),
                Some(Err(message)) => errors.push("niche", message),
                None => errors.push("niche", "Choose a niche."),
            }
        }
        if let Some(raw) = self.city.into_change() {
            match raw.as_deref().map(parse_city) {
                Some(Ok(city)) => next.city = Some(city),
                Some(Err(message)) => errors.push("city", message),
                None => errors.push("city", "Choose a city."),
            }
        }
        if let Some(raw) = self.bio.into_change() {
            match raw.as_deref().map(parse_bio).transpose() {
                Ok(bio) => next.bio = bio.flatten(),
                Err(message) => errors.push("bio", message),
            }
        }
        for (field, value, slot) in [
            ("rate_reel_paisa", self.rate_reel_paisa, &mut next.rate_reel),
            (
                "rate_story_paisa",
                self.rate_story_paisa,
                &mut next.rate_story,
            ),
            ("rate_post_paisa", self.rate_post_paisa, &mut next.rate_post),
        ] {
            if let Some(value) = value.into_change() {
                match value.map(parse_rate).transpose() {
                    Ok(rate) => *slot = rate,
                    Err(message) => errors.push(field, message),
                }
            }
        }
        if let Some(paid_only) = self.paid_only {
            next.paid_only = paid_only;
        }

        if errors.is_empty() && onboarded && !next.is_complete() {
            errors.push(
                "paid_only",
                "Add at least one rate, or also accept barter (product-only) offers.",
            );
        }
        if errors.is_empty() {
            Ok(next)
        } else {
            Err(errors)
        }
    }
}

/// Trimmed, whitespace collapsed, 1-60 characters, no control characters.
pub fn parse_display_name(raw: &str) -> Result<String, String> {
    let Some(name) = normalize_single_line(raw) else {
        return Err("Enter a display name.".to_owned());
    };
    if has_control_chars(&name) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    if name.chars().count() > DISPLAY_NAME_MAX_LEN {
        return Err(format!(
            "Must be at most {DISPLAY_NAME_MAX_LEN} characters."
        ));
    }
    Ok(name)
}

/// A display name for a new creator from their Instagram name, falling back to the
/// username. Always valid for [`parse_display_name`].
pub fn initial_display_name(instagram_name: Option<&str>, username: &str) -> String {
    let from = |raw: &str| {
        let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
        normalize_single_line(&cleaned)
            .map(|name| name.chars().take(DISPLAY_NAME_MAX_LEN).collect::<String>())
            .map(|name| name.trim_end().to_owned())
            .filter(|name| !name.is_empty())
    };
    instagram_name
        .and_then(from)
        .or_else(|| from(username))
        .unwrap_or_else(|| "Creator".to_owned())
}

/// A key from [`catalog::NICHES`] (case-insensitive).
pub fn parse_niche(raw: &str) -> Result<String, String> {
    let key = raw.trim().to_ascii_lowercase();
    if catalog::is_niche(&key) {
        Ok(key)
    } else {
        Err("Choose a niche from the list.".to_owned())
    }
}

/// A key from [`catalog::CITIES`] (case-insensitive).
pub fn parse_city(raw: &str) -> Result<String, String> {
    let key = raw.trim().to_ascii_lowercase();
    if catalog::is_city(&key) {
        Ok(key)
    } else {
        Err("Choose a city from the list.".to_owned())
    }
}

/// Multi-line: keeps line breaks, at most 1000 characters. Blank clears the bio.
pub fn parse_bio(raw: &str) -> Result<Option<String>, String> {
    let Some(bio) = normalize_multi_line(raw)? else {
        return Ok(None);
    };
    if bio.chars().count() > BIO_MAX_LEN {
        return Err(format!("Must be at most {BIO_MAX_LEN} characters."));
    }
    Ok(Some(bio))
}

/// A rate in integer paisa: more than 0, at most Rs 100,000.
pub fn parse_rate(paisa: i64) -> Result<Paisa, String> {
    let rate = Paisa::new(paisa);
    if rate <= Paisa::ZERO {
        Err("Enter an amount above zero.".to_owned())
    } else if rate > MAX_RATE {
        Err(format!("Must be at most {MAX_RATE}."))
    } else {
        Ok(rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh() -> CreatorProfileFields {
        CreatorProfileFields {
            display_name: "Sana".into(),
            niche: None,
            city: None,
            bio: None,
            rate_reel: None,
            rate_story: None,
            rate_post: None,
            paid_only: false,
        }
    }

    fn onboarded() -> CreatorProfileFields {
        CreatorProfileFields {
            niche: Some("fashion".into()),
            city: Some("lahore".into()),
            rate_reel: Some(Paisa::new(1_500_000)),
            paid_only: true,
            ..fresh()
        }
    }

    #[test]
    fn completeness_rule() {
        let mut fields = fresh();
        assert!(!fields.is_complete());
        fields.niche = Some("food".into());
        assert!(!fields.is_complete());
        fields.city = Some("karachi".into());
        assert!(fields.is_complete(), "barter is fine without rates");
        fields.paid_only = true;
        assert!(!fields.is_complete(), "paid-only needs a rate");
        fields.rate_story = Some(Paisa::new(500_000));
        assert!(fields.is_complete());
    }

    #[test]
    fn applies_a_full_patch_with_normalization() {
        let patch = CreatorProfilePatch {
            display_name: Some("  Sana   Khan ".into()),
            niche: Patch::Set(" Fashion ".into()),
            city: Patch::Set("LAHORE".into()),
            bio: Patch::Set("  Lahore based.\r\n\r\n\r\n  Modest   fashion  \n".into()),
            rate_reel_paisa: Patch::Set(1_500_000),
            rate_story_paisa: Patch::Set(500_000),
            rate_post_paisa: Patch::Clear,
            paid_only: Some(true),
        };
        let next = patch.apply(&fresh(), false).unwrap();
        assert_eq!(next.display_name, "Sana Khan");
        assert_eq!(next.niche.as_deref(), Some("fashion"));
        assert_eq!(next.city.as_deref(), Some("lahore"));
        assert_eq!(next.bio.as_deref(), Some("Lahore based.\n\nModest fashion"));
        assert_eq!(next.rate_reel, Some(Paisa::new(1_500_000)));
        assert_eq!(next.rate_post, None);
        assert!(next.paid_only);
        assert!(next.is_complete());
    }

    #[test]
    fn absent_fields_stay_unchanged() {
        let current = onboarded();
        let next = CreatorProfilePatch::default()
            .apply(&current, true)
            .unwrap();
        assert_eq!(next, current);
        let next = CreatorProfilePatch {
            bio: Patch::Set("Hi".into()),
            ..CreatorProfilePatch::default()
        }
        .apply(&current, true)
        .unwrap();
        assert_eq!(next.rate_reel, current.rate_reel);
        assert_eq!(next.bio.as_deref(), Some("Hi"));
    }

    #[test]
    fn reports_every_invalid_field() {
        let errors = CreatorProfilePatch {
            display_name: Some("   ".into()),
            niche: Patch::Set("crypto".into()),
            city: Patch::Clear,
            bio: Patch::Set("x".repeat(1001)),
            rate_reel_paisa: Patch::Set(0),
            rate_story_paisa: Patch::Set(10_000_001),
            rate_post_paisa: Patch::Set(-5),
            paid_only: None,
        }
        .apply(&fresh(), false)
        .unwrap_err();
        let mut fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "bio",
                "city",
                "display_name",
                "niche",
                "rate_post_paisa",
                "rate_reel_paisa",
                "rate_story_paisa"
            ]
        );
        assert_eq!(
            errors.message_for("rate_story_paisa"),
            Some("Must be at most Rs 100,000.00.")
        );
        assert_eq!(
            errors.message_for("niche"),
            Some("Choose a niche from the list.")
        );
        assert_eq!(errors.message_for("city"), Some("Choose a city."));
    }

    #[test]
    fn niche_and_city_cannot_be_cleared() {
        let errors = CreatorProfilePatch {
            niche: Patch::Clear,
            ..CreatorProfilePatch::default()
        }
        .apply(&onboarded(), true)
        .unwrap_err();
        assert_eq!(errors.message_for("niche"), Some("Choose a niche."));
    }

    #[test]
    fn onboarded_profiles_must_stay_complete() {
        // Clearing the only rate while paid-only.
        let errors = CreatorProfilePatch {
            rate_reel_paisa: Patch::Clear,
            ..CreatorProfilePatch::default()
        }
        .apply(&onboarded(), true)
        .unwrap_err();
        assert!(errors.message_for("paid_only").is_some());
        // ...is fine together with accepting barter.
        let next = CreatorProfilePatch {
            rate_reel_paisa: Patch::Clear,
            paid_only: Some(false),
            ..CreatorProfilePatch::default()
        }
        .apply(&onboarded(), true)
        .unwrap();
        assert!(next.is_complete());
        // Not yet onboarded: an incomplete profile is allowed.
        let next = CreatorProfilePatch {
            paid_only: Some(true),
            ..CreatorProfilePatch::default()
        }
        .apply(&fresh(), false)
        .unwrap();
        assert!(!next.is_complete());
    }

    #[test]
    fn display_name_rules() {
        assert_eq!(parse_display_name(&"ک".repeat(60)), Ok("ک".repeat(60)));
        assert!(parse_display_name(&"a".repeat(61)).is_err());
        assert_eq!(
            parse_display_name("Sana\u{7}"),
            Err(CONTROL_CHARS_MESSAGE.to_owned())
        );
    }

    #[test]
    fn initial_display_name_falls_back_to_the_username() {
        assert_eq!(initial_display_name(Some(" Sana  K "), "sana.k"), "Sana K");
        assert_eq!(initial_display_name(Some("   "), "sana.k"), "sana.k");
        assert_eq!(initial_display_name(None, "sana.k"), "sana.k");
        assert_eq!(initial_display_name(Some("A\u{0}B"), "x"), "AB");
        let long = initial_display_name(Some(&"n".repeat(80)), "x");
        assert_eq!(long.chars().count(), 60);
        assert!(parse_display_name(&long).is_ok());
        assert_eq!(initial_display_name(None, ""), "Creator");
    }

    #[test]
    fn bio_rules() {
        assert_eq!(parse_bio("   \n  "), Ok(None));
        assert_eq!(parse_bio(&"b".repeat(1000)).unwrap().unwrap().len(), 1000);
        assert!(parse_bio(&"b".repeat(1001)).is_err());
        assert_eq!(parse_bio("a\u{0}b"), Err(CONTROL_CHARS_MESSAGE.to_owned()));
        assert_eq!(parse_bio("tab\there"), Ok(Some("tab here".to_owned())));
    }

    #[test]
    fn rate_rules() {
        assert_eq!(parse_rate(1), Ok(Paisa::new(1)));
        assert_eq!(parse_rate(10_000_000), Ok(MAX_RATE));
        assert!(parse_rate(10_000_001).is_err());
        assert!(parse_rate(0).is_err());
        assert!(parse_rate(-1).is_err());
    }
}
