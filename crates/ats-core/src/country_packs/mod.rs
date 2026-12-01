//! The Country Pack engine (spec §8).
//!
//! Country-specific rules live in one directory per pack (`us/`, `eu/`, `br/`, `generic/`), and
//! nowhere else (REL-06). This module holds what every pack shares:
//!
//! - [`CountryCode`] and the regional defaults of every officially assigned ISO 3166-1 alpha-2
//!   code, read from the committed `countries.tsv`. That table is the single source of the
//!   currency and distance defaults: the packs and `bootstrap` both read it.
//! - The [`CountryPack`] trait and the [`CountryPackRegistry`], which resolves every country to
//!   exactly one pack, the generic pack being the fallback.
//! - [`TaxId`], [`TaxIdKind`], and [`TaxIdError`], the result of validating a tax ID.
//! - [`privacy`]: consent purposes, notices, and the [`PrivacyProfile`] each pack states, with
//!   the rule that combines two of them.
//!
//! Adding a pack is adding a directory and one line in [`PACKS`].

mod br;
mod eu;
mod generic;
pub mod privacy;
mod tax_id;
#[cfg(test)]
mod test_support;
mod us;

pub use privacy::{
    Notice, NoticeKind, NoticeLocale, NoticeValues, Notices, PrivacyProfile, Purpose,
    RetentionRule, RightsDeadlines,
};
pub use tax_id::{TaxId, TaxIdError, TaxIdKind, TaxIdSubject, normalize_tax_id};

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

    /// The country's row of `countries.tsv`. Callers outside the engine ask the country's pack
    /// ([`CountryPack::defaults`]).
    fn table_defaults(self) -> RegionalDefaults {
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

/// The ID of a country pack, such as `us` or `generic`. It is the pack's directory name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackId(&'static str);

impl PackId {
    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for PackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// The rules of one region: which countries it covers, their defaults, and their tax IDs.
pub trait CountryPack: Send + Sync {
    /// The pack's ID, such as `us`, `eu`, `br`, or `generic`.
    fn id(&self) -> PackId;

    /// The countries this pack covers. Every assigned code is covered by exactly one pack.
    fn countries(&self) -> &'static [CountryCode];

    /// The default currency and distance unit of a new business unit in `country`.
    fn defaults(&self, country: CountryCode) -> RegionalDefaults {
        country.table_defaults()
    }

    /// The tax ID kinds used in `country`, the organization kind first. Empty for a country
    /// this pack does not cover.
    fn tax_id_kinds(&self, country: CountryCode) -> &'static [TaxIdKind];

    /// Validates and normalizes a tax ID of `kind` in `country`. A kind that `country` does not
    /// use, or a country this pack does not cover, is [`TaxIdError::UnsupportedKind`].
    fn validate_tax_id(
        &self,
        country: CountryCode,
        kind: TaxIdKind,
        input: &str,
    ) -> Result<TaxId, TaxIdError>;

    /// The privacy profile of `country` (consent and privacy spec §6.2): consent notices,
    /// rights deadlines, retention, legal hold, and talent pool validity. The values live in the
    /// pack's directory (REL-06). The packs of this release use one profile for all their
    /// countries.
    fn privacy_profile(&self, country: CountryCode) -> PrivacyProfile;

    /// The kind of tax ID an organization (a business unit) has in `country`, if any.
    fn organization_tax_id_kind(&self, country: CountryCode) -> Option<TaxIdKind> {
        self.tax_id_kinds(country)
            .iter()
            .copied()
            .find(|kind| kind.subject() == TaxIdSubject::Organization)
    }
}

/// Every pack. The generic pack is last: it covers every country no other pack covers.
static PACKS: [&dyn CountryPack; 4] =
    [&us::UsPack, &eu::EuPack, &br::BrPack, &generic::GenericPack];

/// Resolves a country to its pack.
pub struct CountryPackRegistry;

impl CountryPackRegistry {
    /// Every pack, the generic pack last.
    pub fn packs() -> &'static [&'static dyn CountryPack] {
        &PACKS
    }

    /// The pack that covers `country`, or the generic pack.
    pub fn for_country(country: CountryCode) -> &'static dyn CountryPack {
        dedicated_packs()
            .iter()
            .copied()
            .find(|pack| pack.countries().contains(&country))
            .unwrap_or(&generic::GenericPack)
    }

    /// The privacy profile of `country`, from its pack.
    pub fn privacy_profile(country: CountryCode) -> PrivacyProfile {
        Self::for_country(country).privacy_profile(country)
    }

    /// Validates a tax ID with the pack of `country`.
    pub fn validate_tax_id(
        country: CountryCode,
        kind: TaxIdKind,
        input: &str,
    ) -> Result<TaxId, TaxIdError> {
        Self::for_country(country).validate_tax_id(country, kind, input)
    }
}

/// Whether `code` is the ISO 4217 currency of at least one country in the committed table. A
/// business unit may use any of them, whatever its country (spec §5.2).
pub fn is_known_currency(code: &str) -> bool {
    TABLE
        .values()
        .any(|defaults| defaults.currency_code == code)
}

/// Every pack except the generic one.
fn dedicated_packs() -> &'static [&'static dyn CountryPack] {
    &PACKS[..PACKS.len() - 1]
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
    fn known_currencies_are_the_table_currencies() {
        for code in ["USD", "EUR", "BRL", "PLN", "GBP", "JPY"] {
            assert!(is_known_currency(code), "{code}");
        }
        for code in ["", "usd", "XXX", "US", "EURO"] {
            assert!(!is_known_currency(code), "{code}");
        }
    }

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
        let defaults = |code| CountryCode::parse(code).expect(code).table_defaults();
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

    /// AC 6: every assigned code resolves to exactly one pack, and the registry finds it.
    #[test]
    fn every_assigned_code_resolves_to_exactly_one_pack() {
        for code in CountryCode::all() {
            let covering: Vec<PackId> = CountryPackRegistry::packs()
                .iter()
                .filter(|pack| pack.countries().contains(&code))
                .map(|pack| pack.id())
                .collect();
            assert_eq!(covering.len(), 1, "{code}: {covering:?}");
            assert_eq!(
                CountryPackRegistry::for_country(code).id(),
                covering[0],
                "{code}"
            );
        }
        let total: usize = CountryPackRegistry::packs()
            .iter()
            .map(|pack| pack.countries().len())
            .sum();
        assert_eq!(total, 249);
    }

    #[test]
    fn packs_list_only_assigned_codes_and_their_directories() {
        let ids: Vec<&str> = CountryPackRegistry::packs()
            .iter()
            .map(|pack| pack.id().as_str())
            .collect();
        assert_eq!(ids, ["us", "eu", "br", "generic"]);
        for pack in CountryPackRegistry::packs() {
            for code in pack.countries() {
                assert_eq!(
                    CountryCode::parse(code.as_str()),
                    Some(*code),
                    "{}",
                    pack.id()
                );
            }
        }
        let pack =
            |code: &str| CountryPackRegistry::for_country(CountryCode::parse(code).unwrap()).id();
        assert_eq!(pack("US").as_str(), "us");
        assert_eq!(pack("BR").as_str(), "br");
        assert_eq!(pack("DE").as_str(), "eu");
        assert_eq!(pack("GR").as_str(), "eu");
        assert_eq!(pack("GB").as_str(), "generic");
        assert_eq!(pack("JP").as_str(), "generic");
    }

    /// AC 6: the defaults of §8, read through each country's pack.
    #[test]
    fn pack_defaults_match_the_spec() {
        let defaults = |code: &str| {
            let country = CountryCode::parse(code).unwrap();
            CountryPackRegistry::for_country(country).defaults(country)
        };
        assert_eq!(defaults("US").currency_code, "USD");
        assert_eq!(defaults("BR").currency_code, "BRL");
        assert_eq!(defaults("BG").currency_code, "EUR");
        assert_eq!(defaults("PL").currency_code, "PLN");
        assert_eq!(defaults("DE").currency_code, "EUR");
        assert_eq!(defaults("GB").currency_code, "GBP");
        assert_eq!(defaults("JP").currency_code, "JPY");
        assert_eq!(defaults("CH").currency_code, "CHF");
        for code in CountryCode::all() {
            let expected = if ["US", "GB", "LR", "MM"].contains(&code.as_str()) {
                DistanceUnit::Mi
            } else {
                DistanceUnit::Km
            };
            assert_eq!(defaults(code.as_str()).distance_unit, expected, "{code}");
        }
    }

    #[test]
    fn organization_tax_id_kinds_per_pack() {
        let kind = |code: &str| {
            let country = CountryCode::parse(code).unwrap();
            CountryPackRegistry::for_country(country)
                .organization_tax_id_kind(country)
                .map(|kind| (kind.as_str(), kind.label()))
        };
        assert_eq!(kind("US"), Some(("ein", "EIN")));
        assert_eq!(kind("FR"), Some(("vat", "VAT number")));
        assert_eq!(kind("BR"), Some(("cnpj", "CNPJ")));
        assert_eq!(kind("JP"), Some(("tax_id", "Tax ID")));
        for code in CountryCode::all() {
            let pack = CountryPackRegistry::for_country(code);
            let kinds = pack.tax_id_kinds(code);
            assert!(!kinds.is_empty(), "{code}");
            assert_eq!(kinds[0].subject(), TaxIdSubject::Organization, "{code}");
        }
    }

    #[test]
    fn tax_id_kind_ids_are_unique() {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for code in CountryCode::all() {
            for kind in CountryPackRegistry::for_country(code).tax_id_kinds(code) {
                let previous = seen.insert(kind.as_str(), kind.label());
                assert!(
                    previous.is_none_or(|label| label == kind.label()),
                    "{}",
                    kind.as_str()
                );
            }
        }
        assert_eq!(
            seen.keys().copied().collect::<Vec<_>>(),
            ["cnpj", "cpf", "ein", "ssn", "tax_id", "vat"]
        );
    }

    #[test]
    fn the_registry_validates_with_the_country_pack() {
        let br = CountryCode::parse("BR").unwrap();
        let cnpj = CountryPackRegistry::validate_tax_id(br, TaxIdKind::CNPJ, "12.ABC.345/01DE-35");
        assert_eq!(cnpj.unwrap().formatted(), "12.ABC.345/01DE-35");
        assert_eq!(
            CountryPackRegistry::validate_tax_id(br, TaxIdKind::VAT, "DE136695976").unwrap_err(),
            TaxIdError::UnsupportedKind
        );
    }
}
