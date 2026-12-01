//! Brand profile rules (SPEC §3, §9 `PATCH /me/brand-profile`).

use url::Url;

use crate::account::parse_brand_name;
use crate::catalog;
use crate::creator::parse_city;
use crate::patch::Patch;
use crate::text::normalize_multi_line;
use crate::validation::ValidationErrors;

pub const WEBSITE_MAX_LEN: usize = 200;
pub const INSTAGRAM_HANDLE_MAX_LEN: usize = 30;
pub const ABOUT_MAX_LEN: usize = 1000;

const WEBSITE_INVALID: &str = "Enter a valid website address, like https://example.pk.";

/// The editable part of a brand profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandProfileFields {
    pub brand_name: String,
    pub website: Option<String>,
    /// Lowercase, without the leading `@`.
    pub instagram_handle: Option<String>,
    pub city: Option<String>,
    pub industry: Option<String>,
    pub about: Option<String>,
}

/// Untrusted `PATCH /me/brand-profile` input; [`Patch::Keep`] fields stay unchanged.
/// `null` (or a blank string) clears an optional field; `brand_name` can't be cleared.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrandProfilePatch {
    pub brand_name: Patch<String>,
    pub website: Patch<String>,
    pub instagram_handle: Patch<String>,
    pub city: Patch<String>,
    pub industry: Patch<String>,
    pub about: Patch<String>,
}

impl BrandProfilePatch {
    /// Validates the patch and applies it to `current`, reporting every problem at once.
    pub fn apply(
        self,
        current: &BrandProfileFields,
    ) -> Result<BrandProfileFields, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let mut next = current.clone();

        if let Some(raw) = self.brand_name.into_change() {
            match raw.as_deref().map(parse_brand_name) {
                Some(Ok(name)) => next.brand_name = name,
                Some(Err(message)) => errors.push("brand_name", message),
                None => errors.push("brand_name", "Brand name is required."),
            }
        }
        set_optional(
            &mut errors,
            "website",
            self.website,
            parse_website,
            &mut next.website,
        );
        set_optional(
            &mut errors,
            "instagram_handle",
            self.instagram_handle,
            parse_instagram_handle,
            &mut next.instagram_handle,
        );
        set_optional(
            &mut errors,
            "city",
            self.city,
            parse_optional_city,
            &mut next.city,
        );
        set_optional(
            &mut errors,
            "industry",
            self.industry,
            parse_industry,
            &mut next.industry,
        );
        set_optional(
            &mut errors,
            "about",
            self.about,
            parse_about,
            &mut next.about,
        );

        if errors.is_empty() {
            Ok(next)
        } else {
            Err(errors)
        }
    }
}

/// Applies one optional field: `null` or a blank value clears it.
fn set_optional(
    errors: &mut ValidationErrors,
    field: &str,
    patch: Patch<String>,
    parse: fn(&str) -> Result<Option<String>, String>,
    slot: &mut Option<String>,
) {
    if let Some(raw) = patch.into_change() {
        match raw.as_deref().map(parse).transpose() {
            Ok(value) => *slot = value.flatten(),
            Err(message) => errors.push(field, message),
        }
    }
}

/// An `http(s)` URL with a dotted host, at most 200 characters. A bare domain
/// (`chai.pk`) gets `https://`. Blank clears. Stored in canonical form, without a
/// lone trailing `/`.
pub fn parse_website(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(WEBSITE_INVALID.to_owned());
    }
    let candidate = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let url = Url::parse(&candidate).map_err(|_| WEBSITE_INVALID.to_owned())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Use an address that starts with http:// or https://.".to_owned());
    }
    let host_ok = url
        .host_str()
        .is_some_and(|host| host.contains('.') && !host.starts_with('.') && !host.ends_with('.'));
    if !host_ok || !url.username().is_empty() || url.password().is_some() {
        return Err(WEBSITE_INVALID.to_owned());
    }
    let mut website = url.as_str().to_owned();
    if url.path() == "/" && url.query().is_none() && url.fragment().is_none() {
        website.pop();
    }
    if website.chars().count() > WEBSITE_MAX_LEN {
        return Err(format!("Must be at most {WEBSITE_MAX_LEN} characters."));
    }
    Ok(Some(website))
}

/// An Instagram handle, `@` optional: 1-30 letters, digits, dots or underscores.
/// Stored lowercase without the `@`. Blank clears.
pub fn parse_instagram_handle(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let handle = trimmed.strip_prefix('@').unwrap_or(trimmed);
    let valid = (1..=INSTAGRAM_HANDLE_MAX_LEN).contains(&handle.len())
        && handle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_');
    if valid {
        Ok(Some(handle.to_ascii_lowercase()))
    } else {
        Err("Use 1-30 letters, numbers, dots or underscores, like @chai.co.".to_owned())
    }
}

/// A key from [`catalog::CITIES`] (case-insensitive). Blank clears.
pub fn parse_optional_city(raw: &str) -> Result<Option<String>, String> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    parse_city(raw).map(Some)
}

/// A key from [`catalog::INDUSTRIES`] (case-insensitive). Blank clears.
pub fn parse_industry(raw: &str) -> Result<Option<String>, String> {
    let key = raw.trim().to_ascii_lowercase();
    if key.is_empty() {
        return Ok(None);
    }
    if catalog::is_industry(&key) {
        Ok(Some(key))
    } else {
        Err("Choose an industry from the list.".to_owned())
    }
}

/// Multi-line: keeps line breaks, at most 1000 characters. Blank clears.
pub fn parse_about(raw: &str) -> Result<Option<String>, String> {
    let Some(about) = normalize_multi_line(raw)? else {
        return Ok(None);
    };
    if about.chars().count() > ABOUT_MAX_LEN {
        return Err(format!("Must be at most {ABOUT_MAX_LEN} characters."));
    }
    Ok(Some(about))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::CONTROL_CHARS_MESSAGE;

    fn current() -> BrandProfileFields {
        BrandProfileFields {
            brand_name: "Chai Co.".into(),
            website: None,
            instagram_handle: None,
            city: None,
            industry: None,
            about: None,
        }
    }

    #[test]
    fn applies_a_full_patch_with_normalization() {
        let next = BrandProfilePatch {
            brand_name: Patch::Set("  Noor   Threads ".into()),
            website: Patch::Set(" noorthreads.example ".into()),
            instagram_handle: Patch::Set("@Noor.Threads".into()),
            city: Patch::Set("LAHORE".into()),
            industry: Patch::Set(" Fashion ".into()),
            about: Patch::Set(" Lawn and pret.\r\n\r\n\r\nMade in Lahore. ".into()),
        }
        .apply(&current())
        .unwrap();
        assert_eq!(
            next,
            BrandProfileFields {
                brand_name: "Noor Threads".into(),
                website: Some("https://noorthreads.example".into()),
                instagram_handle: Some("noor.threads".into()),
                city: Some("lahore".into()),
                industry: Some("fashion".into()),
                about: Some("Lawn and pret.\n\nMade in Lahore.".into()),
            }
        );
    }

    #[test]
    fn absent_fields_stay_and_null_or_blank_clears() {
        let full = BrandProfilePatch {
            website: Patch::Set("https://chai.pk".into()),
            instagram_handle: Patch::Set("chai".into()),
            city: Patch::Set("karachi".into()),
            industry: Patch::Set("food_beverage".into()),
            about: Patch::Set("Tea.".into()),
            ..BrandProfilePatch::default()
        }
        .apply(&current())
        .unwrap();
        assert_eq!(BrandProfilePatch::default().apply(&full).unwrap(), full);
        let cleared = BrandProfilePatch {
            website: Patch::Clear,
            instagram_handle: Patch::Set("  ".into()),
            city: Patch::Clear,
            industry: Patch::Set(String::new()),
            about: Patch::Clear,
            ..BrandProfilePatch::default()
        }
        .apply(&full)
        .unwrap();
        assert_eq!(cleared, current());
    }

    #[test]
    fn reports_every_invalid_field() {
        let errors = BrandProfilePatch {
            brand_name: Patch::Clear,
            website: Patch::Set("ftp://chai.pk".into()),
            instagram_handle: Patch::Set("chai co".into()),
            city: Patch::Set("london".into()),
            industry: Patch::Set("crypto".into()),
            about: Patch::Set("x".repeat(1001)),
        }
        .apply(&current())
        .unwrap_err();
        let mut fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "about",
                "brand_name",
                "city",
                "industry",
                "instagram_handle",
                "website"
            ]
        );
        assert_eq!(
            errors.message_for("brand_name"),
            Some("Brand name is required.")
        );
        let errors = BrandProfilePatch {
            brand_name: Patch::Set("X".into()),
            ..BrandProfilePatch::default()
        }
        .apply(&current())
        .unwrap_err();
        assert_eq!(
            errors.message_for("brand_name"),
            Some("Must be at least 2 characters.")
        );
    }

    #[test]
    fn website_rules() {
        let ok = |raw: &str| parse_website(raw).unwrap().unwrap();
        assert_eq!(ok("https://chai.pk"), "https://chai.pk");
        assert_eq!(ok("https://chai.pk/"), "https://chai.pk");
        assert_eq!(ok("http://Chai.PK/shop?x=1"), "http://chai.pk/shop?x=1");
        assert_eq!(ok("chai.pk/about"), "https://chai.pk/about");
        assert_eq!(parse_website("   "), Ok(None));
        for bad in [
            "javascript:alert(1)",
            "ftp://chai.pk",
            "https://localhost",
            "https://user:pw@chai.pk",
            "https://chai .pk",
            "chai",
            "https://.pk",
            "https://chai.pk\u{7}",
        ] {
            assert!(parse_website(bad).is_err(), "{bad}");
        }
        let long = format!("https://chai.pk/{}", "a".repeat(184));
        assert_eq!(long.len(), 200);
        assert_eq!(parse_website(&long), Ok(Some(long.clone())));
        assert!(parse_website(&format!("{long}a")).is_err());
    }

    #[test]
    fn instagram_handle_rules() {
        assert_eq!(
            parse_instagram_handle("@Chai.Co_"),
            Ok(Some("chai.co_".into()))
        );
        assert_eq!(parse_instagram_handle("chai"), Ok(Some("chai".into())));
        assert_eq!(parse_instagram_handle(""), Ok(None));
        assert_eq!(
            parse_instagram_handle(&"a".repeat(30)),
            Ok(Some("a".repeat(30)))
        );
        for bad in ["@", "@@chai", "chai co", "chai!", "چائے", &"a".repeat(31)] {
            assert!(parse_instagram_handle(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn city_industry_and_about_rules() {
        assert_eq!(parse_optional_city(" Karachi "), Ok(Some("karachi".into())));
        assert_eq!(parse_optional_city(""), Ok(None));
        assert!(parse_optional_city("london").is_err());
        assert_eq!(
            parse_industry("HEALTH_FITNESS"),
            Ok(Some("health_fitness".into()))
        );
        assert_eq!(parse_industry(" "), Ok(None));
        assert!(parse_industry("crypto").is_err());
        assert_eq!(
            parse_about("a\u{0}b"),
            Err(CONTROL_CHARS_MESSAGE.to_owned())
        );
        assert_eq!(parse_about(&"b".repeat(1000)).unwrap().unwrap().len(), 1000);
        assert!(parse_about(&"b".repeat(1001)).is_err());
    }
}
