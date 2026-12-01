/// Errors returned by third-party provider adapters (Instagram, payments).
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The caller supplied something the provider rejected (bad OAuth code, unknown reference…).
    #[error("rejected by provider: {0}")]
    Rejected(String),
    /// The provider failed or could not be reached; usually worth retrying.
    #[error("provider unavailable: {0}")]
    Unavailable(String),
    /// The provider responded with something we could not understand.
    #[error("unexpected provider response: {0}")]
    InvalidResponse(String),
}
