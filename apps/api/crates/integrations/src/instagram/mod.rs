//! Instagram sign-in and public account data (SPEC §8), behind [`InstagramProvider`]:
//!
//! - [`MockInstagramProvider`] (development default): a local consent page and
//!   deterministic fake profiles and media generated from the username.
//! - [`LiveInstagramProvider`]: the Instagram API with Instagram Login.
//!
//! Tokens are [`SecretString`]s and never appear in `Debug` output or errors.

mod live;
mod mock;

use std::time::Duration;

use async_trait::async_trait;
use secrecy::SecretString;
use time::OffsetDateTime;
use url::Url;

pub use live::{LiveInstagramConfig, LiveInstagramProvider};
pub use mock::{MOCK_PERSONAS, MockInstagramProvider, MockLogin, MockPersona, MockStyle};

use crate::error::ProviderError;

/// The only scope we ask for.
pub const SCOPE: &str = "instagram_business_basic";
/// How many recent posts we read.
pub const MEDIA_LIMIT: usize = 25;

/// Instagram account types. Only professional accounts (`Business`, `MediaCreator`) can
/// share their stats with apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountType {
    Business,
    MediaCreator,
    Personal,
}

impl AccountType {
    pub const ALL: [Self; 3] = [Self::Business, Self::MediaCreator, Self::Personal];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Business => "BUSINESS",
            Self::MediaCreator => "MEDIA_CREATOR",
            Self::Personal => "PERSONAL",
        }
    }

    /// Parses Instagram's value (case-insensitive). `CREATOR` is an older name for
    /// `MEDIA_CREATOR`.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "BUSINESS" => Some(Self::Business),
            "MEDIA_CREATOR" | "CREATOR" => Some(Self::MediaCreator),
            "PERSONAL" => Some(Self::Personal),
            _ => None,
        }
    }

    /// Whether the account can sign in as a creator.
    pub const fn is_professional(self) -> bool {
        matches!(self, Self::Business | Self::MediaCreator)
    }
}

/// An access token from the code exchange, the long-lived exchange or a refresh.
#[derive(Debug)]
pub struct InstagramToken {
    pub access_token: SecretString,
    /// The account id, when the endpoint returns it.
    pub user_id: Option<String>,
    /// Lifetime from now, when the endpoint returns it.
    pub expires_in: Option<Duration>,
}

/// The account's public profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstagramProfile {
    /// Stable Instagram account id.
    pub user_id: String,
    /// Lowercase, without `@`.
    pub username: String,
    pub name: Option<String>,
    pub account_type: AccountType,
    pub profile_picture_url: Option<String>,
    pub followers_count: u64,
    pub follows_count: u64,
    pub media_count: u64,
    pub biography: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaType {
    Image,
    /// Videos, including reels.
    Video,
    CarouselAlbum,
}

impl MediaType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Image => "IMAGE",
            Self::Video => "VIDEO",
            Self::CarouselAlbum => "CAROUSEL_ALBUM",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "IMAGE" => Some(Self::Image),
            "VIDEO" | "REELS" => Some(Self::Video),
            "CAROUSEL_ALBUM" => Some(Self::CarouselAlbum),
            _ => None,
        }
    }
}

/// One post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstagramMedia {
    pub id: String,
    pub permalink: String,
    pub media_type: MediaType,
    /// A still image: the video thumbnail, or the image itself.
    pub thumbnail_url: Option<String>,
    pub caption: Option<String>,
    pub posted_at: OffsetDateTime,
    pub like_count: u64,
    pub comments_count: u64,
}

#[async_trait]
pub trait InstagramProvider: Send + Sync + 'static {
    /// Where to send the creator to approve access. `state` comes back on the callback.
    fn authorize_url(&self, state: &str) -> Url;

    /// Exchanges the OAuth `code` from the callback for a short-lived token.
    async fn exchange_code(&self, code: &str) -> Result<InstagramToken, ProviderError>;

    /// Swaps a short-lived token for a long-lived one (about 60 days).
    async fn long_lived_token(
        &self,
        short_lived: &SecretString,
    ) -> Result<InstagramToken, ProviderError>;

    /// Extends a long-lived token (allowed once it is at least a day old).
    async fn refresh_token(&self, token: &SecretString) -> Result<InstagramToken, ProviderError>;

    async fn fetch_profile(&self, token: &SecretString) -> Result<InstagramProfile, ProviderError>;

    /// The newest posts (at most [`MEDIA_LIMIT`]), newest first.
    async fn fetch_media(&self, token: &SecretString)
    -> Result<Vec<InstagramMedia>, ProviderError>;

    /// Finds the account's post behind `permalink` (deal post verification). `None`
    /// when it is not one of the account's recent posts.
    async fn find_media_by_permalink(
        &self,
        token: &SecretString,
        permalink: &str,
    ) -> Result<Option<InstagramMedia>, ProviderError> {
        let Some(wanted) = permalink_shortcode(permalink) else {
            return Ok(None);
        };
        Ok(self
            .fetch_media(token)
            .await?
            .into_iter()
            .find(|media| permalink_shortcode(&media.permalink).as_deref() == Some(&wanted)))
    }
}

/// The post shortcode of an Instagram permalink such as
/// `https://www.instagram.com/p/C0deAbc123x/` or `.../reel/C0deAbc123x/?igsh=…`
/// (also with a username segment before `p`). `None` for anything else.
pub fn permalink_shortcode(permalink: &str) -> Option<String> {
    let url = Url::parse(permalink.trim()).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    if host != "instagram.com" && host != "www.instagram.com" {
        return None;
    }
    let segments: Vec<&str> = url.path_segments()?.filter(|s| !s.is_empty()).collect();
    let kind = segments
        .iter()
        .position(|s| matches!(*s, "p" | "reel" | "reels" | "tv"))?;
    // At most one segment (a username) before the kind.
    if kind > 1 {
        return None;
    }
    let code = segments.get(kind + 1)?;
    let valid = (5..=64).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (valid && segments.len() == kind + 2).then(|| (*code).to_owned())
}

/// Whether `username` looks like an Instagram username (1-30 of `A-Z a-z 0-9 . _`).
pub fn is_valid_username(username: &str) -> bool {
    (1..=30).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_types() {
        for t in AccountType::ALL {
            assert_eq!(AccountType::parse(t.as_str()), Some(t));
        }
        assert_eq!(
            AccountType::parse("creator"),
            Some(AccountType::MediaCreator)
        );
        assert_eq!(AccountType::parse("other"), None);
        assert!(AccountType::Business.is_professional());
        assert!(AccountType::MediaCreator.is_professional());
        assert!(!AccountType::Personal.is_professional());
    }

    #[test]
    fn shortcodes_from_permalinks() {
        for (url, code) in [
            ("https://www.instagram.com/p/C0deAbc123x/", "C0deAbc123x"),
            ("https://www.instagram.com/reel/C0de-bc_23x", "C0de-bc_23x"),
            (
                "https://instagram.com/reels/C0deAbc123x/?igsh=abc",
                "C0deAbc123x",
            ),
            (
                "https://www.instagram.com/sana.styles/p/C0deAbc123x/",
                "C0deAbc123x",
            ),
            (
                "  https://www.instagram.com/tv/C0deAbc123x/  ",
                "C0deAbc123x",
            ),
        ] {
            assert_eq!(permalink_shortcode(url).as_deref(), Some(code), "{url}");
        }
        for bad in [
            "http://www.instagram.com/p/C0deAbc123x/",
            "https://evil.example/p/C0deAbc123x/",
            "https://www.instagram.com.evil.example/p/C0deAbc123x/",
            "https://www.instagram.com/sana.styles/",
            "https://www.instagram.com/p/",
            "https://www.instagram.com/p/ab/",
            "https://www.instagram.com/a/b/p/C0deAbc123x/",
            "https://www.instagram.com/p/C0deAbc123x/extra",
            "https://www.instagram.com/p/C0de%20bc123x/",
            "not a url",
        ] {
            assert_eq!(permalink_shortcode(bad), None, "{bad}");
        }
    }

    #[test]
    fn usernames() {
        assert!(is_valid_username("sana.styles_92"));
        assert!(!is_valid_username(""));
        assert!(!is_valid_username(&"a".repeat(31)));
        assert!(!is_valid_username("sana styles"));
        assert!(!is_valid_username("sana-styles"));
    }
}
