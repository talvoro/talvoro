//! Bring-your-own-key credentials (Board decision D5). Keys are never stored by this epic and
//! Talvoro never falls back to a key of its own.

use std::collections::HashMap;

use uuid::Uuid;

use crate::ai::provider::ProviderKind;
use crate::ai::{BoxFuture, LlmError};
use crate::config::{ConfigError, env_lookup, lookup_var, require_var};
use crate::secret::Secret;

/// The provider an organization uses, and how to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
    pub provider: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
    /// Redacted in `Debug` and `Display`. Empty for providers that need no key.
    pub api_key: Secret<String>,
    /// The model for embeddings; `None` when the organization has none.
    pub embedding_model: Option<String>,
}

/// Finds the provider configuration for an organization.
pub trait CredentialResolver: Send + Sync {
    /// `Ok(None)` when nothing is configured for the organization: the call then fails with
    /// [`LlmError::NotConfigured`].
    fn resolve(
        &self,
        organization_id: Uuid,
    ) -> BoxFuture<'_, Result<Option<ProviderConfig>, LlmError>>;
}

/// One configuration for every organization, read once from the environment:
/// `LLM_PROVIDER`, `LLM_BASE_URL`, `LLM_MODEL`, `LLM_API_KEY`, `LLM_EMBEDDING_MODEL`.
///
/// When `LLM_PROVIDER` is unset, nothing resolves.
#[derive(Debug, Clone)]
pub struct EnvCredentialResolver {
    config: Option<ProviderConfig>,
}

impl EnvCredentialResolver {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(env_lookup)
    }

    /// Parses the variables from any source. An unknown provider, a missing model, or a missing
    /// key for a provider that needs one is an error; the message never contains a value.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        const PROVIDER: &str = "LLM_PROVIDER";
        let Some(provider) = lookup_var(&lookup, PROVIDER) else {
            return Ok(Self { config: None });
        };
        let provider: ProviderKind = provider
            .trim()
            .parse()
            .map_err(|_| ConfigError::Invalid { name: PROVIDER })?;
        let model = require_var(&lookup, "LLM_MODEL")?.trim().to_owned();
        let api_key = if provider.requires_api_key() {
            require_var(&lookup, "LLM_API_KEY")?
        } else {
            lookup_var(&lookup, "LLM_API_KEY").unwrap_or_default()
        };
        let base_url = lookup_var(&lookup, "LLM_BASE_URL").map(|v| v.trim().to_owned());
        let embedding_model =
            lookup_var(&lookup, "LLM_EMBEDDING_MODEL").map(|v| v.trim().to_owned());
        Ok(Self {
            config: Some(ProviderConfig {
                provider,
                base_url,
                model,
                api_key: Secret::new(api_key.trim().to_owned()),
                embedding_model,
            }),
        })
    }
}

impl CredentialResolver for EnvCredentialResolver {
    fn resolve(
        &self,
        _organization_id: Uuid,
    ) -> BoxFuture<'_, Result<Option<ProviderConfig>, LlmError>> {
        let config = self.config.clone();
        Box::pin(async move { Ok(config) })
    }
}

/// Fixed configurations for tests: one default and optional per-organization entries.
#[derive(Debug, Clone, Default)]
pub struct StaticCredentialResolver {
    default: Option<ProviderConfig>,
    organizations: HashMap<Uuid, ProviderConfig>,
}

impl StaticCredentialResolver {
    /// Resolves nothing for any organization.
    pub fn none() -> Self {
        Self::default()
    }

    /// Resolves `config` for every organization.
    pub fn new(config: ProviderConfig) -> Self {
        Self {
            default: Some(config),
            organizations: HashMap::new(),
        }
    }

    /// Resolves `config` for `organization_id`, overriding the default.
    pub fn with_organization(mut self, organization_id: Uuid, config: ProviderConfig) -> Self {
        self.organizations.insert(organization_id, config);
        self
    }
}

impl CredentialResolver for StaticCredentialResolver {
    fn resolve(
        &self,
        organization_id: Uuid,
    ) -> BoxFuture<'_, Result<Option<ProviderConfig>, LlmError>> {
        let config = self
            .organizations
            .get(&organization_id)
            .or(self.default.as_ref())
            .cloned();
        Box::pin(async move { Ok(config) })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn lookup(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |name| vars.get(name).cloned()
    }

    #[tokio::test]
    async fn env_resolver_reads_one_configuration_for_every_organization() {
        let resolver = EnvCredentialResolver::from_lookup(lookup(&[
            ("LLM_PROVIDER", "openai-compatible"),
            ("LLM_BASE_URL", "http://127.0.0.1:9/v1"),
            ("LLM_MODEL", "m-1"),
            ("LLM_API_KEY", "sk-planted-key"),
            ("LLM_EMBEDDING_MODEL", "e-1"),
        ]))
        .unwrap();
        let config = resolver.resolve(Uuid::new_v4()).await.unwrap().unwrap();
        assert_eq!(config.provider, ProviderKind::OpenAiCompatible);
        assert_eq!(config.model, "m-1");
        assert_eq!(config.embedding_model.as_deref(), Some("e-1"));
        assert_eq!(config.api_key.expose(), "sk-planted-key");
        assert!(!format!("{resolver:?} {config:?}").contains("sk-planted-key"));
        assert_eq!(
            resolver.resolve(Uuid::new_v4()).await.unwrap(),
            Some(config)
        );
    }

    #[tokio::test]
    async fn env_resolver_without_a_provider_resolves_nothing() {
        let resolver = EnvCredentialResolver::from_lookup(lookup(&[])).unwrap();
        assert_eq!(resolver.resolve(Uuid::new_v4()).await.unwrap(), None);
    }

    #[test]
    fn env_resolver_rejects_bad_configuration_without_printing_values() {
        let err = EnvCredentialResolver::from_lookup(lookup(&[("LLM_PROVIDER", "secret-ish")]))
            .unwrap_err();
        assert_eq!(
            err,
            ConfigError::Invalid {
                name: "LLM_PROVIDER"
            }
        );
        assert!(!err.to_string().contains("secret-ish"));
        let err = EnvCredentialResolver::from_lookup(lookup(&[
            ("LLM_PROVIDER", "anthropic"),
            ("LLM_MODEL", "m"),
        ]))
        .unwrap_err();
        assert_eq!(
            err,
            ConfigError::Missing {
                name: "LLM_API_KEY"
            }
        );
        assert!(
            EnvCredentialResolver::from_lookup(lookup(&[
                ("LLM_PROVIDER", "ollama"),
                ("LLM_MODEL", "m"),
            ]))
            .is_ok(),
            "Ollama needs no key"
        );
    }

    #[tokio::test]
    async fn static_resolver_prefers_the_organization_entry() {
        let config = |model: &str| ProviderConfig {
            provider: ProviderKind::Fake,
            base_url: None,
            model: model.to_owned(),
            api_key: Secret::default(),
            embedding_model: None,
        };
        let org = Uuid::new_v4();
        let resolver = StaticCredentialResolver::new(config("default"))
            .with_organization(org, config("special"));
        assert_eq!(
            resolver.resolve(org).await.unwrap().unwrap().model,
            "special"
        );
        assert_eq!(
            resolver
                .resolve(Uuid::new_v4())
                .await
                .unwrap()
                .unwrap()
                .model,
            "default"
        );
        assert_eq!(
            StaticCredentialResolver::none().resolve(org).await.unwrap(),
            None
        );
    }
}
