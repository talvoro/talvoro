//! AC 3 (EIN prefixes and SSN ranges) and AC 7 (an SSN is never shown).

use proptest::prelude::*;

use super::*;

fn us() -> CountryCode {
    CountryCode::parse("US").unwrap()
}

fn validate(kind: TaxIdKind, input: &str) -> Result<TaxId, TaxIdError> {
    UsPack.validate_tax_id(us(), kind, input)
}

/// The prefixes the IRS never assigned, written out here rather than derived from the data file.
const UNASSIGNED_EIN_PREFIXES: [u32; 17] = [
    0, 7, 8, 9, 17, 18, 19, 28, 29, 49, 69, 70, 78, 79, 89, 96, 97,
];

fn ssn_is_excluded(area: u32, group: u32, serial: u32) -> bool {
    area == 0 || area == 666 || area >= 900 || group == 0 || serial == 0
}

#[test]
fn the_prefix_list_is_every_two_digit_prefix_but_the_unassigned_ones() {
    let expected: Vec<String> = (0..100)
        .filter(|p| !UNASSIGNED_EIN_PREFIXES.contains(p))
        .map(|p| format!("{p:02}"))
        .collect();
    assert_eq!(*ASSIGNED_EIN_PREFIXES, expected);
}

proptest! {
    /// Every well-formed EIN passes exactly when its prefix is assigned; an unassigned prefix is
    /// `InvalidValue`.
    #[test]
    fn ein_prefixes(prefix in 0u32..100, rest in 0u32..10_000_000) {
        let digits = format!("{prefix:02}{rest:07}");
        let result = validate(TaxIdKind::EIN, &digits);
        if UNASSIGNED_EIN_PREFIXES.contains(&prefix) {
            prop_assert_eq!(result.unwrap_err(), TaxIdError::InvalidValue);
        } else {
            let ein = result.unwrap();
            prop_assert_eq!(ein.normalized(), digits.as_str());
            prop_assert_eq!(ein.formatted(), format!("{prefix:02}-{rest:07}"));
            prop_assert_eq!(validate(TaxIdKind::EIN, ein.formatted()).unwrap(), ein);
        }
    }

    /// Every well-formed SSN passes exactly when its area, group, and serial are allowed.
    #[test]
    fn ssn_ranges(area in 0u32..1000, group in 0u32..100, serial in 0u32..10_000) {
        let digits = format!("{area:03}{group:02}{serial:04}");
        let result = validate(TaxIdKind::SSN, &digits);
        if ssn_is_excluded(area, group, serial) {
            prop_assert_eq!(result.unwrap_err(), TaxIdError::InvalidValue);
        } else {
            let ssn = result.unwrap();
            prop_assert_eq!(ssn.normalized(), digits.as_str());
            prop_assert_eq!(ssn.formatted(), format!("{area:03}-{group:02}-{serial:04}"));
            prop_assert_eq!(validate(TaxIdKind::SSN, ssn.formatted()).unwrap(), ssn);
        }
    }

    /// Excluded values, generated directly so that each exclusion is exercised on every run.
    #[test]
    fn every_excluded_ssn_part_is_invalid_value(
        part in 0usize..5,
        area in 1u32..900,
        group in 1u32..100,
        serial in 1u32..10_000,
        high_area in 900u32..1000,
    ) {
        let (area, group, serial) = match part {
            0 => (0, group, serial),
            1 => (666, group, serial),
            2 => (high_area, group, serial),
            3 => (area, 0, serial),
            _ => (area, group, 0),
        };
        let digits = format!("{area:03}{group:02}{serial:04}");
        prop_assert_eq!(validate(TaxIdKind::SSN, &digits).unwrap_err(), TaxIdError::InvalidValue);
    }

    /// AC 7: an SSN's digits never appear in `Debug` or `Display`.
    #[test]
    fn an_ssn_is_never_shown(area in 1u32..900, group in 1u32..100, serial in 1u32..10_000) {
        prop_assume!(area != 666);
        let ssn = validate(TaxIdKind::SSN, &format!("{area:03}-{group:02}-{serial:04}")).unwrap();
        for shown in [format!("{ssn:?}"), format!("{ssn}"), format!("{ssn:#?}")] {
            prop_assert!(!shown.chars().any(|c| c.is_ascii_digit()), "{}", shown);
        }
    }
}

#[test]
fn malformed_values_are_invalid_format() {
    for input in [
        "",
        "12345678",
        "1234567890",
        "12-345678A",
        "12_3456789",
        "\u{661}23456789",
    ] {
        assert_eq!(
            validate(TaxIdKind::EIN, input).unwrap_err(),
            TaxIdError::InvalidFormat,
            "{input:?}"
        );
        assert_eq!(
            validate(TaxIdKind::SSN, input).unwrap_err(),
            TaxIdError::InvalidFormat,
            "{input:?}"
        );
    }
}

#[test]
fn an_ein_is_shown() {
    let ein = validate(TaxIdKind::EIN, "12 3456789").unwrap();
    assert_eq!(ein.to_string(), "12-3456789");
    assert!(format!("{ein:?}").contains("123456789"));
}

#[test]
fn kinds_of_other_packs_are_unsupported() {
    assert_eq!(
        validate(TaxIdKind::CPF, "52998224725").unwrap_err(),
        TaxIdError::UnsupportedKind
    );
    let br = CountryCode::parse("BR").unwrap();
    assert_eq!(
        UsPack
            .validate_tax_id(br, TaxIdKind::EIN, "123456789")
            .unwrap_err(),
        TaxIdError::UnsupportedKind
    );
}
