//! Gateway errors. No variant carries prompt text, output text, or a key, and every `Display`
//! is fixed text plus numbers, so an error is always safe to log.

use std::time::Duration;

use jiff::Timestamp;

use crate::db::DbError;

/// Every way a gateway call can fail.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// The organization's token budget for this month cannot cover the reservation. Raised
    /// before the provider is contacted.
    #[error("the organization's LLM token budget is exhausted")]
    BudgetExhausted {
        /// The first instant of the next budget window (the next UTC month).
        resets_at: Timestamp,
        /// The time from the failed call until `resets_at`, for the `Retry-After` header.
        retry_after: Duration,
    },
    /// The organization used every call of the current one-minute window. Raised before the
    /// provider is contacted.
    #[error("the organization's LLM rate limit is reached")]
    RateLimited { retry_after: Duration },
    /// The rendered prompt is larger than the configured input limit, in estimated tokens.
    #[error("the LLM input is larger than the limit of {limit} tokens")]
    InputTooLarge { limit: u64 },
    /// No provider credentials resolve for the organization, or no adapter is installed for
    /// the configured provider. Nothing was contacted.
    #[error("no LLM provider is configured")]
    NotConfigured,
    /// The provider rejected the key.
    #[error("the LLM provider rejected the credentials")]
    AuthenticationFailed,
    /// The provider rate-limited the call (transient).
    #[error("the LLM provider rate-limited the request")]
    ProviderRateLimited { retry_after: Option<Duration> },
    /// The provider is unreachable or failed on its side (transient).
    #[error("the LLM provider is unavailable")]
    ProviderUnavailable,
    /// The provider did not answer within the request timeout (transient).
    #[error("the LLM provider did not answer in time")]
    Timeout,
    /// Any other refusal by the provider.
    #[error("the LLM provider refused the request with status {status}")]
    ProviderRejected { status: u16 },
    /// The answer did not satisfy the schema, even after the repair attempt.
    #[error("the LLM output does not match the schema")]
    SchemaViolation,
    /// The provider cannot do what was asked, for example embeddings.
    #[error("the LLM provider does not support {capability}")]
    Unsupported { capability: &'static str },
    /// The usage store (budget and rate counters) failed.
    #[error("the LLM usage store failed")]
    Storage(#[from] DbError),
}

impl LlmError {
    /// Failures the gateway retries (at most twice, with backoff).
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            Self::ProviderRateLimited { .. } | Self::ProviderUnavailable | Self::Timeout
        )
    }

    /// The stable outcome name written to usage records and logs.
    pub fn outcome(&self) -> crate::ai::UsageOutcome {
        use crate::ai::UsageOutcome as O;
        match self {
            Self::BudgetExhausted { .. } => O::BudgetExhausted,
            Self::RateLimited { .. } => O::RateLimited,
            Self::InputTooLarge { .. } => O::InputTooLarge,
            Self::NotConfigured => O::NotConfigured,
            Self::AuthenticationFailed => O::AuthenticationFailed,
            Self::ProviderRateLimited { .. } => O::ProviderRateLimited,
            Self::ProviderUnavailable => O::ProviderUnavailable,
            Self::Timeout => O::Timeout,
            Self::ProviderRejected { .. } => O::ProviderRejected,
            Self::SchemaViolation => O::SchemaViolation,
            Self::Unsupported { .. } => O::Unsupported,
            Self::Storage(_) => O::StorageFailed,
        }
    }
}

impl From<sqlx::Error> for LlmError {
    fn from(err: sqlx::Error) -> Self {
        Self::Storage(err.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_is_fixed_text() {
        let err = LlmError::from(sqlx::Error::Protocol(
            "host db.internal value secret".into(),
        ));
        assert_eq!(err.to_string(), "the LLM usage store failed");
        assert_eq!(
            LlmError::ProviderRejected { status: 400 }.to_string(),
            "the LLM provider refused the request with status 400"
        );
    }

    #[test]
    fn only_provider_hiccups_are_transient() {
        assert!(LlmError::Timeout.is_transient());
        assert!(LlmError::ProviderUnavailable.is_transient());
        assert!(LlmError::ProviderRateLimited { retry_after: None }.is_transient());
        assert!(!LlmError::AuthenticationFailed.is_transient());
        assert!(!LlmError::SchemaViolation.is_transient());
        assert!(
            !LlmError::RateLimited {
                retry_after: Duration::ZERO
            }
            .is_transient()
        );
    }
}
