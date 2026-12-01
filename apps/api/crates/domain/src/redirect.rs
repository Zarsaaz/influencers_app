//! Post-login redirect targets (`?next=`): only relative, same-site paths are allowed,
//! so a sign-in link can never bounce the user to another website.

/// Longest `next` value we keep.
pub const NEXT_MAX_LEN: usize = 512;

/// Returns `raw` if it is a safe same-site path (`/creator/deals?x=1`), else `None`.
///
/// Rejected: absolute URLs, scheme-relative `//host`, backslashes (browsers treat
/// `/\host` like `//host`), whitespace and control characters, and overlong values.
pub fn sanitize_next(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let safe = !raw.is_empty()
        && raw.len() <= NEXT_MAX_LEN
        && bytes[0] == b'/'
        && bytes.get(1).is_none_or(|b| *b != b'/')
        && !raw.contains('\\')
        && !raw.chars().any(|c| c.is_control() || c.is_whitespace());
    safe.then(|| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_relative_paths() {
        for ok in [
            "/",
            "/creator",
            "/creator/deals/42?tab=chat#m1",
            "/c/sana.styles",
        ] {
            assert_eq!(sanitize_next(ok).as_deref(), Some(ok));
        }
    }

    #[test]
    fn rejects_anything_that_could_leave_the_site() {
        for bad in [
            "",
            "creator",
            "https://evil.example/",
            "//evil.example",
            "/\\evil.example",
            "\\\\evil.example",
            "/ok\\..\\x",
            "javascript:alert(1)",
            " /creator",
            "/creator\n",
            "/a b",
            "/\u{0}",
        ] {
            assert_eq!(sanitize_next(bad), None, "{bad:?}");
        }
        assert_eq!(
            sanitize_next(&format!("/{}", "a".repeat(NEXT_MAX_LEN))),
            None
        );
        assert!(sanitize_next(&format!("/{}", "a".repeat(NEXT_MAX_LEN - 1))).is_some());
    }
}
