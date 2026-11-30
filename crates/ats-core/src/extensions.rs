//! The edition-specific parts of a build (ADR 0003 §5).
//!
//! A binary passes one [`Extensions`] value to the shared command-line entry of `ats-api`: the
//! Community binary passes [`Extensions::community`], and the Enterprise binary builds its own
//! value. Every route is defined once and behaves according to this value, so both builds serve
//! one API contract. The extension traits (SSO, PII masking) join this value in their slices.

/// The build's edition, reported as `edition` in `Me`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edition {
    Community,
    Enterprise,
}

impl Edition {
    /// `community` or `enterprise`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Community => "community",
            Self::Enterprise => "enterprise",
        }
    }

    /// The product name, for the startup log.
    pub fn product_name(self) -> &'static str {
        match self {
            Self::Community => "Talvoro Community Edition",
            Self::Enterprise => "Talvoro Enterprise Edition",
        }
    }
}

/// The implementations a binary composes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extensions {
    pub edition: Edition,
}

impl Extensions {
    /// The Community Edition.
    pub fn community() -> Self {
        Self {
            edition: Edition::Community,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_community_value_reports_the_community_edition() {
        let extensions = Extensions::community();
        assert_eq!(extensions.edition.as_str(), "community");
        assert_eq!(extensions.edition.product_name(), crate::edition_name());
    }
}
