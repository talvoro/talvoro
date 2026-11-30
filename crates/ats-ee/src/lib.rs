//! Talvoro Enterprise Edition modules (Commercial License — see crates/ats-ee/LICENSE).
//!
//! The `talvoro-ee` binary composes these modules with the Community crates. No Community crate
//! depends on this one (ADR 0003 §5).

use ats_core::extensions::{Edition, Extensions};

/// The Enterprise [`Extensions`]. The Enterprise implementations of the extension traits join it
/// in their slices.
pub fn extensions() -> Extensions {
    Extensions {
        edition: Edition::Enterprise,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_enterprise_edition() {
        let extensions = extensions();
        assert_eq!(extensions.edition, Edition::Enterprise);
        assert_eq!(
            extensions.edition.product_name(),
            "Talvoro Enterprise Edition"
        );
    }
}
