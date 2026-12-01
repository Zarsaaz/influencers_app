//! `?page=1&per_page=20` (SPEC §0): 1-based pages, `per_page` at most 50.

use crate::validation::ValidationErrors;

pub const DEFAULT_PER_PAGE: u32 = 20;
pub const MAX_PER_PAGE: u32 = 50;
/// Deeper pages are refused (nobody pages this far; keeps `OFFSET` bounded).
pub const MAX_PAGE: u32 = 10_000;

/// A validated page request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    /// 1-based.
    pub page: u32,
    pub per_page: u32,
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            page: 1,
            per_page: DEFAULT_PER_PAGE,
        }
    }
}

impl PageRequest {
    /// Parses the raw query values; missing or blank values use the defaults.
    pub fn parse(page: Option<&str>, per_page: Option<&str>) -> Result<Self, ValidationErrors> {
        let mut errors = ValidationErrors::new();
        let page = parse_bounded(page, 1, MAX_PAGE)
            .map_err(|message| errors.push("page", message))
            .ok()
            .flatten()
            .unwrap_or(1);
        let per_page = parse_bounded(per_page, 1, MAX_PER_PAGE)
            .map_err(|message| errors.push("per_page", message))
            .ok()
            .flatten()
            .unwrap_or(DEFAULT_PER_PAGE);
        if errors.is_empty() {
            Ok(Self { page, per_page })
        } else {
            Err(errors)
        }
    }

    /// SQL `LIMIT`.
    pub fn limit(self) -> i64 {
        i64::from(self.per_page)
    }

    /// SQL `OFFSET`.
    pub fn offset(self) -> i64 {
        i64::from(self.page - 1) * i64::from(self.per_page)
    }
}

/// A whole number in `min..=max`; blank or missing is `None`.
pub fn parse_bounded(raw: Option<&str>, min: u32, max: u32) -> Result<Option<u32>, String> {
    let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };
    let value: u64 = raw
        .parse()
        .map_err(|_| "Must be a whole number.".to_owned())?;
    if value < u64::from(min) {
        Err(format!("Must be at least {min}."))
    } else if value > u64::from(max) {
        Err(format!("Must be at most {max}."))
    } else {
        Ok(u32::try_from(value).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_offsets() {
        assert_eq!(PageRequest::parse(None, None), Ok(PageRequest::default()));
        assert_eq!(
            PageRequest::parse(Some(""), Some(" ")),
            Ok(PageRequest::default())
        );
        let page = PageRequest::parse(Some("3"), Some("50")).unwrap();
        assert_eq!((page.limit(), page.offset()), (50, 100));
        assert_eq!(PageRequest::default().offset(), 0);
        let deepest = PageRequest::parse(Some("10000"), Some("50")).unwrap();
        assert_eq!(deepest.offset(), 499_950);
    }

    #[test]
    fn rejects_out_of_range_values() {
        let errors = PageRequest::parse(Some("0"), Some("51")).unwrap_err();
        assert_eq!(errors.message_for("page"), Some("Must be at least 1."));
        assert_eq!(errors.message_for("per_page"), Some("Must be at most 50."));
        let errors = PageRequest::parse(Some("-1"), Some("2.5")).unwrap_err();
        assert_eq!(errors.message_for("page"), Some("Must be a whole number."));
        assert_eq!(
            errors.message_for("per_page"),
            Some("Must be a whole number.")
        );
        assert!(PageRequest::parse(Some("10001"), None).is_err());
        assert!(PageRequest::parse(Some("99999999999999999999"), None).is_err());
    }
}
