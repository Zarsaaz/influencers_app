//! Shared text normalization rules for request strings (SPEC §0).

/// Trims and collapses internal whitespace runs into single spaces; blank input becomes `None`.
///
/// For single-line fields only. Multi-line fields (`brief`, `bio`, `body`) keep newlines.
pub fn normalize_single_line(raw: &str) -> Option<String> {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    (!collapsed.is_empty()).then_some(collapsed)
}

/// Whether `value` contains a control character (which request text never may).
pub fn has_control_chars(value: &str) -> bool {
    value.chars().any(char::is_control)
}

/// User-facing message for [`has_control_chars`] failures.
pub const CONTROL_CHARS_MESSAGE: &str = "Contains characters that aren't allowed.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_whitespace() {
        assert_eq!(
            normalize_single_line("  Chai \t  Co. \n"),
            Some("Chai Co.".to_owned())
        );
        assert_eq!(normalize_single_line(" \n\t "), None);
    }

    #[test]
    fn detects_control_characters() {
        assert!(has_control_chars("a\u{0}b"));
        assert!(has_control_chars("a\u{7}b"));
        assert!(!has_control_chars("Chai Co. ک"));
    }
}
