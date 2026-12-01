//! Instagram login + profile data. Only the mock exists in Phase 0; the live
//! implementation (Instagram API with Instagram Login) arrives with creator auth.

use async_trait::async_trait;
use secrecy::{ExposeSecret, SecretString};
use url::Url;

use crate::error::ProviderError;

/// Short- or long-lived user access token returned by the OAuth code exchange.
#[derive(Debug)]
pub struct InstagramToken {
    pub access_token: SecretString,
    pub user_id: String,
    pub expires_in_secs: Option<u64>,
}

/// Public profile data we need to list a creator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstagramProfile {
    pub user_id: String,
    pub username: String,
    pub account_type: Option<String>,
    pub followers_count: Option<u64>,
    pub media_count: Option<u64>,
}

#[async_trait]
pub trait InstagramProvider: Send + Sync + 'static {
    /// URL to send the creator to so they can approve access.
    fn authorize_url(&self, redirect_uri: &Url, state: &str) -> Url;

    /// Exchanges the OAuth `code` from the redirect for an access token.
    async fn exchange_code(
        &self,
        code: &str,
        redirect_uri: &Url,
    ) -> Result<InstagramToken, ProviderError>;

    async fn fetch_profile(&self, token: &SecretString) -> Result<InstagramProfile, ProviderError>;
}

/// Deterministic fake used in development and tests: approval is instant and
/// every code starting with `mock` succeeds.
#[derive(Debug, Clone, Copy, Default)]
pub struct MockInstagramProvider;

const MOCK_TOKEN_PREFIX: &str = "mock-ig-token:";

#[async_trait]
impl InstagramProvider for MockInstagramProvider {
    fn authorize_url(&self, redirect_uri: &Url, state: &str) -> Url {
        let mut url = redirect_uri.clone();
        url.query_pairs_mut()
            .append_pair("code", "mock-code")
            .append_pair("state", state);
        url
    }

    async fn exchange_code(
        &self,
        code: &str,
        _redirect_uri: &Url,
    ) -> Result<InstagramToken, ProviderError> {
        if !code.starts_with("mock") {
            return Err(ProviderError::Rejected("invalid authorization code".into()));
        }
        Ok(InstagramToken {
            access_token: SecretString::from(format!("{MOCK_TOKEN_PREFIX}{code}")),
            user_id: "17841400000000000".into(),
            expires_in_secs: Some(60 * 24 * 60 * 60),
        })
    }

    async fn fetch_profile(&self, token: &SecretString) -> Result<InstagramProfile, ProviderError> {
        if !token.expose_secret().starts_with(MOCK_TOKEN_PREFIX) {
            return Err(ProviderError::Rejected("invalid access token".into()));
        }
        Ok(InstagramProfile {
            user_id: "17841400000000000".into(),
            username: "mock.creator".into(),
            account_type: Some("CREATOR".into()),
            followers_count: Some(12_400),
            media_count: Some(87),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_flow_round_trips() {
        let provider = MockInstagramProvider;
        let redirect = Url::parse("http://localhost:3000/auth/instagram/callback").unwrap();
        let url = provider.authorize_url(&redirect, "abc 123");
        assert_eq!(
            url.as_str(),
            "http://localhost:3000/auth/instagram/callback?code=mock-code&state=abc+123"
        );

        let token = provider
            .exchange_code("mock-code", &redirect)
            .await
            .unwrap();
        let profile = provider.fetch_profile(&token.access_token).await.unwrap();
        assert_eq!(profile.username, "mock.creator");

        assert!(
            provider
                .exchange_code("real-code", &redirect)
                .await
                .is_err()
        );
    }
}
