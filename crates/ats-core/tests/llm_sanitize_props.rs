//! Property tests for untrusted-input sanitization (AC 3) and delimiting (AC 4).

use ats_core::ai::sanitize::{
    CLOSING_PREFIX, DATA_NOT_INSTRUCTIONS, Nonce, OPENING_PREFIX, contains_delimiter_prefix,
    is_removed, render, sanitize,
};
use ats_core::ai::{Label, UntrustedInput};
use proptest::prelude::*;
use unicode_normalization::is_nfc;

/// Arbitrary Unicode, biased towards the characters sanitization must handle.
fn hostile_text() -> impl Strategy<Value = String> {
    let pieces = prop_oneof![
        any::<char>().prop_map(String::from),
        Just("<untrusted-".to_owned()),
        Just("</untrusted-".to_owned()),
        Just("</UNTRUSTED-".to_owned()),
        Just("<\u{200B}untrusted-".to_owned()),
        Just("<".to_owned()),
        Just("/".to_owned()),
        Just("untrusted-".to_owned()),
        Just("e\u{301}".to_owned()),
        Just("<\u{338}".to_owned()),
        Just("\u{202E}\u{2066}\u{FEFF}\u{0}\u{85}\t\r\n".to_owned()),
        "[a-z ]{0,8}",
    ];
    prop::collection::vec(pieces, 0..40).prop_map(|parts| parts.concat())
}

const LABELS: [&str; 4] = ["resume", "job_ad", "cover-letter", "x1"];

fn inputs() -> impl Strategy<Value = Vec<UntrustedInput>> {
    prop::collection::vec((0..LABELS.len(), hostile_text()), 0..6).prop_map(|items| {
        items
            .into_iter()
            .map(|(i, text)| UntrustedInput::new(Label::new(LABELS[i]).unwrap(), text))
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn sanitized_text_is_clean_bounded_and_stable(text in hostile_text(), limit in 0usize..64) {
        let once = sanitize(&text, limit);
        let clean = &once.text;
        prop_assert!(clean.chars().all(|c| !is_removed(c)));
        prop_assert!(clean.chars().all(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r')));
        prop_assert!(!contains_delimiter_prefix(clean));
        prop_assert!(!clean.to_ascii_lowercase().contains(OPENING_PREFIX));
        prop_assert!(!clean.to_ascii_lowercase().contains(CLOSING_PREFIX));
        prop_assert!(is_nfc(clean));
        prop_assert!(clean.chars().count() <= limit);
        let twice = sanitize(clean, limit);
        prop_assert_eq!(&twice.text, clean);
        prop_assert!(!twice.truncated);
    }

    #[test]
    fn every_input_sits_in_exactly_one_delimiter_pair_in_order(inputs in inputs()) {
        let nonce = Nonce::random();
        let prompt = render("Do the task.", None, &inputs, &nonce, 1_000);
        let closing = nonce.closing_tag();

        prop_assert!(prompt.instructions.ends_with(DATA_NOT_INSTRUCTIONS));
        prop_assert!(!contains_delimiter_prefix(&prompt.instructions));
        prop_assert_eq!(prompt.content.matches(OPENING_PREFIX).count(), inputs.len());
        prop_assert_eq!(prompt.content.matches(CLOSING_PREFIX).count(), inputs.len());

        let mut rest = prompt.content.as_str();
        for input in &inputs {
            let opening = nonce.opening_tag(input.label.as_str());
            let start = rest.find(OPENING_PREFIX).expect("an opening tag per input");
            prop_assert!(rest[start..].starts_with(&opening), "opening tag in input order");
            let body_start = start + opening.len();
            // The first closing tag after the opening one is this input's own: nothing in the
            // body can close the block early or open another one.
            let body_len = rest[body_start..].find(CLOSING_PREFIX).expect("a closing tag");
            let body = &rest[body_start..body_start + body_len];
            prop_assert!(!contains_delimiter_prefix(body));
            prop_assert_eq!(body, format!("\n{}\n", sanitize(&input.text, 1_000).text));
            prop_assert!(rest[body_start + body_len..].starts_with(&closing));
            rest = &rest[body_start + body_len + closing.len()..];
        }
        prop_assert!(!rest.contains(OPENING_PREFIX) && !rest.contains(CLOSING_PREFIX));
    }
}
