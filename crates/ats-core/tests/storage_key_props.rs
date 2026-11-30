//! Spec §6 S3, AC 8: `ObjectKey` accepts only the documented grammar, and every key belongs to
//! exactly one organization.
//!
//! Grammar: 1 to 512 bytes of `a-z A-Z 0-9 / - _ .`; `/`-separated segments, none of them
//! empty, `.`, or `..` (so no leading or trailing `/`).

use ats_core::storage::{KeyError, ObjectKey};
use proptest::prelude::*;
use uuid::Uuid;

/// The grammar, written independently of the implementation.
fn matches_grammar(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 512
        && key.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
}

fn organization() -> impl Strategy<Value = Uuid> {
    any::<u128>().prop_map(Uuid::from_u128)
}

/// Strings close to the grammar, so both outcomes are frequent.
fn near_grammar() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-zA-Z0-9._/-]{0,40}",
        "[a-z./]{0,12}",
        any::<String>(),
        "[a-z]{1,8}(/(\\.|\\.\\.|[a-z]{0,3})){0,3}",
        "[a-z]{500,520}",
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn every_accepted_key_matches_the_grammar_and_its_organization(
        organization_id in organization(),
        namespace in near_grammar(),
        id in near_grammar(),
    ) {
        let raw = format!("orgs/{}/{namespace}/{id}", organization_id.hyphenated());
        match ObjectKey::for_organization(organization_id, &namespace, &id) {
            Ok(key) => {
                prop_assert!(matches_grammar(key.as_str()), "{:?}", key);
                prop_assert_eq!(key.as_str(), raw.as_str());
                prop_assert!(key.belongs_to(organization_id));
                prop_assert!(!key.belongs_to(Uuid::from_u128(organization_id.as_u128() ^ 1)));
                prop_assert!(!namespace.contains('/'));
            }
            Err(_) => prop_assert!(namespace.contains('/') || !matches_grammar(&raw), "{:?}", raw),
        }
    }
}

#[test]
fn each_documented_rejection() {
    let org = Uuid::nil();
    for (namespace, id, error) in [
        ("resumes", "..", KeyError::Segment),
        ("resumes", ".", KeyError::Segment),
        ("resumes", "a/../b", KeyError::Segment),
        ("resumes", "a//b", KeyError::Segment),
        ("resumes", "", KeyError::Segment),
        ("resumes", "a/", KeyError::Segment),
        ("", "a", KeyError::Segment),
        ("..", "a", KeyError::Segment),
        ("res/umes", "a", KeyError::Namespace),
        ("resumes", "my cv.pdf", KeyError::Character),
        ("resumes", "cv%2F..", KeyError::Character),
        ("resumes", "r\u{e9}sum\u{e9}.pdf", KeyError::Character),
        ("resumes", "a\\b", KeyError::Character),
    ] {
        assert_eq!(
            ObjectKey::for_organization(org, namespace, id),
            Err(error),
            "{namespace:?} {id:?}"
        );
    }
    // orgs/ + 36 + / + 7 + / = 50 bytes of prefix.
    let fits = "a".repeat(512 - 50);
    assert_eq!(
        ObjectKey::for_organization(org, "resumes", &fits).map(|k| k.as_str().len()),
        Ok(512)
    );
    assert_eq!(
        ObjectKey::for_organization(org, "resumes", &format!("{fits}a")),
        Err(KeyError::Length)
    );
}
