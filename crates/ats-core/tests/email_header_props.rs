//! Spec §6 S6, AC 2 and AC 3: header injection and invalid recipients are rejected when the
//! value is constructed, so no sender (and no connection) ever sees them.

use ats_core::email::{
    EmailError, EmailTag, IdempotencyKey, MAX_RECIPIENTS, MAX_SUBJECT_CHARS, Mailbox, OutboundEmail,
};
use proptest::prelude::*;

fn key() -> IdempotencyKey {
    IdempotencyKey::new("invite-1").unwrap()
}

fn one_recipient() -> Vec<Mailbox> {
    vec![Mailbox::new("ana@example.com").unwrap()]
}

/// Any text with at least one CR or LF somewhere in it.
fn with_line_break() -> impl Strategy<Value = String> {
    (
        ".{0,40}",
        prop::sample::select(vec!["\r", "\n", "\r\n"]),
        ".{0,40}",
    )
        .prop_map(|(head, brk, tail)| format!("{head}{brk}{tail}"))
}

proptest! {
    /// AC 2: a subject containing CR or LF is `InvalidHeader`.
    #[test]
    fn a_subject_with_a_line_break_is_an_invalid_header(subject in with_line_break()) {
        let err = OutboundEmail::new(one_recipient(), subject, "body", key()).unwrap_err();
        prop_assert_eq!(err, EmailError::InvalidHeader);
    }

    /// AC 2: a display name containing CR or LF is `InvalidHeader`.
    #[test]
    fn a_display_name_with_a_line_break_is_an_invalid_header(name in with_line_break()) {
        let err = Mailbox::with_name("ana@example.com", &name).unwrap_err();
        prop_assert_eq!(err, EmailError::InvalidHeader);
    }

    /// The idempotency key and tags are header values too.
    #[test]
    fn other_header_values_with_a_line_break_are_invalid(value in with_line_break()) {
        prop_assert_eq!(IdempotencyKey::new(&value).unwrap_err(), EmailError::InvalidHeader);
        prop_assert_eq!(EmailTag::new("kind", &value).unwrap_err(), EmailError::InvalidHeader);
        prop_assert_eq!(EmailTag::new(&value, "x").unwrap_err(), EmailError::InvalidHeader);
    }

    /// An address with a line break is never a valid address.
    #[test]
    fn an_address_with_a_line_break_is_rejected(local in "[a-z]{1,10}", brk in prop::sample::select(vec!["\r", "\n"])) {
        let address = format!("{local}{brk}@example.com");
        prop_assert!(Mailbox::new(&address).is_err());
        let address = format!("{local}@exa{brk}mple.com");
        prop_assert!(Mailbox::new(&address).is_err());
    }

    /// Subjects and names without control characters are accepted unchanged.
    #[test]
    fn plain_subjects_and_names_are_kept(subject in "[^\\p{Cc}]{0,200}", name in "[^\\p{Cc}]{1,60}") {
        let email = OutboundEmail::new(one_recipient(), subject.clone(), "body", key()).unwrap();
        prop_assert_eq!(email.subject(), subject.as_str());
        let mailbox = Mailbox::with_name("ana@example.com", &name).unwrap();
        prop_assert_eq!(mailbox.display_name(), Some(name.as_str()));
    }
}

#[test]
fn a_subject_over_998_characters_is_an_invalid_header() {
    let at_limit = "é".repeat(MAX_SUBJECT_CHARS);
    assert!(OutboundEmail::new(one_recipient(), at_limit, "body", key()).is_ok());
    let over = "a".repeat(MAX_SUBJECT_CHARS + 1);
    assert_eq!(
        OutboundEmail::new(one_recipient(), over, "body", key()).unwrap_err(),
        EmailError::InvalidHeader
    );
}

/// AC 3: invalid addresses.
#[test]
fn invalid_addresses_are_rejected() {
    for bad in [
        "",
        "ana",
        "ana@",
        "@example.com",
        "ana@@example.com",
        "ana example@example.com",
        "Ana <ana@example.com>",
        "ana@example.com\0",
        "ana@exa mple.com",
    ] {
        assert_eq!(
            Mailbox::new(bad).unwrap_err(),
            EmailError::InvalidAddress,
            "{bad:?}"
        );
    }
    let long_local = format!("{}@example.com", "a".repeat(250));
    assert_eq!(
        Mailbox::new(&long_local).unwrap_err(),
        EmailError::InvalidAddress
    );
    assert_eq!(
        Mailbox::new("ana@example.com").unwrap().address(),
        "ana@example.com"
    );
}

/// AC 3: zero recipients and more than 50 recipients.
#[test]
fn the_recipient_count_is_one_to_fifty() {
    assert_eq!(
        OutboundEmail::new(vec![], "Hi", "body", key()).unwrap_err(),
        EmailError::InvalidAddress
    );
    let many = |n: usize| -> Vec<Mailbox> {
        (0..n)
            .map(|i| Mailbox::new(&format!("user{i}@example.com")).unwrap())
            .collect()
    };
    assert!(OutboundEmail::new(many(MAX_RECIPIENTS), "Hi", "body", key()).is_ok());
    assert_eq!(
        OutboundEmail::new(many(MAX_RECIPIENTS + 1), "Hi", "body", key()).unwrap_err(),
        EmailError::InvalidAddress
    );
}

#[test]
fn idempotency_keys_and_tags_are_bounded_printable_ascii() {
    assert_eq!(
        IdempotencyKey::new("").unwrap_err(),
        EmailError::InvalidHeader
    );
    assert_eq!(
        IdempotencyKey::new(&"k".repeat(257)).unwrap_err(),
        EmailError::InvalidHeader
    );
    assert_eq!(
        IdempotencyKey::new("has space").unwrap_err(),
        EmailError::InvalidHeader
    );
    assert_eq!(
        IdempotencyKey::new("café-key").unwrap_err(),
        EmailError::InvalidHeader
    );
    assert_eq!(
        IdempotencyKey::new("invite:42/7").unwrap().as_str(),
        "invite:42/7"
    );
    assert!(EmailTag::new("kind", "candidate_invite-2").is_ok());
    assert_eq!(
        EmailTag::new("kind", "a b").unwrap_err(),
        EmailError::InvalidHeader
    );
    assert_eq!(
        EmailTag::new("", "x").unwrap_err(),
        EmailError::InvalidHeader
    );
}

/// `Debug` never shows an address, a name, the subject, or a body.
#[test]
fn debug_output_is_redacted() {
    let to = Mailbox::with_name("ana.souza@example.com", "Ana Souza").unwrap();
    let email = OutboundEmail::new(
        vec![to.clone()],
        "Interview on Monday",
        "TEXT-BODY-MARK",
        key(),
    )
    .unwrap()
    .with_html_body("<p>HTML-BODY-MARK</p>")
    .with_reply_to(Mailbox::new("recruiter@example.com").unwrap());
    let debug = format!("{email:?} {email:#?} {to:?} {to:#?}");
    for mark in [
        "ana.souza",
        "Ana Souza",
        "recruiter@",
        "Interview",
        "TEXT-BODY-MARK",
        "HTML-BODY-MARK",
    ] {
        assert!(!debug.contains(mark), "{mark} leaked: {debug}");
    }
    assert!(debug.contains("invite-1"), "{debug}");
}
