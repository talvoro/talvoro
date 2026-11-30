//! `GET /v1/countries`: the country reference data of the Country Pack engine (spec §7.8, §8).
//!
//! Public: it needs no credential (spec §7.1 allowlist) and returns no tenant data. Country names
//! come from the frontend's locale bundles, not from here.

use ats_core::country_packs::{CountryCode, CountryPackRegistry, DistanceUnit};
use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;

use crate::routes::auth::DistanceUnitName;

/// Every officially assigned ISO 3166-1 alpha-2 code with its pack and defaults.
#[derive(Debug, Serialize, ToSchema)]
pub struct CountryList {
    /// In alphabetical order of `code`.
    pub countries: Vec<Country>,
}

/// One country's pack, regional defaults, and organization tax ID kind.
#[derive(Debug, Serialize, ToSchema)]
pub struct Country {
    /// ISO 3166-1 alpha-2, such as `BR`.
    pub code: String,
    /// The country pack that holds the country's rules: `us`, `eu`, `br`, or `generic`.
    pub pack_id: String,
    /// The default ISO 4217 currency of a new business unit, such as `BRL`.
    pub currency_code: String,
    /// The default distance unit of a new business unit.
    pub distance_unit: DistanceUnitName,
    /// The kind of tax ID a business unit in this country has, or `null` when it has none.
    pub organization_tax_id_kind: Option<TaxIdKindInfo>,
}

/// A kind of tax ID.
#[derive(Debug, Serialize, ToSchema)]
pub struct TaxIdKindInfo {
    /// The stable ID: `ein`, `vat`, `cnpj`, or `tax_id`.
    pub id: String,
    /// The `en-US` label, such as `EIN`, `VAT number`, or `CNPJ`.
    pub label: String,
}

/// List countries.
///
/// Every officially assigned ISO 3166-1 alpha-2 code with its country pack, default currency
/// and distance unit, and the kind of tax ID an organization has there. Needs no credential.
#[utoipa::path(
    get,
    path = "/v1/countries",
    tag = "countries",
    operation_id = "listCountries",
    responses(
        (status = 200, description = "Every assigned country, in alphabetical order of code.", body = CountryList),
    ),
)]
pub async fn list_countries() -> Json<CountryList> {
    Json(CountryList {
        countries: CountryCode::all().map(country).collect(),
    })
}

fn country(code: CountryCode) -> Country {
    let pack = CountryPackRegistry::for_country(code);
    let defaults = pack.defaults(code);
    Country {
        code: code.as_str().to_owned(),
        pack_id: pack.id().as_str().to_owned(),
        currency_code: defaults.currency_code.to_owned(),
        distance_unit: match defaults.distance_unit {
            DistanceUnit::Km => DistanceUnitName::Km,
            DistanceUnit::Mi => DistanceUnitName::Mi,
        },
        organization_tax_id_kind: pack
            .organization_tax_id_kind(code)
            .map(|kind| TaxIdKindInfo {
                id: kind.as_str().to_owned(),
                label: kind.label().to_owned(),
            }),
    }
}
