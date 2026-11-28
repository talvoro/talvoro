//! Talvoro Enterprise Edition modules (Commercial License — see crates/ats-ee/LICENSE).

// Scaffold: keeps the declared architectural dependency linked until this crate uses it.
use ats_core as _;

pub fn enterprise_banner() -> &'static str {
    "Talvoro Enterprise Edition"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_enterprise_banner() {
        assert_eq!(enterprise_banner(), "Talvoro Enterprise Edition");
    }
}
