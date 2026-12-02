//! Post-login redirect targets (`?next=`): only relative, same-site paths are allowed,
//! so a sign-in link can never bounce the user to another website.

/// Longest `next` value we keep.
pub const NEXT_MAX_LEN: usize = 512;

/// Returns `raw` if it is a safe same-site path (`/creator/deals?x=1`), else `None`.
///
/// Rejected:
/// - absolute URLs, and scheme-relative `//host`
/// - backslashes (browsers treat `/\host` like `//host`)
/// - whitespace and control characters, and overlong values
/// - in the path part (before `?` or `#`): an empty segment (`//` anywhere; only a
///   trailing slash is fine), dot segments (`/./`, `/../`, a trailing `/.` or `/..`)
///   and any other segment starting with a dot (`/.//evil.example` normalizes to
///   `//evil.example` in a URL parser), and percent-encoded dots, slashes or
///   backslashes (`%2e`, `%2f`, `%5c`), which decode into the same tricks
pub fn sanitize_next(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let basic = !raw.is_empty()
        && raw.len() <= NEXT_MAX_LEN
        && bytes[0] == b'/'
        && !raw.contains('\\')
        && !raw.chars().any(|c| c.is_control() || c.is_whitespace());
    if !basic {
        return None;
    }
    let path = raw.split(['?', '#']).next().unwrap_or_default();
    let lowered = path.to_ascii_lowercase();
    if ["%2e", "%2f", "%5c"]
        .iter()
        .any(|encoded| lowered.contains(encoded))
    {
        return None;
    }
    // Only the last segment may be empty (`/` itself, or a trailing slash).
    let segments: Vec<&str> = path[1..].split('/').collect();
    let inner = segments.split_last().map_or(&[][..], |(_, inner)| inner);
    if inner.iter().any(|segment| segment.is_empty())
        || segments.iter().any(|segment| segment.starts_with('.'))
    {
        return None;
    }
    Some(raw.to_owned())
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
            "/creator/",
            "/brand/discover?next=//x&q=a/../b",
            "/creator#/../x",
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
            "/\u{7f}x",
            "/\u{85}x",
        ] {
            assert_eq!(sanitize_next(bad), None, "{bad:?}");
        }
        assert_eq!(
            sanitize_next(&format!("/{}", "a".repeat(NEXT_MAX_LEN))),
            None
        );
        assert!(sanitize_next(&format!("/{}", "a".repeat(NEXT_MAX_LEN - 1))).is_some());
    }

    /// `new URL("/.//evil.example", base).pathname` is `//evil.example` (audit M1).
    #[test]
    fn rejects_dot_segments_and_doubled_slashes() {
        for bad in [
            "/.//evil.example",
            "/./evil.example",
            "/.",
            "/..",
            "/../evil.example",
            "/a/..//evil.example",
            "/a/../b",
            "/a/./b",
            "/a/.",
            "/a/..",
            "/.hidden",
            "/a//b",
            "/a//",
            "///evil.example",
            "/%2e//evil.example",
            "/%2E%2E//evil.example",
            "/a/%2e%2e/b",
            "/%2fevil.example",
            "/%2F%2Fevil.example",
            "/%5cevil.example",
            "/.?x=1",
            "/..#x",
        ] {
            assert_eq!(sanitize_next(bad), None, "{bad:?}");
        }
    }
}
