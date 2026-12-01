//! Per-organization LLM credentials (BYOK, spec §7.9): validation of a configuration, saving it
//! with its key encrypted (ADR 0003 §6), and [`DbCredentialResolver`], the
//! [`CredentialResolver`] that reads it for the LLM gateway.
//!
//! The key never leaves this module in clear except inside the [`ProviderConfig`] handed to the
//! gateway, where it is a [`Secret`]. No error or log line carries it.

use std::collections::BTreeSet;
use std::sync::Arc;

use jiff::Timestamp;
use sqlx::PgPool;

use crate::ai::{
    BoxFuture, CredentialResolver, EnvCredentialResolver, LlmError, ProviderConfig, ProviderKind,
};
use crate::business_units::FieldIssue;
use crate::config::{ConfigError, env_lookup, lookup_var, parse_base_url};
use crate::db::DbError;
use crate::ids::{OrganizationId, UserId};
use crate::repo;
use crate::repo::llm_credentials::{KeyChange, NewLlmCredentials, StoredLlmCredentials};
use crate::secret::Secret;
use crate::secrets::{self, EncryptError, SecretContext, SecretKeys};
use crate::tenancy::{SystemTx, TenantScope, TenantTx};

/// The table and column the key is stored in: part of its associated data.
pub const TABLE: &str = "llm_credentials";
pub const KEY_COLUMN: &str = "api_key_ciphertext";

/// The longest model name, in characters.
pub const MAX_MODEL_CHARS: usize = 200;
/// The longest base URL, in characters.
pub const MAX_BASE_URL_CHARS: usize = 2048;
/// The longest API key, in characters.
pub const MAX_API_KEY_CHARS: usize = 4096;

/// The providers an organization may choose: every real adapter, never the test fake.
pub const PROVIDERS: [ProviderKind; 4] = [
    ProviderKind::OpenAiCompatible,
    ProviderKind::Anthropic,
    ProviderKind::Gemini,
    ProviderKind::Ollama,
];

/// The associated data of an organization's stored key.
pub fn key_context(organization_id: OrganizationId) -> SecretContext {
    SecretContext {
        organization_id,
        table: TABLE,
        column: KEY_COLUMN,
    }
}

/// A configuration as a client submits it, before validation.
#[derive(Debug, Clone, Default)]
pub struct CredentialsInput {
    pub provider: String,
    pub base_url: Option<String>,
    pub model: String,
    pub embedding_model: Option<String>,
    /// `None` keeps the stored key.
    pub api_key: Option<Secret<String>>,
}

/// A validated configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidCredentials {
    pub provider: ProviderKind,
    pub base_url: Option<String>,
    pub model: String,
    pub embedding_model: Option<String>,
    pub api_key: Option<Secret<String>>,
}

fn issue(pointer: &'static str, code: &'static str, message: &'static str) -> FieldIssue {
    FieldIssue {
        pointer,
        code,
        message,
    }
}

fn model_name(value: &str, pointer: &'static str, issues: &mut Vec<FieldIssue>) -> Option<String> {
    let trimmed = value.trim();
    if (1..=MAX_MODEL_CHARS).contains(&trimmed.chars().count()) {
        Some(trimmed.to_owned())
    } else {
        issues.push(issue(
            pointer,
            "model.invalid_length",
            "Enter a model name of 1 to 200 characters.",
        ));
        None
    }
}

/// Trims and checks every field. An empty optional field counts as absent. No issue echoes a
/// value.
pub fn validate(input: CredentialsInput) -> Result<ValidCredentials, Vec<FieldIssue>> {
    let mut issues = Vec::new();
    let provider = match input.provider.trim().parse::<ProviderKind>() {
        Ok(kind) if PROVIDERS.contains(&kind) => Some(kind),
        _ => {
            issues.push(issue(
                "/provider",
                "provider.unknown",
                "Choose one of the supported providers.",
            ));
            None
        }
    };
    let base_url = input
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .and_then(|url| {
            let parsed = (url.chars().count() <= MAX_BASE_URL_CHARS)
                .then(|| parse_base_url(url, "base_url").ok())
                .flatten();
            if parsed.is_none() {
                issues.push(issue(
                    "/base_url",
                    "base_url.invalid",
                    "Enter an http or https URL without credentials, a query, or a fragment.",
                ));
            }
            parsed
        });
    let model = model_name(&input.model, "/model", &mut issues);
    let embedding_model = input
        .embedding_model
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .and_then(|name| model_name(name, "/embedding_model", &mut issues));
    let api_key = match input.api_key {
        None => None,
        Some(key) => {
            let trimmed = key.expose().trim();
            if (1..=MAX_API_KEY_CHARS).contains(&trimmed.chars().count()) {
                Some(Secret::new(trimmed.to_owned()))
            } else {
                issues.push(issue(
                    "/api_key",
                    "api_key.invalid_length",
                    "Enter a key of 1 to 4096 characters, or leave the field out to keep the stored key.",
                ));
                None
            }
        }
    };
    match (provider, model) {
        (Some(provider), Some(model)) if issues.is_empty() => Ok(ValidCredentials {
            provider,
            base_url,
            model,
            embedding_model,
            api_key,
        }),
        _ => Err(issues),
    }
}

/// Why a configuration was not saved. Nothing was written.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// A key must be stored and `SECRETS_ENCRYPTION_KEYS` is not set.
    #[error("secret encryption is not configured")]
    EncryptionNotConfigured,
    /// The provider needs a key, and none is submitted or stored.
    #[error("the configuration is invalid")]
    Invalid(Vec<FieldIssue>),
    #[error(transparent)]
    Encrypt(#[from] EncryptError),
    #[error(transparent)]
    Db(#[from] DbError),
}

/// The issue for a provider that needs a key when none is submitted or stored.
pub fn key_required_issue() -> FieldIssue {
    issue(
        "/api_key",
        "api_key.required",
        "This provider needs an API key.",
    )
}

/// Saves the transaction's organization's configuration. A submitted key is encrypted for this
/// organization first; without `keys` that fails with [`SaveError::EncryptionNotConfigured`]
/// before anything is written. Without a submitted key, the stored one is kept.
pub async fn save(
    tx: &mut TenantTx,
    keys: Option<&SecretKeys>,
    credentials: ValidCredentials,
    updated_by: UserId,
    now: Timestamp,
) -> Result<StoredLlmCredentials, SaveError> {
    let api_key = match &credentials.api_key {
        Some(key) => {
            let keys = keys.ok_or(SaveError::EncryptionNotConfigured)?;
            KeyChange::Replace(
                keys.encrypt(key.expose().as_bytes(), &key_context(tx.organization_id()))?,
            )
        }
        None => KeyChange::Keep,
    };
    // Serializes saves of one organization, so the "key stored" check below cannot race.
    repo::organizations::lock(tx).await?;
    if api_key == KeyChange::Keep && credentials.provider.requires_api_key() {
        let stored = repo::llm_credentials::get(tx).await?;
        if stored.and_then(|s| s.api_key_ciphertext).is_none() {
            return Err(SaveError::Invalid(vec![key_required_issue()]));
        }
    }
    let new = NewLlmCredentials {
        provider: credentials.provider,
        base_url: credentials.base_url,
        model: credentials.model,
        embedding_model: credentials.embedding_model,
        api_key,
    };
    Ok(repo::llm_credentials::save(tx, &new, updated_by, now).await?)
}

/// `LLM_CREDENTIALS_FALLBACK`: what an organization without stored credentials uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CredentialsFallback {
    /// Nothing: its gateway calls fail `NotConfigured`. The default.
    #[default]
    None,
    /// The environment configuration (`LLM_PROVIDER`, …), for single-company self-hosting.
    Env,
}

impl CredentialsFallback {
    pub const VARIABLE: &str = "LLM_CREDENTIALS_FALLBACK";

    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(env_lookup)
    }

    /// Unset, empty, or `none`: [`Self::None`]; `env`: [`Self::Env`]; anything else is invalid.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        match lookup_var(&lookup, Self::VARIABLE)
            .as_deref()
            .map(str::trim)
        {
            None | Some("none") => Ok(Self::None),
            Some("env") => Ok(Self::Env),
            Some(_) => Err(ConfigError::Invalid {
                name: Self::VARIABLE,
            }),
        }
    }
}

/// Resolves each organization's stored configuration (spec §7.9). With none stored it falls
/// back to the environment configuration only when constructed with one
/// (`LLM_CREDENTIALS_FALLBACK=env`). A stored key that does not decrypt (another
/// organization's ciphertext, a removed key, changed bytes) resolves nothing and logs an event
/// with the organization ID, never the value.
#[derive(Clone)]
pub struct DbCredentialResolver {
    pool: PgPool,
    keys: Option<Arc<SecretKeys>>,
    fallback: Option<EnvCredentialResolver>,
}

impl std::fmt::Debug for DbCredentialResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DbCredentialResolver")
            .field("keys", &self.keys)
            .field("fallback", &self.fallback.is_some())
            .finish_non_exhaustive()
    }
}

impl DbCredentialResolver {
    /// A resolver without fallback.
    pub fn new(pool: PgPool, keys: Option<Arc<SecretKeys>>) -> Self {
        Self {
            pool,
            keys,
            fallback: None,
        }
    }

    /// Uses `env` for organizations without stored credentials when `fallback` is
    /// [`CredentialsFallback::Env`].
    pub fn with_fallback(
        mut self,
        fallback: CredentialsFallback,
        env: EnvCredentialResolver,
    ) -> Self {
        self.fallback = (fallback == CredentialsFallback::Env).then_some(env);
        self
    }

    async fn resolve_stored(
        &self,
        organization_id: OrganizationId,
    ) -> Result<Option<ProviderConfig>, LlmError> {
        let mut tx = TenantTx::begin(&self.pool, &TenantScope::new(organization_id)).await?;
        let stored = repo::llm_credentials::get(&mut tx).await?;
        tx.commit().await?;
        let Some(stored) = stored else {
            return match &self.fallback {
                Some(env) => env.resolve(organization_id.as_uuid()).await,
                None => Ok(None),
            };
        };
        let api_key = match &stored.api_key_ciphertext {
            None => Secret::default(),
            Some(ciphertext) => match self.decrypt(organization_id, ciphertext) {
                Some(key) => key,
                None => return Ok(None),
            },
        };
        Ok(Some(ProviderConfig {
            provider: stored.provider,
            base_url: stored.base_url,
            model: stored.model,
            api_key,
            embedding_model: stored.embedding_model,
        }))
    }

    fn decrypt(
        &self,
        organization_id: OrganizationId,
        ciphertext: &[u8],
    ) -> Option<Secret<String>> {
        let reason = match &self.keys {
            None => "encryption_not_configured",
            Some(keys) => match keys.decrypt(ciphertext, &key_context(organization_id)) {
                Ok(plaintext) => match String::from_utf8(plaintext.expose().clone()) {
                    Ok(key) => return Some(Secret::new(key)),
                    Err(_) => "not_utf8",
                },
                Err(secrets::DecryptError::Malformed) => "malformed",
                Err(secrets::DecryptError::UnknownKey(_)) => "unknown_key_version",
                Err(secrets::DecryptError::Rejected) => "rejected",
            },
        };
        tracing::warn!(
            event = "llm_credentials.decrypt_failed",
            outcome = "failure",
            organization_id = %organization_id,
            reason,
            "the stored LLM provider key does not decrypt; the organization's LLM calls fail as not configured"
        );
        None
    }
}

impl CredentialResolver for DbCredentialResolver {
    fn resolve(
        &self,
        organization_id: uuid::Uuid,
    ) -> BoxFuture<'_, Result<Option<ProviderConfig>, LlmError>> {
        Box::pin(self.resolve_stored(OrganizationId::from_uuid(organization_id)))
    }
}

/// A stored key names a key version that `SECRETS_ENCRYPTION_KEYS` does not configure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "a stored secret needs key version {version}, which SECRETS_ENCRYPTION_KEYS does not configure"
)]
pub struct MissingKeyVersion {
    pub version: u32,
}

/// Why [`check_stored_key_versions`] failed.
#[derive(Debug, thiserror::Error)]
pub enum StoredKeyCheckError {
    #[error(transparent)]
    Missing(#[from] MissingKeyVersion),
    #[error(transparent)]
    Db(#[from] DbError),
}

const STORED_KEY_VERSIONS: &str = "\
SELECT DISTINCT substring(api_key_ciphertext FROM 1 FOR 5)
FROM llm_credentials
WHERE api_key_ciphertext IS NOT NULL";

/// System scope (ADR 0003 §1): the key versions every stored key names, across organizations.
/// Empty before the table exists. A value with an unknown layout is skipped here; it fails to
/// decrypt when it is read.
pub async fn stored_key_versions(pool: &PgPool) -> Result<BTreeSet<u32>, DbError> {
    let mut tx = SystemTx::begin(pool).await?;
    let exists: bool = sqlx::query_scalar("SELECT to_regclass('llm_credentials') IS NOT NULL")
        .fetch_one(tx.conn())
        .await?;
    let headers: Vec<Vec<u8>> = if exists {
        sqlx::query_scalar(STORED_KEY_VERSIONS)
            .fetch_all(tx.conn())
            .await?
    } else {
        Vec::new()
    };
    tx.commit().await?;
    Ok(headers
        .iter()
        .filter_map(|header| {
            let version: [u8; 4] = header.get(1..5)?.try_into().ok()?;
            (header.first() == Some(&1)).then(|| u32::from_be_bytes(version))
        })
        .collect())
}

/// The startup check of ADR 0003 §6: every key version a stored secret names is configured.
pub async fn check_stored_key_versions(
    pool: &PgPool,
    keys: Option<&SecretKeys>,
) -> Result<(), StoredKeyCheckError> {
    let configured = keys.map(SecretKeys::versions).unwrap_or_default();
    match stored_key_versions(pool)
        .await?
        .into_iter()
        .find(|version| !configured.contains(version))
    {
        Some(version) => Err(MissingKeyVersion { version }.into()),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn input(provider: &str, model: &str) -> CredentialsInput {
        CredentialsInput {
            provider: provider.to_owned(),
            model: model.to_owned(),
            ..CredentialsInput::default()
        }
    }

    #[test]
    fn a_complete_configuration_is_trimmed() {
        let valid = validate(CredentialsInput {
            provider: " anthropic ".to_owned(),
            base_url: Some(" https://llm.example.com/v1/ ".to_owned()),
            model: "  claude-x ".to_owned(),
            embedding_model: Some("   ".to_owned()),
            api_key: Some(Secret::new(" sk-planted ".to_owned())),
        })
        .unwrap();
        assert_eq!(valid.provider, ProviderKind::Anthropic);
        assert_eq!(
            valid.base_url.as_deref(),
            Some("https://llm.example.com/v1")
        );
        assert_eq!(valid.model, "claude-x");
        assert_eq!(valid.embedding_model, None);
        assert_eq!(valid.api_key.unwrap().expose(), "sk-planted");
    }

    #[test]
    fn every_invalid_field_is_reported_without_its_value() {
        let issues = validate(CredentialsInput {
            provider: "fake".to_owned(),
            base_url: Some("https://user:sk-planted@host/v1".to_owned()),
            model: String::new(),
            embedding_model: Some("e".repeat(MAX_MODEL_CHARS + 1)),
            api_key: Some(Secret::new("  ".to_owned())),
        })
        .unwrap_err();
        let codes: Vec<_> = issues.iter().map(|i| (i.pointer, i.code)).collect();
        assert_eq!(
            codes,
            [
                ("/provider", "provider.unknown"),
                ("/base_url", "base_url.invalid"),
                ("/model", "model.invalid_length"),
                ("/embedding_model", "model.invalid_length"),
                ("/api_key", "api_key.invalid_length"),
            ]
        );
        assert!(!format!("{issues:?}").contains("sk-planted"));
    }

    #[test]
    fn the_fallback_is_off_unless_set_to_env() {
        let with = |value: Option<&str>| {
            let value = value.map(str::to_owned);
            CredentialsFallback::from_lookup(move |_| value.clone())
        };
        assert_eq!(with(None), Ok(CredentialsFallback::None));
        assert_eq!(with(Some("none")), Ok(CredentialsFallback::None));
        assert_eq!(with(Some(" env ")), Ok(CredentialsFallback::Env));
        assert_eq!(
            with(Some("ENV")),
            Err(ConfigError::Invalid {
                name: "LLM_CREDENTIALS_FALLBACK"
            })
        );
    }

    proptest! {
        /// Validation accepts exactly the four real providers and a model of 1 to 200
        /// characters after trimming.
        #[test]
        fn provider_and_model_rules(
            provider in prop::sample::select(vec!["openai-compatible", "anthropic", "gemini", "ollama", "fake", "openai", ""]),
            model in "[ a-z0-9.-]{0,210}",
        ) {
            let accepted = validate(input(provider, &model)).is_ok();
            let expected = !matches!(provider, "fake" | "openai" | "")
                && (1..=MAX_MODEL_CHARS).contains(&model.trim().chars().count());
            prop_assert_eq!(accepted, expected);
        }
    }
}
