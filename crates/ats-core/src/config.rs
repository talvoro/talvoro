//! Typed settings parsed once at startup from environment variables.
//!
//! Errors name the variable but never print its value, so a misconfigured secret cannot leak
//! into a log or a terminal.

use std::str::FromStr;
use std::time::Duration;

use sqlx::postgres::PgConnectOptions;

use crate::secret::Secret;

/// A missing or invalid configuration variable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("{name} is not set")]
    Missing { name: &'static str },
    #[error("{name} has an invalid value")]
    Invalid { name: &'static str },
}

/// Reads a variable from the process environment.
pub fn env_lookup(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Returns the variable's value, treating an empty value as unset.
pub fn lookup_var(lookup: &impl Fn(&str) -> Option<String>, name: &'static str) -> Option<String> {
    lookup(name).filter(|value| !value.trim().is_empty())
}

/// Returns the variable's value or [`ConfigError::Missing`].
pub fn require_var(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
) -> Result<String, ConfigError> {
    lookup_var(lookup, name).ok_or(ConfigError::Missing { name })
}

/// Parses an optional variable, falling back to `default` when it is unset.
pub fn parse_var<T: FromStr>(
    lookup: &impl Fn(&str) -> Option<String>,
    name: &'static str,
    default: T,
) -> Result<T, ConfigError> {
    match lookup_var(lookup, name) {
        None => Ok(default),
        Some(raw) => raw
            .trim()
            .parse()
            .map_err(|_| ConfigError::Invalid { name }),
    }
}

/// Parses a service base URL (`LLM_BASE_URL`, `RESEND_BASE_URL`, …): an absolute `http` or
/// `https` URL without credentials, a query, or a fragment, because callers append their paths
/// to it. Returns it without a trailing slash.
pub fn parse_base_url(raw: &str, name: &'static str) -> Result<String, ConfigError> {
    let url = reqwest::Url::parse(raw).map_err(|_| ConfigError::Invalid { name })?;
    let valid = matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if valid {
        Ok(raw.trim_end_matches('/').to_owned())
    } else {
        Err(ConfigError::Invalid { name })
    }
}

/// Parses a web origin such as `PUBLIC_ORIGIN`: an `http` or `https` URL with a host, an
/// optional port, and nothing else (no credentials, path, query, or fragment). Returns its
/// serialized form (`https://ats.example.com`, `http://127.0.0.1:3101`), the form browsers send in
/// the `Origin` header.
pub fn parse_origin(raw: &str, name: &'static str) -> Result<String, ConfigError> {
    let url = reqwest::Url::parse(raw.trim()).map_err(|_| ConfigError::Invalid { name })?;
    let valid = matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    if valid {
        Ok(url.origin().ascii_serialization())
    } else {
        Err(ConfigError::Invalid { name })
    }
}

/// Settings for the PostgreSQL connection pool.
#[derive(Debug, Clone)]
pub struct DatabaseSettings {
    /// Parsed from `DATABASE_URL`. Redacted because it holds the password.
    pub connect_options: Secret<PgConnectOptions>,
    /// `TALVORO_DB_MAX_CONNECTIONS`, default 10.
    pub max_connections: u32,
    /// `TALVORO_DB_ACQUIRE_TIMEOUT_SECS`, default 5 s.
    pub acquire_timeout: Duration,
}

impl DatabaseSettings {
    pub const DEFAULT_MAX_CONNECTIONS: u32 = 10;
    pub const DEFAULT_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);

    /// Settings with the default pool size and acquire timeout.
    pub fn new(connect_options: PgConnectOptions) -> Self {
        Self {
            connect_options: Secret::new(connect_options),
            max_connections: Self::DEFAULT_MAX_CONNECTIONS,
            acquire_timeout: Self::DEFAULT_ACQUIRE_TIMEOUT,
        }
    }

    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(env_lookup)
    }

    /// Parses the settings from any variable source (the environment, or a map in tests).
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        const URL: &str = "DATABASE_URL";
        let url = require_var(&lookup, URL)?;
        let url = url.trim();
        if !(url.starts_with("postgres://") || url.starts_with("postgresql://")) {
            return Err(ConfigError::Invalid { name: URL });
        }
        let connect_options =
            PgConnectOptions::from_str(url).map_err(|_| ConfigError::Invalid { name: URL })?;

        let max_connections = parse_var(
            &lookup,
            "TALVORO_DB_MAX_CONNECTIONS",
            Self::DEFAULT_MAX_CONNECTIONS,
        )?;
        if max_connections == 0 {
            return Err(ConfigError::Invalid {
                name: "TALVORO_DB_MAX_CONNECTIONS",
            });
        }
        let acquire_secs = parse_var(
            &lookup,
            "TALVORO_DB_ACQUIRE_TIMEOUT_SECS",
            Self::DEFAULT_ACQUIRE_TIMEOUT.as_secs(),
        )?;
        if acquire_secs == 0 {
            return Err(ConfigError::Invalid {
                name: "TALVORO_DB_ACQUIRE_TIMEOUT_SECS",
            });
        }

        Ok(Self {
            connect_options: Secret::new(connect_options),
            max_connections,
            acquire_timeout: Duration::from_secs(acquire_secs),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_are_serialized_like_browsers_send_them() {
        for (raw, origin) in [
            ("https://ats.example.com", "https://ats.example.com"),
            ("https://ATS.example.com/", "https://ats.example.com"),
            ("https://ats.example.com:443", "https://ats.example.com"),
            ("http://127.0.0.1:3101", "http://127.0.0.1:3101"),
        ] {
            assert_eq!(
                parse_origin(raw, "PUBLIC_ORIGIN").as_deref(),
                Ok(origin),
                "{raw}"
            );
        }
        for raw in [
            "ats.example.com",
            "ftp://ats.example.com",
            "https://ats.example.com/app",
            "https://user:pw@ats.example.com",
            "https://ats.example.com/?a=1",
            "https://ats.example.com/#x",
        ] {
            assert!(parse_origin(raw, "PUBLIC_ORIGIN").is_err(), "{raw}");
        }
    }
}
