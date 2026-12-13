//! Instagram API with Instagram Login (SPEC §8).
//!
//! - authorize: `https://www.instagram.com/oauth/authorize` (scope `instagram_business_basic`)
//! - code exchange: `POST https://api.instagram.com/oauth/access_token`
//! - long-lived token / refresh: `https://graph.instagram.com/access_token` and
//!   `/refresh_access_token`
//! - profile and media: `https://graph.instagram.com/{version}/me` and `/me/media`
//!
//! Every call has a timeout. Errors never contain tokens or request URLs (which carry
//! the token as a query parameter).

use std::time::Duration;

use async_trait::async_trait;
use reqwest::{Client, RequestBuilder, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use url::Url;

use super::{
    AccountType, InstagramMedia, InstagramProfile, InstagramProvider, InstagramToken, MEDIA_LIMIT,
    MediaType, SCOPE,
};
use crate::error::ProviderError;

const PROFILE_FIELDS: &str = "user_id,username,name,account_type,profile_picture_url,followers_count,follows_count,media_count,biography";
const MEDIA_FIELDS: &str =
    "id,permalink,media_type,thumbnail_url,media_url,caption,timestamp,like_count,comments_count";
/// Responses larger than this are refused (real ones are a few KiB).
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
/// Instagram error codes that mean "try again later" (throttling, temporary outage).
const RETRYABLE_CODES: [i64; 6] = [1, 2, 4, 17, 32, 613];

/// Settings for [`LiveInstagramProvider`].
#[derive(Clone)]
pub struct LiveInstagramConfig {
    pub app_id: String,
    pub app_secret: SecretString,
    /// Must exactly match the redirect URI registered in the Meta app.
    pub redirect_uri: Url,
    /// Graph API version, e.g. `v23.0`.
    pub graph_version: String,
    /// `https://www.instagram.com` (overridable for tests).
    pub authorize_base: Url,
    /// `https://api.instagram.com`.
    pub api_base: Url,
    /// `https://graph.instagram.com`.
    pub graph_base: Url,
    /// Per-request timeout (connect + response).
    pub timeout: Duration,
}

impl std::fmt::Debug for LiveInstagramConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveInstagramConfig")
            .field("app_id", &self.app_id)
            .field("redirect_uri", &self.redirect_uri.as_str())
            .field("graph_version", &self.graph_version)
            .finish_non_exhaustive()
    }
}

impl LiveInstagramConfig {
    /// Production endpoints with a 10s timeout.
    pub fn new(
        app_id: String,
        app_secret: SecretString,
        redirect_uri: Url,
        graph_version: String,
    ) -> Result<Self, ProviderError> {
        let parse = |raw: &str| {
            Url::parse(raw)
                .map_err(|e| ProviderError::InvalidResponse(format!("bad base URL: {e}")))
        };
        Ok(Self {
            app_id,
            app_secret,
            redirect_uri,
            graph_version,
            authorize_base: parse("https://www.instagram.com")?,
            api_base: parse("https://api.instagram.com")?,
            graph_base: parse("https://graph.instagram.com")?,
            timeout: Duration::from_secs(10),
        })
    }

    /// Points every endpoint at `base` (tests with a local mock server).
    #[must_use]
    pub fn with_base_url(mut self, base: &Url) -> Self {
        self.authorize_base = base.clone();
        self.api_base = base.clone();
        self.graph_base = base.clone();
        self
    }
}

/// Talks to the real Instagram API.
#[derive(Debug, Clone)]
pub struct LiveInstagramProvider {
    http: Client,
    config: LiveInstagramConfig,
}

impl LiveInstagramProvider {
    pub fn new(config: LiveInstagramConfig) -> Result<Self, ProviderError> {
        let http = Client::builder()
            .timeout(config.timeout)
            .connect_timeout(config.timeout.min(Duration::from_secs(5)))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("CollabSeal/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| ProviderError::Unavailable(format!("HTTP client: {}", e.without_url())))?;
        Ok(Self { http, config })
    }

    fn endpoint(base: &Url, path: &str) -> Result<Url, ProviderError> {
        base.join(path)
            .map_err(|e| ProviderError::InvalidResponse(format!("bad endpoint `{path}`: {e}")))
    }

    fn graph(&self, path: &str) -> Result<Url, ProviderError> {
        Self::endpoint(
            &self.config.graph_base,
            &format!("{}/{path}", self.config.graph_version),
        )
    }

    /// Sends `request` and decodes a successful JSON body; maps failures.
    async fn call<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
        what: &'static str,
    ) -> Result<T, ProviderError> {
        let response = request
            .send()
            .await
            .map_err(|e| transport_error(what, &e))?;
        let status = response.status();
        if response
            .content_length()
            .is_some_and(|len| len > MAX_RESPONSE_BYTES as u64)
        {
            return Err(ProviderError::InvalidResponse(format!(
                "{what}: response too large"
            )));
        }
        let body = response
            .bytes()
            .await
            .map_err(|e| transport_error(what, &e))?;
        if body.len() > MAX_RESPONSE_BYTES {
            return Err(ProviderError::InvalidResponse(format!(
                "{what}: response too large"
            )));
        }
        if !status.is_success() {
            return Err(api_error(what, status, &body));
        }
        serde_json::from_slice(&body)
            .map_err(|e| ProviderError::InvalidResponse(format!("{what}: {e}")))
    }
}

#[async_trait]
impl InstagramProvider for LiveInstagramProvider {
    fn authorize_url(&self, state: &str) -> Url {
        let mut url = self.config.authorize_base.clone();
        url.set_path("/oauth/authorize");
        url.query_pairs_mut()
            .append_pair("client_id", &self.config.app_id)
            .append_pair("redirect_uri", self.config.redirect_uri.as_str())
            .append_pair("response_type", "code")
            .append_pair("scope", SCOPE)
            .append_pair("state", state);
        url
    }

    async fn exchange_code(&self, code: &str) -> Result<InstagramToken, ProviderError> {
        // Instagram appends `#_` to the code in the redirect; it is not part of it.
        let code = code.trim().trim_end_matches("#_");
        let url = Self::endpoint(&self.config.api_base, "oauth/access_token")?;
        let request = self.http.post(url).form(&[
            ("client_id", self.config.app_id.as_str()),
            ("client_secret", self.config.app_secret.expose_secret()),
            ("grant_type", "authorization_code"),
            ("redirect_uri", self.config.redirect_uri.as_str()),
            ("code", code),
        ]);
        let response: CodeExchange = self.call(request, "code exchange").await?;
        let token = match response {
            CodeExchange::Wrapped { data } => data.into_iter().next().ok_or_else(|| {
                ProviderError::InvalidResponse("code exchange: empty `data`".into())
            })?,
            CodeExchange::Flat(token) => token,
        };
        Ok(InstagramToken {
            access_token: SecretString::from(token.access_token),
            user_id: token.user_id.as_ref().and_then(id_string),
            expires_in: Some(Duration::from_hours(1)),
        })
    }

    async fn long_lived_token(
        &self,
        short_lived: &SecretString,
    ) -> Result<InstagramToken, ProviderError> {
        let url = Self::endpoint(&self.config.graph_base, "access_token")?;
        let request = self.http.get(url).query(&[
            ("grant_type", "ig_exchange_token"),
            ("client_secret", self.config.app_secret.expose_secret()),
            ("access_token", short_lived.expose_secret()),
        ]);
        let response: LongLived = self.call(request, "long-lived token").await?;
        Ok(response.into_token())
    }

    async fn refresh_token(&self, token: &SecretString) -> Result<InstagramToken, ProviderError> {
        let url = Self::endpoint(&self.config.graph_base, "refresh_access_token")?;
        let request = self.http.get(url).query(&[
            ("grant_type", "ig_refresh_token"),
            ("access_token", token.expose_secret()),
        ]);
        let response: LongLived = self.call(request, "token refresh").await?;
        Ok(response.into_token())
    }

    async fn fetch_profile(&self, token: &SecretString) -> Result<InstagramProfile, ProviderError> {
        let request = self.http.get(self.graph("me")?).query(&[
            ("fields", PROFILE_FIELDS),
            ("access_token", token.expose_secret()),
        ]);
        let raw: RawProfile = self.call(request, "profile").await?;
        raw.into_profile()
    }

    async fn fetch_media(
        &self,
        token: &SecretString,
    ) -> Result<Vec<InstagramMedia>, ProviderError> {
        let limit = MEDIA_LIMIT.to_string();
        let request = self.http.get(self.graph("me/media")?).query(&[
            ("fields", MEDIA_FIELDS),
            ("limit", limit.as_str()),
            ("access_token", token.expose_secret()),
        ]);
        let page: MediaPage = self.call(request, "media").await?;
        let mut media: Vec<InstagramMedia> = page
            .data
            .into_iter()
            .filter_map(RawMedia::into_media)
            .collect();
        media.sort_by_key(|m| std::cmp::Reverse(m.posted_at));
        media.truncate(MEDIA_LIMIT);
        Ok(media)
    }
}

// ---------------------------------------------------------------- wire types

#[derive(Deserialize)]
#[serde(untagged)]
enum CodeExchange {
    /// Newer shape: `{"data": [{"access_token", "user_id", "permissions"}]}`.
    Wrapped { data: Vec<ShortLived> },
    /// Documented shape: `{"access_token", "user_id", "permissions"}`.
    Flat(ShortLived),
}

#[derive(Deserialize)]
struct ShortLived {
    access_token: String,
    #[serde(default)]
    user_id: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct LongLived {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
}

impl LongLived {
    fn into_token(self) -> InstagramToken {
        InstagramToken {
            access_token: SecretString::from(self.access_token),
            user_id: None,
            expires_in: self.expires_in.map(Duration::from_secs),
        }
    }
}

#[derive(Deserialize)]
struct RawProfile {
    #[serde(default)]
    user_id: Option<serde_json::Value>,
    #[serde(default)]
    id: Option<serde_json::Value>,
    username: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    account_type: Option<String>,
    #[serde(default)]
    profile_picture_url: Option<String>,
    #[serde(default)]
    followers_count: Option<u64>,
    #[serde(default)]
    follows_count: Option<u64>,
    #[serde(default)]
    media_count: Option<u64>,
    #[serde(default)]
    biography: Option<String>,
}

impl RawProfile {
    fn into_profile(self) -> Result<InstagramProfile, ProviderError> {
        let user_id = self
            .user_id
            .as_ref()
            .and_then(id_string)
            .or_else(|| self.id.as_ref().and_then(id_string))
            .ok_or_else(|| ProviderError::InvalidResponse("profile: missing user_id".into()))?;
        let username = self.username.trim().to_ascii_lowercase();
        if !super::is_valid_username(&username) {
            return Err(ProviderError::InvalidResponse(
                "profile: invalid username".into(),
            ));
        }
        Ok(InstagramProfile {
            user_id,
            username,
            name: self.name.filter(|n| !n.trim().is_empty()),
            // Without a type we can't confirm a professional account.
            account_type: self
                .account_type
                .as_deref()
                .and_then(AccountType::parse)
                .unwrap_or(AccountType::Personal),
            profile_picture_url: self
                .profile_picture_url
                .filter(|u| u.starts_with("https://")),
            followers_count: self.followers_count.unwrap_or(0),
            follows_count: self.follows_count.unwrap_or(0),
            media_count: self.media_count.unwrap_or(0),
            biography: self.biography.filter(|b| !b.trim().is_empty()),
        })
    }
}

#[derive(Deserialize)]
struct MediaPage {
    #[serde(default)]
    data: Vec<RawMedia>,
}

#[derive(Deserialize)]
struct RawMedia {
    id: String,
    #[serde(default)]
    permalink: Option<String>,
    #[serde(default)]
    media_type: Option<String>,
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    media_url: Option<String>,
    #[serde(default)]
    caption: Option<String>,
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    like_count: Option<u64>,
    #[serde(default)]
    comments_count: Option<u64>,
}

impl RawMedia {
    /// Skips items we can't use (no permalink, unknown type, unreadable date).
    fn into_media(self) -> Option<InstagramMedia> {
        let media_type = MediaType::parse(self.media_type.as_deref()?)?;
        let posted_at = parse_timestamp(self.timestamp.as_deref()?)?;
        let thumbnail_url = match media_type {
            MediaType::Video => self.thumbnail_url.or(self.media_url),
            MediaType::Image | MediaType::CarouselAlbum => self.media_url.or(self.thumbnail_url),
        };
        Some(InstagramMedia {
            id: self.id,
            permalink: self.permalink?,
            media_type,
            thumbnail_url,
            caption: self.caption.map(|c| c.chars().take(2_200).collect()),
            posted_at,
            like_count: self.like_count.unwrap_or(0),
            comments_count: self.comments_count.unwrap_or(0),
        })
    }
}

/// Instagram sends `2026-11-20T10:00:00+0000`; RFC 3339 is accepted too.
fn parse_timestamp(raw: &str) -> Option<OffsetDateTime> {
    let instagram = format_description!(
        "[year]-[month]-[day]T[hour]:[minute]:[second][offset_hour sign:mandatory][offset_minute]"
    );
    OffsetDateTime::parse(raw, &instagram)
        .or_else(|_| OffsetDateTime::parse(raw, &Rfc3339))
        .ok()
}

/// Ids come as JSON numbers or strings.
fn id_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) if !s.is_empty() => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Network-level failure (connect, timeout, reading the body). The URL is dropped:
/// it carries the access token.
fn transport_error(what: &str, error: &reqwest::Error) -> ProviderError {
    let kind = if error.is_timeout() {
        "timed out"
    } else if error.is_connect() {
        "could not connect"
    } else {
        "request failed"
    };
    ProviderError::Unavailable(format!("{what}: {kind}"))
}

/// An error response. Instagram uses `{"error": {"message", "type", "code"}}` on the
/// Graph API and `{"error_type", "code", "error_message"}` on the OAuth endpoint.
fn api_error(what: &str, status: StatusCode, body: &[u8]) -> ProviderError {
    #[derive(Deserialize, Default)]
    struct Envelope {
        #[serde(default)]
        error: Option<GraphError>,
        #[serde(default)]
        error_type: Option<String>,
        #[serde(default)]
        error_message: Option<String>,
        #[serde(default)]
        code: Option<i64>,
    }
    #[derive(Deserialize, Default)]
    struct GraphError {
        #[serde(default)]
        message: Option<String>,
        #[serde(rename = "type", default)]
        kind: Option<String>,
        #[serde(default)]
        code: Option<i64>,
    }

    let envelope: Envelope = serde_json::from_slice(body).unwrap_or_default();
    let (kind, message, code) = match envelope.error {
        Some(e) => (e.kind, e.message, e.code),
        None => (envelope.error_type, envelope.error_message, envelope.code),
    };
    let message: String = message
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let summary = format!(
        "{what}: HTTP {} {} {}",
        status.as_u16(),
        kind.as_deref().unwrap_or("error"),
        message
    );
    let summary = summary.trim_end().to_owned();
    if status == StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
        || code.is_some_and(|c| RETRYABLE_CODES.contains(&c))
    {
        ProviderError::Unavailable(summary)
    } else if status.is_client_error() {
        ProviderError::Rejected(summary)
    } else {
        ProviderError::InvalidResponse(summary)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_string, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const TOKEN: &str = "IGQVJ-secret-token";

    async fn setup() -> (MockServer, LiveInstagramProvider) {
        let server = MockServer::start().await;
        let base = Url::parse(&server.uri()).unwrap();
        let mut config = LiveInstagramConfig::new(
            "1234567890".into(),
            SecretString::from("app-secret"),
            Url::parse("https://collabseal.com/api/v1/auth/instagram/callback").unwrap(),
            "v23.0".into(),
        )
        .unwrap()
        .with_base_url(&base);
        config.timeout = Duration::from_millis(500);
        (server, LiveInstagramProvider::new(config).unwrap())
    }

    fn secret(s: &str) -> SecretString {
        SecretString::from(s)
    }

    #[tokio::test]
    async fn authorize_url_has_the_documented_parameters() {
        let config = LiveInstagramConfig::new(
            "1234567890".into(),
            secret("app-secret"),
            Url::parse("https://collabseal.com/api/v1/auth/instagram/callback").unwrap(),
            "v23.0".into(),
        )
        .unwrap();
        let provider = LiveInstagramProvider::new(config).unwrap();
        let url = provider.authorize_url("abc");
        assert_eq!(
            url.as_str(),
            "https://www.instagram.com/oauth/authorize?client_id=1234567890&redirect_uri=https%3A%2F%2Fcollabseal.com%2Fapi%2Fv1%2Fauth%2Finstagram%2Fcallback&response_type=code&scope=instagram_business_basic&state=abc"
        );
        assert!(!format!("{provider:?}").contains("app-secret"));
    }

    #[tokio::test]
    async fn exchanges_the_code() {
        let (server, provider) = setup().await;
        Mock::given(method("POST"))
            .and(path("/oauth/access_token"))
            .and(body_string(
                "client_id=1234567890&client_secret=app-secret&grant_type=authorization_code\
                 &redirect_uri=https%3A%2F%2Fcollabseal.com%2Fapi%2Fv1%2Fauth%2Finstagram%2Fcallback\
                 &code=the-code",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "short-token",
                "user_id": 17_841_400_000_000_123_u64,
                "permissions": ["instagram_business_basic"]
            })))
            .expect(1)
            .mount(&server)
            .await;
        let token = provider.exchange_code("the-code#_").await.unwrap();
        assert_eq!(token.access_token.expose_secret(), "short-token");
        assert_eq!(token.user_id.as_deref(), Some("17841400000000123"));
    }

    #[tokio::test]
    async fn accepts_the_wrapped_code_exchange_shape() {
        let (server, provider) = setup().await;
        Mock::given(method("POST"))
            .and(path("/oauth/access_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [{"access_token": "short-token", "user_id": "42", "permissions": "instagram_business_basic"}]
            })))
            .mount(&server)
            .await;
        let token = provider.exchange_code("c").await.unwrap();
        assert_eq!(token.user_id.as_deref(), Some("42"));
    }

    #[tokio::test]
    async fn rejected_codes_map_to_rejected() {
        let (server, provider) = setup().await;
        Mock::given(method("POST"))
            .and(path("/oauth/access_token"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error_type": "OAuthException",
                "code": 400,
                "error_message": "This authorization code has been used"
            })))
            .mount(&server)
            .await;
        let err = provider.exchange_code("used").await.unwrap_err();
        let ProviderError::Rejected(message) = err else {
            panic!("expected Rejected, got {err:?}");
        };
        assert!(message.contains("OAuthException"), "{message}");
        assert!(message.contains("has been used"), "{message}");
    }

    #[tokio::test]
    async fn exchanges_for_a_long_lived_token_and_refreshes_it() {
        let (server, provider) = setup().await;
        Mock::given(method("GET"))
            .and(path("/access_token"))
            .and(query_param("grant_type", "ig_exchange_token"))
            .and(query_param("client_secret", "app-secret"))
            .and(query_param("access_token", "short-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "long-token", "token_type": "bearer", "expires_in": 5_183_944
            })))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/refresh_access_token"))
            .and(query_param("grant_type", "ig_refresh_token"))
            .and(query_param("access_token", "long-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "refreshed-token", "token_type": "bearer", "expires_in": 5_184_000
            })))
            .expect(1)
            .mount(&server)
            .await;
        let long = provider
            .long_lived_token(&secret("short-token"))
            .await
            .unwrap();
        assert_eq!(long.access_token.expose_secret(), "long-token");
        assert_eq!(long.expires_in, Some(Duration::from_secs(5_183_944)));
        let refreshed = provider.refresh_token(&long.access_token).await.unwrap();
        assert_eq!(refreshed.access_token.expose_secret(), "refreshed-token");
        assert_eq!(refreshed.expires_in, Some(Duration::from_hours(1440)));
    }

    #[tokio::test]
    async fn fetches_the_profile() {
        let (server, provider) = setup().await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("fields", PROFILE_FIELDS))
            .and(query_param("access_token", TOKEN))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "user_id": "17841400000000123",
                "id": "998877",
                "username": "Sana.Styles",
                "name": "Sana Khan",
                "account_type": "MEDIA_CREATOR",
                "profile_picture_url": "https://scontent.cdninstagram.com/p.jpg",
                "followers_count": 12_400,
                "follows_count": 310,
                "media_count": 214,
                "biography": "Lahore"
            })))
            .mount(&server)
            .await;
        let profile = provider.fetch_profile(&secret(TOKEN)).await.unwrap();
        assert_eq!(
            profile,
            InstagramProfile {
                user_id: "17841400000000123".into(),
                username: "sana.styles".into(),
                name: Some("Sana Khan".into()),
                account_type: AccountType::MediaCreator,
                profile_picture_url: Some("https://scontent.cdninstagram.com/p.jpg".into()),
                followers_count: 12_400,
                follows_count: 310,
                media_count: 214,
                biography: Some("Lahore".into()),
            }
        );
    }

    #[tokio::test]
    async fn profile_without_an_account_type_counts_as_personal() {
        let (server, provider) = setup().await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({"id": "1", "username": "someone"})),
            )
            .mount(&server)
            .await;
        let profile = provider.fetch_profile(&secret(TOKEN)).await.unwrap();
        assert_eq!(profile.account_type, AccountType::Personal);
        assert_eq!(profile.user_id, "1");
        assert_eq!(profile.followers_count, 0);
    }

    #[tokio::test]
    async fn fetches_media_newest_first_and_skips_unusable_items() {
        let (server, provider) = setup().await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me/media"))
            .and(query_param("fields", MEDIA_FIELDS))
            .and(query_param("limit", "25"))
            .and(query_param("access_token", TOKEN))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "data": [
                    {
                        "id": "1", "permalink": "https://www.instagram.com/p/AAAAAAAAAAA/",
                        "media_type": "IMAGE", "media_url": "https://cdn/1.jpg",
                        "caption": "older", "timestamp": "2026-11-20T10:00:00+0000",
                        "like_count": 120, "comments_count": 4
                    },
                    {
                        "id": "2", "permalink": "https://www.instagram.com/reel/BBBBBBBBBBB/",
                        "media_type": "VIDEO", "media_url": "https://cdn/2.mp4",
                        "thumbnail_url": "https://cdn/2.jpg",
                        "timestamp": "2026-11-25T08:30:00+0000"
                    },
                    {"id": "3", "media_type": "IMAGE", "timestamp": "2026-11-26T08:30:00+0000"},
                    {"id": "4", "permalink": "https://www.instagram.com/p/C/", "media_type": "STORY",
                     "timestamp": "2026-11-26T08:30:00+0000"},
                    {"id": "5", "permalink": "https://www.instagram.com/p/D/", "media_type": "IMAGE",
                     "timestamp": "yesterday"}
                ],
                "paging": {"cursors": {"before": "x", "after": "y"}}
            })))
            .mount(&server)
            .await;
        let media = provider.fetch_media(&secret(TOKEN)).await.unwrap();
        assert_eq!(media.len(), 2);
        assert_eq!(media[0].id, "2");
        assert_eq!(media[0].media_type, MediaType::Video);
        assert_eq!(media[0].thumbnail_url.as_deref(), Some("https://cdn/2.jpg"));
        assert_eq!(media[0].like_count, 0, "hidden like counts default to 0");
        assert_eq!(media[1].thumbnail_url.as_deref(), Some("https://cdn/1.jpg"));
        assert_eq!(
            media[1].posted_at,
            time::macros::datetime!(2026-11-20 10:00 UTC)
        );
        assert_eq!(media[1].comments_count, 4);

        // Permalink verification uses the same list.
        let found = provider
            .find_media_by_permalink(
                &secret(TOKEN),
                "https://www.instagram.com/reel/BBBBBBBBBBB/?igsh=1",
            )
            .await
            .unwrap();
        assert_eq!(found.map(|m| m.id).as_deref(), Some("2"));
        let missing = provider
            .find_media_by_permalink(&secret(TOKEN), "https://www.instagram.com/p/ZZZZZZZZZZZ/")
            .await
            .unwrap();
        assert!(missing.is_none());
    }

    #[tokio::test]
    async fn maps_api_errors() {
        let (server, provider) = setup().await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("access_token", "expired"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": {"message": "Error validating access token", "type": "OAuthException", "code": 190}
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("access_token", "throttled"))
            .respond_with(ResponseTemplate::new(400).set_body_json(json!({
                "error": {"message": "Application request limit reached", "type": "OAuthException", "code": 4}
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("access_token", "down"))
            .respond_with(ResponseTemplate::new(503).set_body_string("<html>oops</html>"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("access_token", "garbled"))
            .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v23.0/me"))
            .and(query_param("access_token", "slow"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"id": "1", "username": "x"}))
                    .set_delay(Duration::from_secs(3)),
            )
            .mount(&server)
            .await;

        let expired = provider
            .fetch_profile(&secret("expired"))
            .await
            .unwrap_err();
        assert!(
            matches!(&expired, ProviderError::Rejected(m) if m.contains("validating")),
            "{expired:?}"
        );
        let throttled = provider
            .fetch_profile(&secret("throttled"))
            .await
            .unwrap_err();
        assert!(
            matches!(throttled, ProviderError::Unavailable(_)),
            "{throttled:?}"
        );
        let down = provider.fetch_profile(&secret("down")).await.unwrap_err();
        assert!(matches!(down, ProviderError::Unavailable(_)), "{down:?}");
        let garbled = provider
            .fetch_profile(&secret("garbled"))
            .await
            .unwrap_err();
        assert!(
            matches!(garbled, ProviderError::InvalidResponse(_)),
            "{garbled:?}"
        );
        let slow = provider.fetch_profile(&secret("slow")).await.unwrap_err();
        assert!(
            matches!(&slow, ProviderError::Unavailable(m) if m.contains("timed out")),
            "{slow:?}"
        );
        // Tokens never leak into errors (reqwest errors would include the URL).
        for (error, token) in [(expired, "expired"), (slow, "slow")] {
            let text = format!("{error} {error:?}");
            assert!(!text.contains("access_token"), "{text}");
            assert!(!text.contains(token), "{text}");
        }
    }

    #[tokio::test]
    async fn unreachable_server_is_unavailable() {
        let mut config = LiveInstagramConfig::new(
            "1".into(),
            secret("s"),
            Url::parse("https://collabseal.com/cb").unwrap(),
            "v23.0".into(),
        )
        .unwrap()
        .with_base_url(&Url::parse("http://127.0.0.1:1").unwrap());
        config.timeout = Duration::from_millis(500);
        let provider = LiveInstagramProvider::new(config).unwrap();
        let err = provider.fetch_profile(&secret(TOKEN)).await.unwrap_err();
        assert!(matches!(err, ProviderError::Unavailable(_)), "{err:?}");
        assert!(!format!("{err:?}").contains(TOKEN));
    }

    #[test]
    fn parses_instagram_timestamps() {
        assert_eq!(
            parse_timestamp("2026-11-20T10:00:00+0000"),
            Some(time::macros::datetime!(2026-11-20 10:00 UTC))
        );
        assert_eq!(
            parse_timestamp("2026-11-20T15:00:00+0500"),
            Some(time::macros::datetime!(2026-11-20 10:00 UTC))
        );
        assert_eq!(
            parse_timestamp("2026-11-20T10:00:00Z"),
            Some(time::macros::datetime!(2026-11-20 10:00 UTC))
        );
        assert_eq!(parse_timestamp("nope"), None);
    }
}
