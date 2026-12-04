//! The `us` pack: the United States (spec §8).
//!
//! - EIN (organization): 9 digits, `XX-XXXXXXX`. The 2-digit prefix must be one the IRS assigns
//!   (`ein_prefixes.txt`). EIN has no check digit.
//! - SSN (person): 9 digits, `XXX-XX-XXXX`. The area is not `000`, `666`, or `900`–`999`, the
//!   group is not `00`, and the serial is not `0000`. SSN has no check digit.

mod privacy;

use std::sync::LazyLock;

use super::privacy::PrivacyProfile;
use super::{
    ContractType, CountryCode, CountryPack, PackId, TaxId, TaxIdError, TaxIdKind, TaxIdSubject,
};

#[cfg(test)]
mod tests;

impl TaxIdKind {
    /// United States Employer Identification Number.
    pub const EIN: TaxIdKind = TaxIdKind::new("ein", "EIN", TaxIdSubject::Organization);
    /// United States Social Security Number.
    pub const SSN: TaxIdKind = TaxIdKind::new("ssn", "SSN", TaxIdSubject::Person);
}

static COUNTRIES: [CountryCode; 1] = [CountryCode("US")];
static KINDS: [TaxIdKind; 2] = [TaxIdKind::EIN, TaxIdKind::SSN];

/// The committed list of assigned EIN prefixes.
const EIN_PREFIXES: &str = include_str!("ein_prefixes.txt");

static ASSIGNED_EIN_PREFIXES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    EIN_PREFIXES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .inspect(|prefix| {
            assert!(
                prefix.len() == 2 && prefix.bytes().all(|b| b.is_ascii_digit()),
                "ein_prefixes.txt: malformed line {prefix:?}"
            );
        })
        .collect()
});

/// The contract types of a US job (job requisitions spec §6.1). A new type is one more line.
static CONTRACT_TYPES: [ContractType; 5] = [
    ContractType {
        id: "full_time",
        label: "Full-time employee",
    },
    ContractType {
        id: "part_time",
        label: "Part-time employee",
    },
    ContractType {
        id: "temporary",
        label: "Temporary employee",
    },
    ContractType {
        id: "contractor",
        label: "Independent contractor (1099)",
    },
    ContractType {
        id: "internship",
        label: "Internship",
    },
];

/// The committed ISO 3166-2 subdivision list (job requisitions spec §5.5).
const SUBDIVISIONS_FILE: &str = include_str!("subdivisions.tsv");

static SUBDIVISIONS: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| super::subdivision_list("us/subdivisions.tsv", SUBDIVISIONS_FILE, &COUNTRIES));

pub(super) struct UsPack;

impl CountryPack for UsPack {
    fn id(&self) -> PackId {
        PackId("us")
    }

    fn countries(&self) -> &'static [CountryCode] {
        &COUNTRIES
    }

    fn privacy_profile(&self, _country: CountryCode) -> PrivacyProfile {
        privacy::privacy_profile()
    }

    fn contract_types(&self, country: CountryCode) -> &'static [ContractType] {
        if COUNTRIES.contains(&country) {
            &CONTRACT_TYPES
        } else {
            &[]
        }
    }

    fn subdivisions(&self, country: CountryCode) -> &'static [&'static str] {
        super::subdivisions_in(&SUBDIVISIONS, country)
    }

    fn tax_id_kinds(&self, country: CountryCode) -> &'static [TaxIdKind] {
        if COUNTRIES.contains(&country) {
            &KINDS
        } else {
            &[]
        }
    }

    fn validate_tax_id(
        &self,
        country: CountryCode,
        kind: TaxIdKind,
        input: &str,
    ) -> Result<TaxId, TaxIdError> {
        if !self.tax_id_kinds(country).contains(&kind) {
            return Err(TaxIdError::UnsupportedKind);
        }
        let digits = nine_digits(input)?;
        let formatted = if kind == TaxIdKind::EIN {
            validate_ein(&digits)?;
            format!("{}-{}", &digits[..2], &digits[2..])
        } else {
            validate_ssn(&digits)?;
            format!("{}-{}-{}", &digits[..3], &digits[3..5], &digits[5..])
        };
        Ok(TaxId::new(kind, country, digits, formatted))
    }
}

/// The normalized input when it is exactly 9 ASCII digits.
fn nine_digits(input: &str) -> Result<String, TaxIdError> {
    let normalized = super::normalize_tax_id(input);
    if normalized.len() == 9 && normalized.bytes().all(|b| b.is_ascii_digit()) {
        Ok(normalized)
    } else {
        Err(TaxIdError::InvalidFormat)
    }
}

fn validate_ein(digits: &str) -> Result<(), TaxIdError> {
    if ASSIGNED_EIN_PREFIXES.contains(&&digits[..2]) {
        Ok(())
    } else {
        Err(TaxIdError::InvalidValue)
    }
}

fn validate_ssn(digits: &str) -> Result<(), TaxIdError> {
    let area = &digits[..3];
    let group = &digits[3..5];
    let serial = &digits[5..];
    if area == "000" || area == "666" || area.starts_with('9') || group == "00" || serial == "0000"
    {
        Err(TaxIdError::InvalidValue)
    } else {
        Ok(())
    }
}
