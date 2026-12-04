//! ISO 4217 currencies and their minor unit exponent (job requisitions spec §4, §5.5), read from
//! the committed `currencies.tsv`.
//!
//! Money is stored as an integer number of minor units of its currency: cents for USD, EUR, and
//! BRL, whole yen for JPY, thousandths of a dinar for KWD. The exponent says how many decimal
//! places separate the two; nothing converts through floating point.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::LazyLock;

/// The committed table: code, minor unit exponent.
const CURRENCIES: &str = include_str!("currencies.tsv");

/// An ISO 4217 alphabetic code from the committed table, uppercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Currency(&'static str);

impl Currency {
    /// Accepts exactly a code of the table in uppercase, such as `BRL`. Anything else is `None`.
    pub fn parse(value: &str) -> Option<Self> {
        TABLE.get_key_value(value).map(|(code, _)| Currency(code))
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }

    /// The number of decimal places of the minor unit: 2 for `USD`, 0 for `JPY`, 3 for `KWD`.
    pub fn minor_unit_exponent(self) -> u8 {
        TABLE[self.0]
    }

    /// Every code of the table, in alphabetical order.
    pub fn all() -> impl Iterator<Item = Currency> {
        TABLE.keys().map(|code| Currency(code))
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

static TABLE: LazyLock<BTreeMap<&'static str, u8>> = LazyLock::new(|| {
    let mut table = BTreeMap::new();
    for line in CURRENCIES
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let mut columns = line.split('\t');
        let (Some(code), Some(exponent), None) = (columns.next(), columns.next(), columns.next())
        else {
            panic!("currencies.tsv: malformed line {line:?}");
        };
        assert!(
            code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase()),
            "currencies.tsv: malformed code in {line:?}"
        );
        let exponent: u8 = exponent
            .parse()
            .ok()
            .filter(|exponent| *exponent <= 4)
            .unwrap_or_else(|| panic!("currencies.tsv: malformed exponent in {line:?}"));
        assert!(
            table.insert(code, exponent).is_none(),
            "currencies.tsv: {code} is listed twice"
        );
    }
    table
});

#[cfg(test)]
mod tests {
    use super::*;
    use crate::country_packs::{CountryCode, CountryPackRegistry};

    #[test]
    fn the_table_parses_and_has_the_known_exponents() {
        assert!(Currency::all().count() > 150);
        let exponent = |code: &str| Currency::parse(code).expect(code).minor_unit_exponent();
        assert_eq!(exponent("USD"), 2);
        assert_eq!(exponent("EUR"), 2);
        assert_eq!(exponent("BRL"), 2);
        assert_eq!(exponent("JPY"), 0);
        assert_eq!(exponent("KRW"), 0);
        assert_eq!(exponent("KWD"), 3);
        assert_eq!(exponent("BHD"), 3);
        assert_eq!(exponent("CLF"), 4);
    }

    #[test]
    fn only_exact_codes_of_the_table_parse() {
        for invalid in ["", "usd", "Usd", "XXX", "XAU", "US", "EURO", " BRL"] {
            assert_eq!(Currency::parse(invalid), None, "{invalid:?}");
        }
    }

    /// Every country's default currency is in the table, so a job's default currency is always
    /// valid.
    #[test]
    fn every_default_currency_is_in_the_table() {
        for country in CountryCode::all() {
            let code = CountryPackRegistry::for_country(country)
                .defaults(country)
                .currency_code;
            assert!(Currency::parse(code).is_some(), "{country}: {code}");
        }
    }
}
