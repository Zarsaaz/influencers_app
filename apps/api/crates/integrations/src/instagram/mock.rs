//! The development Instagram: a local consent page and deterministic fake data.
//!
//! - The authorize URL points at the API's dev page (`/api/v1/dev/instagram/authorize`),
//!   where a demo persona (or a custom username + follower count) is chosen.
//! - The OAuth `code` encodes that choice ([`MockLogin::code`]); the access token
//!   carries the same payload, so the profile can be regenerated from the token alone
//!   (the daily sync job works without a database of fake accounts).
//! - Followers, likes, comments and post dates are generated from the username with a
//!   small hash, so they are stable across calls and runs. Posts follow a fixed
//!   schedule: new ones appear as time passes, like a real account.

use std::time::Duration;

use async_trait::async_trait;
use domain::realness::tier_band;
use secrecy::{ExposeSecret, SecretString};
use time::OffsetDateTime;
use time::macros::datetime;
use url::Url;

use super::{
    AccountType, InstagramMedia, InstagramProfile, InstagramProvider, InstagramToken, MEDIA_LIMIT,
    MediaType, SCOPE, is_valid_username, permalink_shortcode,
};
use crate::error::ProviderError;

const CODE_PREFIX: &str = "mock-v1:";
const TOKEN_PREFIX: &str = "mock-ig-token:v1:";
const SHORT_LIVED: Duration = Duration::from_hours(1);
const LONG_LIVED: Duration = Duration::from_hours(60 * 24);
/// Largest follower count the mock accepts.
pub const MAX_MOCK_FOLLOWERS: u64 = 10_000_000;
/// Post schedules start here.
const SCHEDULE_EPOCH: OffsetDateTime = datetime!(2025-01-01 00:00 UTC);

/// How a mock account's engagement looks (drives its Real-ness).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MockStyle {
    /// Healthy engagement for its size.
    Natural,
    /// Low engagement, almost no comments, follows far more accounts than follow back.
    BoughtFollowers,
    /// Identical likes on every post and implausibly high engagement.
    BotLikes,
}

impl MockStyle {
    pub const ALL: [Self; 3] = [Self::Natural, Self::BoughtFollowers, Self::BotLikes];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Natural => "natural",
            Self::BoughtFollowers => "bought_followers",
            Self::BotLikes => "bot_likes",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }

    /// Label for the dev page.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Natural => "Natural engagement",
            Self::BoughtFollowers => "Bought followers (suspicious)",
            Self::BotLikes => "Bot likes (suspicious)",
        }
    }
}

/// What the creator picked on the mock consent page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockLogin {
    /// Lowercase Instagram username.
    pub username: String,
    pub followers: u64,
    pub account_type: AccountType,
    pub style: MockStyle,
}

impl MockLogin {
    /// Validates and normalizes a choice (custom form input or a persona).
    pub fn new(
        username: &str,
        followers: u64,
        account_type: AccountType,
        style: MockStyle,
    ) -> Option<Self> {
        let username = username.trim().trim_start_matches('@').to_ascii_lowercase();
        (is_valid_username(&username) && followers <= MAX_MOCK_FOLLOWERS).then_some(Self {
            username,
            followers,
            account_type,
            style,
        })
    }

    fn payload(&self) -> String {
        format!(
            "{}:{}:{}:{}",
            self.account_type.as_str(),
            self.followers,
            self.style.as_str(),
            self.username
        )
    }

    fn parse_payload(payload: &str) -> Option<Self> {
        let mut parts = payload.splitn(4, ':');
        let account_type = AccountType::parse(parts.next()?)?;
        let followers = parts.next()?.parse().ok()?;
        let style = MockStyle::parse(parts.next()?)?;
        let login = Self::new(parts.next()?, followers, account_type, style)?;
        // Only the canonical form round-trips.
        (login.payload() == payload).then_some(login)
    }

    /// The OAuth `code` for this choice: `mock-v1:{TYPE}:{followers}:{style}:{username}`.
    pub fn code(&self) -> String {
        format!("{CODE_PREFIX}{}", self.payload())
    }

    /// Parses a code made by [`Self::code`].
    pub fn from_code(code: &str) -> Option<Self> {
        Self::parse_payload(code.strip_prefix(CODE_PREFIX)?)
    }

    fn token(&self) -> SecretString {
        SecretString::from(format!("{TOKEN_PREFIX}{}", self.payload()))
    }

    fn from_token(token: &SecretString) -> Result<Self, ProviderError> {
        token
            .expose_secret()
            .strip_prefix(TOKEN_PREFIX)
            .and_then(Self::parse_payload)
            .ok_or_else(|| ProviderError::Rejected("invalid access token".into()))
    }
}

/// A ready-made demo account for the consent page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MockPersona {
    pub username: &'static str,
    pub name: &'static str,
    /// Suggested niche key (the creator still picks one during onboarding).
    pub niche: &'static str,
    /// Suggested city key.
    pub city: &'static str,
    pub followers: u64,
    pub account_type: AccountType,
    pub style: MockStyle,
    pub biography: &'static str,
}

impl MockPersona {
    pub fn login(&self) -> MockLogin {
        MockLogin {
            username: self.username.to_owned(),
            followers: self.followers,
            account_type: self.account_type,
            style: self.style,
        }
    }
}

/// Demo personas across niches and cities. Two look suspicious and one is a personal
/// account (which is turned away).
pub const MOCK_PERSONAS: [MockPersona; 7] = [
    MockPersona {
        username: "sana.styles",
        name: "Sana Khan",
        niche: "fashion",
        city: "lahore",
        followers: 12_400,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        biography: "Modest fashion and everyday looks from Lahore.",
    },
    MockPersona {
        username: "karachi.khaana",
        name: "Bilal Ahmed",
        niche: "food",
        city: "karachi",
        followers: 8_700,
        account_type: AccountType::Business,
        style: MockStyle::Natural,
        biography: "Street food, dhabas and new spots in Karachi.",
    },
    MockPersona {
        username: "glowwithhira",
        name: "Hira Malik",
        niche: "skincare",
        city: "islamabad",
        followers: 31_500,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        biography: "Skincare that works in Pakistani weather. Islamabad.",
    },
    MockPersona {
        username: "techwithtaha",
        name: "Taha Raza",
        niche: "tech",
        city: "rawalpindi",
        followers: 4_300,
        account_type: AccountType::MediaCreator,
        style: MockStyle::Natural,
        biography: "Budget phones, gadgets and honest reviews.",
    },
    MockPersona {
        username: "fit.with.ali",
        name: "Ali Fitness",
        niche: "fitness",
        city: "faisalabad",
        followers: 46_000,
        account_type: AccountType::MediaCreator,
        style: MockStyle::BoughtFollowers,
        biography: "Gym tips and transformations. DM for collabs.",
    },
    MockPersona {
        username: "safar.with.zara",
        name: "Zara Qureshi",
        niche: "travel",
        city: "peshawar",
        followers: 22_000,
        account_type: AccountType::Business,
        style: MockStyle::BotLikes,
        biography: "Northern areas, road trips and hidden gems.",
    },
    MockPersona {
        username: "ayesha.personal",
        name: "Ayesha Siddiqui",
        niche: "lifestyle",
        city: "multan",
        followers: 2_900,
        account_type: AccountType::Personal,
        style: MockStyle::Natural,
        biography: "Just my life. Multan.",
    },
];

fn persona(username: &str) -> Option<&'static MockPersona> {
    MOCK_PERSONAS.iter().find(|p| p.username == username)
}

/// Fake Instagram for development and tests.
#[derive(Debug, Clone)]
pub struct MockInstagramProvider {
    authorize_page: Url,
    redirect_uri: Url,
}

impl MockInstagramProvider {
    /// `authorize_page` is the dev consent page; `redirect_uri` the OAuth callback.
    pub fn new(authorize_page: Url, redirect_uri: Url) -> Self {
        Self {
            authorize_page,
            redirect_uri,
        }
    }

    /// The deterministic profile for `login`.
    pub fn profile_for(login: &MockLogin) -> InstagramProfile {
        let h = hash(&[login.username.as_bytes(), b"profile"]);
        let mut rng = Rng(h);
        let followers = login.followers;
        let follows = match login.style {
            MockStyle::BoughtFollowers => followers * 9 / 5 + rng.below(500),
            MockStyle::Natural | MockStyle::BotLikes => {
                150 + rng.below(600) + followers / 50 * rng.between(1, 3)
            }
        };
        let known = persona(&login.username);
        InstagramProfile {
            user_id: user_id(&login.username),
            username: login.username.clone(),
            name: Some(known.map_or_else(
                || name_from_username(&login.username),
                |p| p.name.to_owned(),
            )),
            account_type: login.account_type,
            profile_picture_url: Some(format!(
                "https://picsum.photos/seed/dp-{}/320/320",
                login.username
            )),
            followers_count: followers,
            follows_count: follows,
            media_count: 80 + rng.below(520),
            biography: Some(
                known
                    .map_or("Content creator from Pakistan.", |p| p.biography)
                    .to_owned(),
            ),
        }
    }

    /// The newest [`MEDIA_LIMIT`] posts of `login` as of `now`, newest first.
    pub fn media_for(login: &MockLogin, now: OffsetDateTime) -> Vec<InstagramMedia> {
        let username = login.username.as_str();
        let mut rng = Rng(hash(&[username.as_bytes(), b"schedule"]));
        let gap_hours = 30 + rng.below(61);
        let hours_since_epoch = (now - SCHEDULE_EPOCH).whole_hours();
        let Ok(hours_since_epoch) = u64::try_from(hours_since_epoch) else {
            return Vec::new();
        };
        let (band_low, band_high) = tier_band(login.followers);
        let target_er = match login.style {
            MockStyle::Natural => band_low + (band_high - band_low) * (0.25 + 0.5 * rng.unit()),
            MockStyle::BoughtFollowers => band_low * 0.3,
            MockStyle::BotLikes => band_high * 3.6,
        };
        let mean_likes = to_f64(login.followers) * target_er / 100.0;
        let user_prefix = hash(&[username.as_bytes(), b"media-id"]) % 10_000_000_000;

        let mut media = Vec::with_capacity(MEDIA_LIMIT);
        let mut n = hours_since_epoch / gap_hours + 1;
        while media.len() < MEDIA_LIMIT && n > 0 {
            n -= 1;
            let mut post = Rng(hash(&[username.as_bytes(), b"post", &n.to_le_bytes()]));
            let offset_hours = n * gap_hours + post.below(gap_hours / 2);
            let posted_at =
                SCHEDULE_EPOCH + time::Duration::hours(i64::try_from(offset_hours).unwrap_or(0));
            if posted_at > now {
                continue;
            }
            let roll = post.unit();
            let media_type = if roll < 0.45 {
                MediaType::Video
            } else if roll < 0.8 {
                MediaType::Image
            } else {
                MediaType::CarouselAlbum
            };
            let spread = match login.style {
                MockStyle::BotLikes => 0.98 + 0.04 * post.unit(),
                MockStyle::Natural | MockStyle::BoughtFollowers => {
                    let viral = if post.below(12) == 0 { 2.2 } else { 1.0 };
                    (0.55 + 0.9 * post.unit()) * viral
                }
            };
            // Fresh posts are still collecting likes.
            let age_hours = (now - posted_at).as_seconds_f64() / 3600.0;
            let warmup = if age_hours < 48.0 {
                0.4 + 0.6 * age_hours / 48.0
            } else {
                1.0
            };
            let likes = mean_likes * spread * warmup;
            let comment_rate = match login.style {
                MockStyle::Natural => 0.012 + 0.025 * post.unit(),
                MockStyle::BoughtFollowers => 0.0015,
                MockStyle::BotLikes => 0.001,
            };
            let code = shortcode(&mut post);
            let kind = if media_type == MediaType::Video {
                "reel"
            } else {
                "p"
            };
            let id = format!("18{user_prefix:010}{n:06}");
            media.push(InstagramMedia {
                thumbnail_url: Some(format!("https://picsum.photos/seed/dp-{id}/640/800")),
                caption: Some(
                    CAPTIONS[usize::try_from(post.below(CAPTIONS.len() as u64)).unwrap_or(0)]
                        .to_owned(),
                ),
                id,
                permalink: format!("https://www.instagram.com/{kind}/{code}/"),
                media_type,
                posted_at,
                like_count: round_count(likes),
                comments_count: round_count(likes * comment_rate),
            });
        }
        media
    }
}

#[async_trait]
impl InstagramProvider for MockInstagramProvider {
    fn authorize_url(&self, state: &str) -> Url {
        let mut url = self.authorize_page.clone();
        url.query_pairs_mut()
            .append_pair("client_id", "mock")
            .append_pair("redirect_uri", self.redirect_uri.as_str())
            .append_pair("response_type", "code")
            .append_pair("scope", SCOPE)
            .append_pair("state", state);
        url
    }

    async fn exchange_code(&self, code: &str) -> Result<InstagramToken, ProviderError> {
        let login = MockLogin::from_code(code)
            .ok_or_else(|| ProviderError::Rejected("invalid authorization code".into()))?;
        Ok(InstagramToken {
            access_token: login.token(),
            user_id: Some(user_id(&login.username)),
            expires_in: Some(SHORT_LIVED),
        })
    }

    async fn long_lived_token(
        &self,
        short_lived: &SecretString,
    ) -> Result<InstagramToken, ProviderError> {
        let login = MockLogin::from_token(short_lived)?;
        Ok(InstagramToken {
            access_token: login.token(),
            user_id: None,
            expires_in: Some(LONG_LIVED),
        })
    }

    async fn refresh_token(&self, token: &SecretString) -> Result<InstagramToken, ProviderError> {
        self.long_lived_token(token).await
    }

    async fn fetch_profile(&self, token: &SecretString) -> Result<InstagramProfile, ProviderError> {
        Ok(Self::profile_for(&MockLogin::from_token(token)?))
    }

    async fn fetch_media(
        &self,
        token: &SecretString,
    ) -> Result<Vec<InstagramMedia>, ProviderError> {
        Ok(Self::media_for(
            &MockLogin::from_token(token)?,
            OffsetDateTime::now_utc(),
        ))
    }

    /// Accepts any `instagram.com/p/…` or `/reel/…` permalink and makes up metrics.
    async fn find_media_by_permalink(
        &self,
        token: &SecretString,
        permalink: &str,
    ) -> Result<Option<InstagramMedia>, ProviderError> {
        let login = MockLogin::from_token(token)?;
        let Some(code) = permalink_shortcode(permalink) else {
            return Ok(None);
        };
        let mut rng = Rng(hash(&[login.username.as_bytes(), code.as_bytes()]));
        let is_reel = permalink.contains("/reel");
        let likes = to_f64(login.followers) * 0.04 * (0.6 + 0.8 * rng.unit());
        Ok(Some(InstagramMedia {
            id: format!("mock_{code}"),
            permalink: format!(
                "https://www.instagram.com/{}/{code}/",
                if is_reel { "reel" } else { "p" }
            ),
            media_type: if is_reel {
                MediaType::Video
            } else {
                MediaType::Image
            },
            thumbnail_url: Some(format!("https://picsum.photos/seed/dp-{code}/640/800")),
            caption: Some("Sponsored post".to_owned()),
            posted_at: OffsetDateTime::now_utc() - time::Duration::hours(2),
            like_count: round_count(likes),
            comments_count: round_count(likes * 0.02),
        }))
    }
}

const CAPTIONS: [&str; 10] = [
    "New week, new look. What do you think?",
    "Tried this for a week, here is my honest take.",
    "Weekend plans sorted. Save this for later!",
    "You asked, so here it is. Full details in the comments.",
    "Small things that made my day better.",
    "Behind the scenes of today's shoot.",
    "Three tips I wish I knew earlier.",
    "Chai, good company and a long chat.",
    "Rate this from 1 to 10.",
    "Back with another one. Tag a friend who needs this.",
];

/// A 17-digit Instagram-like account id derived from the username.
fn user_id(username: &str) -> String {
    format!(
        "1784{:013}",
        hash(&[username.as_bytes(), b"user-id"]) % 10_000_000_000_000
    )
}

/// `sana.styles` → `Sana Styles`.
fn name_from_username(username: &str) -> String {
    let name = username
        .split(['.', '_'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_ascii_uppercase().to_string() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ");
    if name.is_empty() {
        username.to_owned()
    } else {
        name
    }
}

/// An 11-character post shortcode.
fn shortcode(rng: &mut Rng) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    (0..11)
        .map(|_| char::from(ALPHABET[usize::try_from(rng.below(64)).unwrap_or(0)]))
        .collect()
}

/// FNV-1a over the parts (with a separator), so results are stable across runs.
fn hash(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &b in part.iter().chain(&[0xff]) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// `SplitMix64`: a tiny deterministic generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n` (`n > 0`).
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }

    /// Uniform in `lo..=hi`.
    fn between(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.below(hi - lo + 1)
    }

    /// Uniform in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        to_f64(self.next() >> 11) / to_f64(1 << 53)
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "counts and 53-bit fractions are exact enough for fake data"
)]
fn to_f64(n: u64) -> f64 {
    n as f64
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to a non-negative range first"
)]
fn round_count(x: f64) -> u64 {
    x.round().clamp(0.0, 1e12) as u64
}

#[cfg(test)]
mod tests {
    use domain::realness::{self, Band, Post};
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-12-02 12:00 UTC);

    fn provider() -> MockInstagramProvider {
        MockInstagramProvider::new(
            Url::parse("http://localhost:3000/api/v1/dev/instagram/authorize").unwrap(),
            Url::parse("http://localhost:3000/api/v1/auth/instagram/callback").unwrap(),
        )
    }

    fn score(login: &MockLogin) -> realness::Realness {
        let profile = MockInstagramProvider::profile_for(login);
        let posts: Vec<Post> = MockInstagramProvider::media_for(login, NOW)
            .iter()
            .map(|m| Post {
                likes: m.like_count,
                comments: m.comments_count,
                posted_at: m.posted_at,
            })
            .collect();
        realness::compute(&realness::Input {
            followers: profile.followers_count,
            follows: profile.follows_count,
            posts: &posts,
            snapshots: &[],
            now: NOW,
        })
    }

    #[test]
    fn codes_round_trip_and_reject_garbage() {
        let login = MockLogin::new(
            " @Sana.Styles ",
            12_400,
            AccountType::MediaCreator,
            MockStyle::Natural,
        )
        .unwrap();
        assert_eq!(login.username, "sana.styles");
        let code = login.code();
        assert_eq!(code, "mock-v1:MEDIA_CREATOR:12400:natural:sana.styles");
        assert_eq!(MockLogin::from_code(&code), Some(login));
        for bad in [
            "",
            "mock-code",
            "mock-v1:MEDIA_CREATOR:12400:natural:",
            "mock-v1:MEDIA_CREATOR:lots:natural:sana",
            "mock-v1:ROBOT:100:natural:sana",
            "mock-v1:BUSINESS:100:weird:sana",
            "mock-v1:BUSINESS:100:natural:sana styles",
            "mock-v1:BUSINESS:100:natural:Sana",
            "mock-v1:BUSINESS:99999999999:natural:sana",
        ] {
            assert_eq!(MockLogin::from_code(bad), None, "{bad}");
        }
        assert!(
            MockLogin::new(
                "x",
                MAX_MOCK_FOLLOWERS + 1,
                AccountType::Business,
                MockStyle::Natural
            )
            .is_none()
        );
    }

    #[tokio::test]
    async fn oauth_flow_round_trips() {
        let p = provider();
        let url = p.authorize_url("st@te");
        assert!(
            url.as_str()
                .starts_with("http://localhost:3000/api/v1/dev/instagram/authorize?")
        );
        let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
        assert!(pairs.contains(&("state".into(), "st@te".into())));
        assert!(pairs.contains(&("scope".into(), SCOPE.into())));
        assert!(pairs.contains(&(
            "redirect_uri".into(),
            "http://localhost:3000/api/v1/auth/instagram/callback".into()
        )));

        let code = MOCK_PERSONAS[0].login().code();
        let short = p.exchange_code(&code).await.unwrap();
        assert_eq!(short.expires_in, Some(SHORT_LIVED));
        let long = p.long_lived_token(&short.access_token).await.unwrap();
        assert_eq!(long.expires_in, Some(LONG_LIVED));
        let refreshed = p.refresh_token(&long.access_token).await.unwrap();
        assert_eq!(refreshed.expires_in, Some(LONG_LIVED));
        let profile = p.fetch_profile(&refreshed.access_token).await.unwrap();
        assert_eq!(profile.username, "sana.styles");
        assert_eq!(profile.name.as_deref(), Some("Sana Khan"));
        assert_eq!(profile.followers_count, 12_400);
        assert_eq!(Some(profile.user_id), short.user_id);
        let media = p.fetch_media(&refreshed.access_token).await.unwrap();
        assert_eq!(media.len(), MEDIA_LIMIT);

        assert!(matches!(
            p.exchange_code("real-code").await,
            Err(ProviderError::Rejected(_))
        ));
        assert!(
            p.fetch_profile(&SecretString::from("real-token"))
                .await
                .is_err()
        );
        // A raw code is not a token.
        assert!(p.fetch_profile(&SecretString::from(code)).await.is_err());
    }

    #[test]
    fn data_is_deterministic() {
        let login = MOCK_PERSONAS[1].login();
        assert_eq!(
            MockInstagramProvider::profile_for(&login),
            MockInstagramProvider::profile_for(&login)
        );
        assert_eq!(
            MockInstagramProvider::media_for(&login, NOW),
            MockInstagramProvider::media_for(&login, NOW)
        );
        let other = MockLogin::new(
            "someone.else",
            8_700,
            AccountType::Business,
            MockStyle::Natural,
        )
        .unwrap();
        assert_ne!(
            MockInstagramProvider::profile_for(&login).user_id,
            MockInstagramProvider::profile_for(&other).user_id
        );
        assert_eq!(
            MockInstagramProvider::profile_for(&other).name.as_deref(),
            Some("Someone Else")
        );
    }

    #[test]
    fn media_follows_a_schedule() {
        let login = MOCK_PERSONAS[0].login();
        let media = MockInstagramProvider::media_for(&login, NOW);
        assert_eq!(media.len(), MEDIA_LIMIT);
        assert!(
            media.windows(2).all(|w| w[0].posted_at > w[1].posted_at),
            "newest first"
        );
        assert!(media.iter().all(|m| m.posted_at <= NOW));
        let ids: std::collections::HashSet<_> = media.iter().map(|m| &m.id).collect();
        assert_eq!(ids.len(), MEDIA_LIMIT);
        for m in &media {
            assert!(
                permalink_shortcode(&m.permalink).is_some(),
                "{}",
                m.permalink
            );
            assert_eq!(
                m.permalink.contains("/reel/"),
                m.media_type == MediaType::Video
            );
        }
        // A week later the same posts keep their ids and dates; newer ones appear.
        let later = MockInstagramProvider::media_for(&login, NOW + time::Duration::days(7));
        assert_ne!(later[0].id, media[0].id);
        let same = later
            .iter()
            .find(|m| m.id == media[0].id)
            .expect("still listed");
        assert_eq!(same.posted_at, media[0].posted_at);
        assert_eq!(same.permalink, media[0].permalink);
        // Before the schedule starts there is nothing.
        assert_eq!(
            MockInstagramProvider::media_for(&login, datetime!(2024-06-01 00:00 UTC)),
            Vec::<InstagramMedia>::new()
        );
    }

    #[test]
    fn personas_have_varied_realness() {
        let natural = score(&MOCK_PERSONAS[0].login());
        assert_eq!(natural.band, Band::High, "{natural:?}");
        for persona in &MOCK_PERSONAS[..4] {
            let r = score(&persona.login());
            assert!(
                r.score >= 75,
                "{} scored {}: {:?}",
                persona.username,
                r.score,
                r.reasons
            );
        }
        let bought = score(&MOCK_PERSONAS[4].login());
        assert!(
            bought.score < 50,
            "bought followers scored {}: {:?}",
            bought.score,
            bought.reasons
        );
        let bots = score(&MOCK_PERSONAS[5].login());
        assert!(
            bots.score < 50,
            "bot likes scored {}: {:?}",
            bots.score,
            bots.reasons
        );
        assert_eq!(MOCK_PERSONAS[6].account_type, AccountType::Personal);
        // Usernames are valid and unique.
        let names: std::collections::HashSet<_> =
            MOCK_PERSONAS.iter().map(|p| p.username).collect();
        assert_eq!(names.len(), MOCK_PERSONAS.len());
        assert!(MOCK_PERSONAS.iter().all(|p| is_valid_username(p.username)));
    }

    #[tokio::test]
    async fn any_instagram_permalink_verifies() {
        let p = provider();
        let token = MOCK_PERSONAS[0].login().token();
        let found = p
            .find_media_by_permalink(&token, "https://www.instagram.com/reel/C0deAbc123x/?igsh=x")
            .await
            .unwrap()
            .expect("accepted");
        assert_eq!(
            found.permalink,
            "https://www.instagram.com/reel/C0deAbc123x/"
        );
        assert_eq!(found.media_type, MediaType::Video);
        assert!(found.like_count > 0);
        let again = p
            .find_media_by_permalink(&token, "https://www.instagram.com/reel/C0deAbc123x/")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.like_count, found.like_count, "stable metrics");
        assert!(
            p.find_media_by_permalink(&token, "https://evil.example/p/C0deAbc123x/")
                .await
                .unwrap()
                .is_none()
        );
    }
}
