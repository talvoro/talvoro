//! Talvoro Community Edition core domain crate (AGPL-3.0).

pub mod ai;
pub mod config;
pub mod db;
pub mod email;
pub mod secret;
pub mod storage;
#[cfg(feature = "test-support")]
pub mod testing;

pub fn edition_name() -> &'static str {
    "Talvoro Community Edition"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_community_edition_name() {
        assert_eq!(edition_name(), "Talvoro Community Edition");
    }
}
