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

/// Normalizes a multi-line field (`bio`, `brief`, `body`): line endings become `\n`,
/// whitespace inside each line is collapsed, at most one blank line is kept between
/// paragraphs and the whole value is trimmed. Blank input becomes `None`.
///
/// Rejects control characters other than line breaks and tabs (tabs become spaces).
pub fn normalize_multi_line(raw: &str) -> Result<Option<String>, String> {
    if raw
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(CONTROL_CHARS_MESSAGE.to_owned());
    }
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(unified.len());
    let mut blank_run = 0_usize;
    for line in unified.split('\n') {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank_run += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank_run > 0 { "\n\n" } else { "\n" });
        }
        out.push_str(&line);
        blank_run = 0;
    }
    Ok((!out.is_empty()).then_some(out))
}

/// A SQL `LIKE`/`ILIKE` pattern matching values that contain `needle` literally:
/// `%`, `_` and the escape character `\` are escaped (use with `ESCAPE '\'`).
pub fn like_contains_pattern(needle: &str) -> String {
    let mut pattern = String::with_capacity(needle.len() + 2);
    pattern.push('%');
    for c in needle.chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_patterns_escape_wildcards() {
        assert_eq!(like_contains_pattern("sana"), "%sana%");
        assert_eq!(like_contains_pattern("a_b%c"), "%a\\_b\\%c%");
        assert_eq!(like_contains_pattern("x\\y"), "%x\\\\y%");
        assert_eq!(like_contains_pattern(""), "%%");
    }

    #[test]
    fn collapses_whitespace() {
        assert_eq!(
            normalize_single_line("  Chai \t  Co. \n"),
            Some("Chai Co.".to_owned())
        );
        assert_eq!(normalize_single_line(" \n\t "), None);
    }

    #[test]
    fn multi_line_keeps_paragraphs() {
        assert_eq!(
            normalize_multi_line("  One  two \r\n three\n\n\n\nfour\t five  \n"),
            Ok(Some("One two\nthree\n\nfour five".to_owned()))
        );
        assert_eq!(normalize_multi_line(" \n\r\n "), Ok(None));
        assert_eq!(
            normalize_multi_line("a\u{0}b"),
            Err(CONTROL_CHARS_MESSAGE.to_owned())
        );
    }

    #[test]
    fn detects_control_characters() {
        assert!(has_control_chars("a\u{0}b"));
        assert!(has_control_chars("a\u{7}b"));
        assert!(!has_control_chars("Chai Co. ک"));
    }
}
