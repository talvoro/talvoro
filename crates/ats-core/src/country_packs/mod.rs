//! Country codes and the regional defaults of each country (spec §8).
//!
//! This is the data the Country Pack engine builds on: every officially assigned ISO 3166-1
//! alpha-2 code with its default ISO 4217 currency and distance unit, read from the committed
//! `countries.tsv`. The `CountryPack` trait and the per-region packs (tax IDs) come with the
//! Country Pack slice; no country rule lives outside `country_packs/`.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

/// The committed table: code, currency, distance unit.
const COUNTRIES: &str = include_str!("countries.tsv");

/// A distance unit shown to users of a business unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DistanceUnit {
    Km,
    Mi,
}

impl DistanceUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Km => "km",
            Self::Mi => "mi",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "km" => Some(Self::Km),
            "mi" => Some(Self::Mi),
            _ => None,
        }
    }
}

/// A country's defaults for a new business unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionalDefaults {
    /// ISO 4217 alphabetic code.
    pub currency_code: &'static str,
    pub distance_unit: DistanceUnit,
}

/// An officially assigned ISO 3166-1 alpha-2 code, uppercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountryCode(&'static str);

impl CountryCode {
    /// Accepts exactly an assigned code in uppercase, such as `BR`. Anything else is `None`.
    pub fn parse(value: &str) -> Option<Self> {
        TABLE
            .get_key_value(value)
            .map(|(code, _)| CountryCode(code))
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// The country's default currency and distance unit.
    pub fn defaults(self) -> RegionalDefaults {
        TABLE[self.0]
    }

    /// Every assigned code, in alphabetical order.
    pub fn all() -> impl Iterator<Item = CountryCode> {
        TABLE.keys().map(|code| CountryCode(code))
    }
}

impl fmt::Display for CountryCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

static TABLE: LazyLock<BTreeMap<&'static str, RegionalDefaults>> = LazyLock::new(|| {
    COUNTRIES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut columns = line.split('\t');
            let (Some(code), Some(currency_code), Some(unit), None) = (
                columns.next(),
                columns.next(),
                columns.next(),
                columns.next(),
            ) else {
                panic!("countries.tsv: malformed line {line:?}");
            };
            let distance_unit = DistanceUnit::parse(unit)
                .unwrap_or_else(|| panic!("countries.tsv: unknown distance unit in {line:?}"));
            (
                code,
                RegionalDefaults {
                    currency_code,
                    distance_unit,
                },
            )
        })
        .collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_has_every_assigned_code_once_and_well_formed() {
        let rows: Vec<&str> = COUNTRIES
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .collect();
        assert_eq!(rows.len(), 249, "ISO 3166-1 assigns 249 alpha-2 codes");
        assert_eq!(TABLE.len(), rows.len(), "a code is listed twice");
        for code in CountryCode::all() {
            let code = code.as_str();
            assert!(
                code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase()),
                "{code}"
            );
            let currency = TABLE[code].currency_code;
            assert!(
                currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()),
                "{code}: {currency}"
            );
        }
    }

    #[test]
    fn defaults_match_the_spec_examples() {
        let defaults = |code| CountryCode::parse(code).expect(code).defaults();
        assert_eq!(defaults("US").currency_code, "USD");
        assert_eq!(defaults("US").distance_unit, DistanceUnit::Mi);
        assert_eq!(defaults("BR").currency_code, "BRL");
        assert_eq!(defaults("BR").distance_unit, DistanceUnit::Km);
        assert_eq!(defaults("BG").currency_code, "EUR");
        assert_eq!(defaults("PL").currency_code, "PLN");
        assert_eq!(defaults("GB").distance_unit, DistanceUnit::Mi);
        assert_eq!(defaults("LR").distance_unit, DistanceUnit::Mi);
        assert_eq!(defaults("MM").distance_unit, DistanceUnit::Mi);
        assert_eq!(defaults("DE").distance_unit, DistanceUnit::Km);
    }

    #[test]
    fn only_exact_assigned_codes_parse() {
        for invalid in ["br", "Br", "XX", "BRA", "", " BR", "ZZ", "UK"] {
            assert!(CountryCode::parse(invalid).is_none(), "{invalid:?}");
        }
    }
}
