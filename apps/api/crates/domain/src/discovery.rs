//! Creator discovery (`GET /creators`, SPEC §9): filters, sort and paging, parsed from
//! the raw query string. `min_er` and `min_realness` are Brand Pass filters (§6).

use std::fmt;

use crate::creator::{parse_city, parse_niche};
use crate::pagination::{PageRequest, parse_bounded};
use crate::text::{CONTROL_CHARS_MESSAGE, has_control_chars, normalize_single_line};
use crate::validation::ValidationErrors;

/// Longest search text.
pub const QUERY_MAX_LEN: usize = 100;
/// Highest follower count a filter accepts.
pub const MAX_FOLLOWERS_FILTER: u32 = 1_000_000_000;
/// Added to the Real-ness sort key of creators with an active Creator Pass (§6). Not
/// added to the displayed score.
pub const CREATOR_PASS_BOOST: i32 = 10;

/// Result order. Ties are broken by user id, so paging is stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CreatorSort {
    /// Real-ness, highest first (Creator Pass holders get [`CREATOR_PASS_BOOST`]).
    #[default]
    Realness,
    /// Followers, most first.
    Followers,
    /// Engagement rate, highest first (`er`).
    Engagement,
    /// Most recently onboarded first.
    Newest,
}

impl CreatorSort {
    pub const ALL: [Self; 4] = [
        Self::Realness,
        Self::Followers,
        Self::Engagement,
        Self::Newest,
    ];

    /// The query value (also what the SQL `ORDER BY` switches on).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Realness => "realness",
            Self::Followers => "followers",
            Self::Engagement => "er",
            Self::Newest => "newest",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|sort| sort.as_str() == raw)
    }
}

impl fmt::Display for CreatorSort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Untrusted query values, exactly as received. Blank values count as missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CreatorSearch {
    pub niche: Option<String>,
    pub city: Option<String>,
    pub min_followers: Option<String>,
    pub max_followers: Option<String>,
    pub min_er: Option<String>,
    pub min_realness: Option<String>,
    pub paid_only: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
}

/// Validated discovery filters.
#[derive(Debug, Clone, PartialEq)]
pub struct CreatorFilter {
    pub niche: Option<String>,
    pub city: Option<String>,
    pub min_followers: Option<i32>,
    pub max_followers: Option<i32>,
    /// Minimum engagement rate in percent.
    pub min_er: Option<f64>,
    pub min_realness: Option<i16>,
    /// `true`: only paid-only creators; `false`: only creators open to barter.
    pub paid_only: Option<bool>,
    /// Trimmed, whitespace collapsed, without a leading `@`.
    pub q: Option<String>,
    pub sort: CreatorSort,
    pub page: PageRequest,
}

impl CreatorFilter {
    /// Whether a Brand Pass filter (`min_er`, `min_realness`) is used.
    pub fn uses_pass_filters(&self) -> bool {
        self.min_er.is_some() || self.min_realness.is_some()
    }
}

fn present(raw: Option<&String>) -> Option<&str> {
    raw.map(|value| value.trim())
        .filter(|value| !value.is_empty())
}

impl CreatorSearch {
    /// Validates every value, reporting all problems at once.
    pub fn validate(self) -> Result<CreatorFilter, ValidationErrors> {
        let mut errors = ValidationErrors::new();

        let niche = present(self.niche.as_ref())
            .map(parse_niche)
            .transpose()
            .map_err(|message| errors.push("niche", message))
            .ok()
            .flatten();
        let city = present(self.city.as_ref())
            .map(parse_city)
            .transpose()
            .map_err(|message| errors.push("city", message))
            .ok()
            .flatten();
        let min_followers = followers(&mut errors, "min_followers", self.min_followers.as_ref());
        let max_followers = followers(&mut errors, "max_followers", self.max_followers.as_ref());
        if let (Some(min), Some(max)) = (min_followers, max_followers)
            && min > max
        {
            errors.push("max_followers", "Must be at least min_followers.");
        }
        let min_er = present(self.min_er.as_ref())
            .map(parse_percentage)
            .transpose()
            .map_err(|message| errors.push("min_er", message))
            .ok()
            .flatten();
        let min_realness = parse_bounded(present(self.min_realness.as_ref()), 0, 100)
            .map_err(|message| errors.push("min_realness", message))
            .ok()
            .flatten()
            .and_then(|value| i16::try_from(value).ok());
        let paid_only = present(self.paid_only.as_ref())
            .map(parse_bool)
            .transpose()
            .map_err(|message| errors.push("paid_only", message))
            .ok()
            .flatten();
        let q = self
            .q
            .as_deref()
            .map(parse_query)
            .transpose()
            .map_err(|message| errors.push("q", message))
            .ok()
            .flatten()
            .flatten();
        let sort = match present(self.sort.as_ref()) {
            None => CreatorSort::default(),
            Some(raw) => CreatorSort::parse(raw).unwrap_or_else(|| {
                errors.push("sort", "Use realness, followers, er or newest.");
                CreatorSort::default()
            }),
        };
        let page = PageRequest::parse(self.page.as_deref(), self.per_page.as_deref())
            .map_err(|page_errors| errors.merge(page_errors))
            .unwrap_or_default();

        if errors.is_empty() {
            Ok(CreatorFilter {
                niche,
                city,
                min_followers,
                max_followers,
                min_er,
                min_realness,
                paid_only,
                q,
                sort,
                page,
            })
        } else {
            Err(errors)
        }
    }
}

fn followers(errors: &mut ValidationErrors, field: &str, raw: Option<&String>) -> Option<i32> {
    parse_bounded(present(raw), 0, MAX_FOLLOWERS_FILTER)
        .map_err(|message| errors.push(field, message))
        .ok()
        .flatten()
        .and_then(|value| i32::try_from(value).ok())
}

/// A percentage from 0 to 100 (decimals allowed).
fn parse_percentage(raw: &str) -> Result<f64, String> {
    let value: f64 = raw
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
        .ok_or_else(|| "Must be a number, like 3.5.".to_owned())?;
    if (0.0..=100.0).contains(&value) {
        Ok(value)
    } else {
        Err("Must be between 0 and 100.".to_owned())
    }
}

fn parse_bool(raw: &str) -> Result<bool, String> {
    match raw.to_ascii_lowercase().as_str() {
        "true" | "1" => Ok(true),
        "false" | "0" => Ok(false),
        _ => Err("Use true or false.".to_owned()),
    }
}

/// Search text: trimmed, collapsed, a leading `@` dropped; blank is no search.
pub(crate) fn parse_query(raw: &str) -> Result<Option<String>, String> {
    let Some(text) = normalize_single_line(raw) else {
        return Ok(None);
    };
    if has_control_chars(&text) {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    let text = text.strip_prefix('@').unwrap_or(&text).trim().to_owned();
    if text.chars().count() > QUERY_MAX_LEN {
        return Err(format!("Must be at most {QUERY_MAX_LEN} characters."));
    }
    Ok((!text.is_empty()).then_some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[expect(clippy::unnecessary_wraps, reason = "reads well in struct literals")]
    fn some(value: &str) -> Option<String> {
        Some(value.to_owned())
    }

    #[test]
    fn empty_search_uses_defaults() {
        let filter = CreatorSearch::default().validate().unwrap();
        assert_eq!(
            filter,
            CreatorFilter {
                niche: None,
                city: None,
                min_followers: None,
                max_followers: None,
                min_er: None,
                min_realness: None,
                paid_only: None,
                q: None,
                sort: CreatorSort::Realness,
                page: PageRequest::default(),
            }
        );
        assert!(!filter.uses_pass_filters());
        // Blank values (an empty form field) count as missing.
        let filter = CreatorSearch {
            niche: some(""),
            min_er: some(" "),
            sort: some(""),
            q: some("   "),
            ..CreatorSearch::default()
        }
        .validate()
        .unwrap();
        assert_eq!(filter.niche, None);
        assert_eq!(filter.q, None);
        assert!(!filter.uses_pass_filters());
    }

    #[test]
    fn parses_every_filter() {
        let filter = CreatorSearch {
            niche: some("Fashion"),
            city: some(" LAHORE "),
            min_followers: some("5000"),
            max_followers: some("20000"),
            min_er: some("3.5"),
            min_realness: some("70"),
            paid_only: some("TRUE"),
            q: some("  @Sana   Khan "),
            sort: some("er"),
            page: some("2"),
            per_page: some("10"),
        }
        .validate()
        .unwrap();
        assert_eq!(filter.niche.as_deref(), Some("fashion"));
        assert_eq!(filter.city.as_deref(), Some("lahore"));
        assert_eq!(filter.min_followers, Some(5000));
        assert_eq!(filter.max_followers, Some(20_000));
        assert_eq!(filter.min_er, Some(3.5));
        assert_eq!(filter.min_realness, Some(70));
        assert_eq!(filter.paid_only, Some(true));
        assert_eq!(filter.q.as_deref(), Some("Sana Khan"));
        assert_eq!(filter.sort, CreatorSort::Engagement);
        assert_eq!(
            filter.page,
            PageRequest {
                page: 2,
                per_page: 10
            }
        );
        assert!(filter.uses_pass_filters());
    }

    #[test]
    fn reports_every_invalid_value() {
        let errors = CreatorSearch {
            niche: some("crypto"),
            city: some("london"),
            min_followers: some("-5"),
            max_followers: some("lots"),
            min_er: some("101"),
            min_realness: some("150"),
            paid_only: some("maybe"),
            q: some(&"q".repeat(101)),
            sort: some("random"),
            page: some("0"),
            per_page: some("51"),
        }
        .validate()
        .unwrap_err();
        let mut fields: Vec<_> = errors.iter().map(|e| e.field.as_str()).collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "city",
                "max_followers",
                "min_er",
                "min_followers",
                "min_realness",
                "niche",
                "page",
                "paid_only",
                "per_page",
                "q",
                "sort"
            ]
        );
        assert_eq!(
            errors.message_for("sort"),
            Some("Use realness, followers, er or newest.")
        );
    }

    #[test]
    fn min_followers_must_not_exceed_max() {
        let errors = CreatorSearch {
            min_followers: some("20000"),
            max_followers: some("5000"),
            ..CreatorSearch::default()
        }
        .validate()
        .unwrap_err();
        assert_eq!(
            errors.message_for("max_followers"),
            Some("Must be at least min_followers.")
        );
        let equal = CreatorSearch {
            min_followers: some("5000"),
            max_followers: some("5000"),
            ..CreatorSearch::default()
        };
        assert!(equal.validate().is_ok());
    }

    #[test]
    fn value_rules() {
        assert_eq!(parse_percentage("0"), Ok(0.0));
        assert_eq!(parse_percentage("100"), Ok(100.0));
        assert!(parse_percentage("NaN").is_err());
        assert!(parse_percentage("inf").is_err());
        assert!(parse_percentage("-0.1").is_err());
        assert_eq!(parse_bool("0"), Ok(false));
        assert_eq!(
            parse_query("a\u{7}b"),
            Err(CONTROL_CHARS_MESSAGE.to_owned())
        );
        assert_eq!(parse_query("@"), Ok(None));
        assert_eq!(parse_query("50%_off"), Ok(Some("50%_off".to_owned())));
        assert_eq!(CreatorSort::parse(" Newest "), Some(CreatorSort::Newest));
        assert_eq!(CreatorSort::parse("engagement"), None);
        assert!(
            CreatorSort::ALL
                .iter()
                .all(|s| CreatorSort::parse(s.as_str()) == Some(*s))
        );
    }
}
