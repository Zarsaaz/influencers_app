//! The page-view beacon (`POST /api/v1/t`, SPEC §17): rules for what counts, the
//! anonymous visitor id and the single Redis call that counts a view.
//!
//! - The path must start with `/`, be at most 200 characters, and carry no query
//!   string, fragment, whitespace or control characters; a trailing slash is removed.
//! - It must then be one of the website's route patterns ([`PAGE_PATTERNS`], as the
//!   web's `routePattern()` produces them); anything else is dropped, so the beacon
//!   can't be used to fill Redis with made-up paths.
//! - Bots (a short user-agent substring list, or no user agent) and prefetches
//!   (`Purpose: prefetch`, `Sec-Purpose: prefetch`) are dropped.
//! - Visitor id: hex(HMAC-SHA256(daily salt, ip + "|" + user agent)), truncated to 128
//!   bits, with the daily salt `derive_key(TOKEN_ENCRYPTION_KEY, "dealpakki/visitor/" +
//!   yyyymmdd)` (Asia/Karachi date). Raw IPs are never stored, and ids can't be linked
//!   across days.
//! - One Lua call per counted view does the 60/min/IP rate limit, `HINCRBY
//!   tr:pv:{hour} {path} 1` and `PFADD` into the day and hour visitor HyperLogLogs. As
//!   defense in depth, an hour bucket never grows past [`MAX_PAGES_PER_HOUR`] distinct
//!   paths (a new path beyond that is dropped).

use std::sync::LazyLock;
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::HeaderMap;
use axum::http::header::USER_AGENT;
use domain::calendar::karachi_date;
use hmac::{Hmac, KeyInit as _, Mac as _};
use secrecy::ExposeSecret as _;
use time::OffsetDateTime;

use super::{DAY_KEY_TTL, MINUTE_KEY_TTL, day_label};
use crate::crypto::derive_key;
use crate::rate_limit;
use crate::state::AppState;

pub const BEACON_PATH: &str = "/api/v1/t";
/// Longest accepted page path.
pub const MAX_PATH_LEN: usize = 200;
/// Largest accepted beacon body.
pub const MAX_BODY_BYTES: usize = 1024;
/// Most distinct paths one hourly page-view bucket may hold.
pub const MAX_PAGES_PER_HOUR: usize = 100;

/// Every page of the website (`apps/web/src/app`, owner console excluded: it sends no
/// beacons) as the web's `routePattern()` reports it. Keep in sync with the web app;
/// a test checks that every web page is listed. `/privacy` and `/terms` are in SPEC §12
/// and accepted ahead of their pages.
pub const PAGE_PATTERNS: [&str; 42] = [
    "/",
    "/design",
    "/privacy",
    "/terms",
    "/signin",
    "/signup",
    "/verify-email",
    "/forgot-password",
    "/reset-password",
    "/c/[username]",
    "/creator",
    "/creator/onboarding",
    "/creator/offers",
    "/creator/deals/[id]",
    "/creator/campaigns",
    "/creator/campaigns/[id]",
    "/creator/profile",
    "/creator/billing",
    "/creator/brands/[id]",
    "/brand",
    "/brand/discover",
    "/brand/creators/[username]",
    "/brand/offers/new",
    "/brand/deals",
    "/brand/deals/[id]",
    "/brand/campaigns",
    "/brand/campaigns/new",
    "/brand/campaigns/[id]",
    "/brand/campaigns/[id]/offer",
    "/brand/billing",
    "/brand/profile",
    "/notifications",
    "/settings",
    "/admin",
    "/admin/users",
    "/admin/users/[id]",
    "/admin/brands",
    "/admin/reports",
    "/admin/orders",
    "/admin/deals",
    "/admin/deals/[id]",
    "/admin/audit",
];

/// Whether `path` (normalized) is one of the website's route patterns.
pub fn is_known_page(path: &str) -> bool {
    PAGE_PATTERNS.contains(&path)
}

const REDIS_TIMEOUT: Duration = Duration::from_millis(500);

/// User-agent substrings (lowercase) of crawlers, link previews, monitors and HTTP
/// libraries.
const BOT_MARKERS: [&str; 30] = [
    "bot",
    "crawl",
    "spider",
    "slurp",
    "headless",
    "lighthouse",
    "pagespeed",
    "facebookexternalhit",
    "embedly",
    "preview",
    "monitor",
    "pingdom",
    "uptime",
    "curl/",
    "wget/",
    "python",
    "go-http-client",
    "java/",
    "okhttp",
    "axios",
    "node-fetch",
    "undici",
    "postman",
    "insomnia",
    "phantomjs",
    "selenium",
    "puppeteer",
    "scrapy",
    "httpclient",
    "libwww",
];

/// Rate limit + count, atomically, in one round trip. Returns 1 when counted, 0 when
/// over the limit, 2 when the hour bucket is full and the path is new.
static COUNT_VIEW: LazyLock<redis::Script> = LazyLock::new(|| {
    redis::Script::new(
        r"
local count = redis.call('INCR', KEYS[1])
if redis.call('TTL', KEYS[1]) < 0 then
  redis.call('EXPIRE', KEYS[1], ARGV[2])
end
if count > tonumber(ARGV[1]) then
  return 0
end
if redis.call('HLEN', KEYS[2]) >= tonumber(ARGV[7])
    and redis.call('HEXISTS', KEYS[2], ARGV[3]) == 0 then
  return 2
end
redis.call('HINCRBY', KEYS[2], ARGV[3], 1)
redis.call('EXPIRE', KEYS[2], ARGV[5])
redis.call('PFADD', KEYS[3], ARGV[4])
redis.call('EXPIRE', KEYS[3], ARGV[6])
redis.call('PFADD', KEYS[4], ARGV[4])
redis.call('EXPIRE', KEYS[4], ARGV[5])
return 1
",
    )
});

/// The page path to count, normalized, or `None` if it doesn't qualify.
pub fn normalize_path(raw: &str) -> Option<String> {
    if !raw.starts_with('/')
        || raw.len() > MAX_PATH_LEN
        || raw
            .chars()
            .any(|c| matches!(c, '?' | '#') || c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let trimmed = raw.trim_end_matches('/');
    Some(if trimmed.is_empty() {
        "/".to_owned()
    } else {
        trimmed.to_owned()
    })
}

/// Whether the user agent looks like a bot (or is missing).
pub fn is_bot(user_agent: Option<&str>) -> bool {
    let Some(agent) = user_agent.map(str::trim).filter(|ua| !ua.is_empty()) else {
        return true;
    };
    let agent = agent.to_ascii_lowercase();
    BOT_MARKERS.iter().any(|marker| agent.contains(marker))
}

/// Whether the request is a browser prefetch/prerender.
pub fn is_prefetch(headers: &HeaderMap) -> bool {
    ["purpose", "sec-purpose", "x-purpose", "x-moz"]
        .iter()
        .filter_map(|name| headers.get(*name)?.to_str().ok())
        .any(|value| {
            let value = value.to_ascii_lowercase();
            value.contains("prefetch") || value.contains("prerender")
        })
}

/// The anonymous visitor id for `ip` + `user_agent` on `day_salt`'s day.
pub fn visitor_id(day_salt: &[u8; 32], ip: &str, user_agent: &str) -> String {
    let mut mac = <Hmac<sha2::Sha256>>::new_from_slice(day_salt)
        .unwrap_or_else(|_| unreachable!("HMAC accepts any key length"));
    mac.update(ip.as_bytes());
    mac.update(b"|");
    mac.update(user_agent.as_bytes());
    let digest = mac.finalize().into_bytes();
    hex::encode(&digest[..16])
}

/// The visitor salt of Asia/Karachi day `day`.
pub fn day_salt(state: &AppState, day: time::Date) -> [u8; 32] {
    derive_key(
        state.config.token_encryption_key.expose_secret(),
        &format!("dealpakki/visitor/{}", day_label(day)),
    )
}

/// The `path` field of a beacon body (JSON, whatever the content type says), if it is
/// one of the website's pages.
pub fn body_path(body: &[u8]) -> Option<String> {
    if body.len() > MAX_BODY_BYTES {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    normalize_path(value.get("path")?.as_str()?).filter(|path| is_known_page(path))
}

/// Why a beacon was not counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Counted,
    /// Malformed, or not one of the website's pages (also: the hour bucket is full).
    Invalid,
    Bot,
    Prefetch,
    RateLimited,
    Unavailable,
}

/// Counts one page view if it qualifies (never fails; the outcome is tallied in
/// memory).
pub async fn count(
    state: &AppState,
    headers: &HeaderMap,
    client: Option<std::net::IpAddr>,
    body: &[u8],
) -> Outcome {
    let outcome = classify_and_count(state, headers, client, body).await;
    let tally = &state.analytics.beacon;
    let counter = match outcome {
        Outcome::Counted => &tally.accepted,
        Outcome::Invalid => &tally.invalid,
        Outcome::Bot => &tally.bot,
        Outcome::Prefetch => &tally.prefetch,
        Outcome::RateLimited => &tally.rate_limited,
        Outcome::Unavailable => &tally.unavailable,
    };
    counter.fetch_add(1, Ordering::Relaxed);
    outcome
}

async fn classify_and_count(
    state: &AppState,
    headers: &HeaderMap,
    client: Option<std::net::IpAddr>,
    body: &[u8],
) -> Outcome {
    let Some(path) = body_path(body) else {
        return Outcome::Invalid;
    };
    let user_agent = headers.get(USER_AGENT).and_then(|v| v.to_str().ok());
    if is_bot(user_agent) {
        return Outcome::Bot;
    }
    if is_prefetch(headers) {
        return Outcome::Prefetch;
    }
    let Some(ip) = client else {
        return Outcome::Invalid;
    };
    let now = OffsetDateTime::now_utc();
    let day = karachi_date(now);
    let hour = now.unix_timestamp().div_euclid(3600);
    let visitor = visitor_id(
        &day_salt(state, day),
        &ip.to_canonical().to_string(),
        user_agent.unwrap_or_default(),
    );
    let keys = state.analytics.keys();
    let policy = &rate_limit::BEACON_IP;
    let mut invocation = COUNT_VIEW.key(rate_limit::key_for(
        policy,
        &crate::client_ip::rate_limit_subject(ip),
    ));
    invocation
        .key(keys.page_hour(hour))
        .key(keys.visitors_day(day))
        .key(keys.visitors_hour(hour))
        .arg(policy.max_requests)
        .arg(policy.window.as_secs().max(1))
        .arg(&path)
        .arg(&visitor)
        .arg(MINUTE_KEY_TTL.as_secs())
        .arg(DAY_KEY_TTL.as_secs())
        .arg(MAX_PAGES_PER_HOUR);
    let mut conn = state.redis.clone();
    match tokio::time::timeout(REDIS_TIMEOUT, invocation.invoke_async::<i64>(&mut conn)).await {
        Ok(Ok(1)) => Outcome::Counted,
        Ok(Ok(2)) => {
            tracing::warn!("page view dropped: the hourly page bucket is full");
            Outcome::Invalid
        }
        Ok(Ok(_)) => Outcome::RateLimited,
        Ok(Err(error)) => {
            tracing::debug!(%error, "page view not counted: redis error");
            Outcome::Unavailable
        }
        Err(_) => Outcome::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    #[test]
    fn paths() {
        assert_eq!(normalize_path("/"), Some("/".into()));
        assert_eq!(normalize_path("///"), Some("/".into()));
        assert_eq!(normalize_path("/brand/deals/"), Some("/brand/deals".into()));
        assert_eq!(
            normalize_path("/c/[username]"),
            Some("/c/[username]".into())
        );
        assert_eq!(normalize_path("brand"), None);
        assert_eq!(normalize_path(""), None);
        assert_eq!(normalize_path("/brand?x=1"), None);
        assert_eq!(normalize_path("/brand#top"), None);
        assert_eq!(normalize_path("/a b"), None);
        assert_eq!(normalize_path("/a\nb"), None);
        assert_eq!(
            normalize_path(&format!("/{}", "a".repeat(199))).map(|p| p.len()),
            Some(200)
        );
        assert_eq!(normalize_path(&format!("/{}", "a".repeat(200))), None);
    }

    #[test]
    fn bodies() {
        assert_eq!(body_path(br#"{"path":"/brand/"}"#), Some("/brand".into()));
        assert_eq!(
            body_path(br#"{"path":"/brand/campaigns/[id]/offer"}"#),
            Some("/brand/campaigns/[id]/offer".into())
        );
        // Well-formed, but not a page of the website (audit H2).
        for unknown in [
            r#"{"path":"/brand/deals/0193"}"#,
            r#"{"path":"/c/ayesha.eats"}"#,
            r#"{"path":"/owner"}"#,
            r#"{"path":"/wp-admin"}"#,
            r#"{"path":"/brand/deals/[id]/x"}"#,
        ] {
            assert_eq!(body_path(unknown.as_bytes()), None, "{unknown}");
        }
        assert_eq!(body_path(br#"{"path":5}"#), None);
        assert_eq!(body_path(b"/brand"), None);
        assert_eq!(body_path(br#"{"other":"/"}"#), None);
        let big = format!(r#"{{"path":"/","pad":"{}"}}"#, "x".repeat(MAX_BODY_BYTES));
        assert_eq!(body_path(big.as_bytes()), None);
    }

    #[test]
    fn bots_and_prefetches() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
        assert!(!is_bot(Some(chrome)));
        assert!(is_bot(None));
        assert!(is_bot(Some("  ")));
        assert!(is_bot(Some("Mozilla/5.0 (compatible; Googlebot/2.1)")));
        assert!(is_bot(Some("curl/8.5.0")));
        assert!(is_bot(Some("Mozilla/5.0 HeadlessChrome/131.0")));

        let mut headers = HeaderMap::new();
        assert!(!is_prefetch(&headers));
        headers.insert(
            "sec-purpose",
            HeaderValue::from_static("prefetch;prerender"),
        );
        assert!(is_prefetch(&headers));
        let mut headers = HeaderMap::new();
        headers.insert("purpose", HeaderValue::from_static("Prefetch"));
        assert!(is_prefetch(&headers));
    }

    #[test]
    fn visitor_ids_are_salted_per_day() {
        let a = visitor_id(&[1; 32], "203.0.113.7", "UA");
        assert_eq!(a.len(), 32);
        assert!(!a.contains("203"));
        assert_eq!(a, visitor_id(&[1; 32], "203.0.113.7", "UA"));
        assert_ne!(a, visitor_id(&[2; 32], "203.0.113.7", "UA"));
        assert_ne!(a, visitor_id(&[1; 32], "203.0.113.8", "UA"));
        assert_ne!(a, visitor_id(&[1; 32], "203.0.113.7", "UA2"));
    }

    #[test]
    fn page_patterns_are_unique_and_normalized() {
        let mut patterns = PAGE_PATTERNS.to_vec();
        patterns.sort_unstable();
        patterns.dedup();
        assert_eq!(patterns.len(), PAGE_PATTERNS.len());
        assert!(PAGE_PATTERNS.len() < MAX_PAGES_PER_HOUR);
        for pattern in PAGE_PATTERNS {
            assert_eq!(normalize_path(pattern).as_deref(), Some(pattern));
        }
    }

    /// Every page under `apps/web/src/app` (route groups stripped, owner console
    /// excluded) must be accepted, or its views would be dropped. Skipped when the web
    /// app is not next to the API (e.g. an API-only checkout).
    #[test]
    fn every_web_page_is_accepted() {
        fn pages(dir: &std::path::Path, route: &str, found: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path();
                if path.is_dir() {
                    let child = if name.starts_with('(') && name.ends_with(')') {
                        route.to_owned()
                    } else {
                        format!("{route}/{name}")
                    };
                    pages(&path, &child, found);
                } else if name == "page.tsx" {
                    found.push(if route.is_empty() {
                        "/".to_owned()
                    } else {
                        route.to_owned()
                    });
                }
            }
        }
        let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/src/app");
        if !app.is_dir() {
            return;
        }
        let mut found = Vec::new();
        pages(&app, "", &mut found);
        assert!(found.len() > 30, "{found:?}");
        let missing: Vec<&String> = found
            .iter()
            .filter(|page| !page.starts_with("/owner") && !is_known_page(page))
            .collect();
        assert!(missing.is_empty(), "add to PAGE_PATTERNS: {missing:?}");
    }
}
