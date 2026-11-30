//! ATS-001 S3 AC 8: `GET /v1/countries` returns the §7.8 shape, needs no credential, and is in
//! the OpenAPI document.

mod common;

use std::collections::BTreeSet;

use ats_api::app::{self, LayerConfig};
use ats_api::openapi;
use common::get;
use serde_json::{Value, json};

async fn countries() -> Vec<Value> {
    // No database: the route reads only the committed country data.
    let router = app::router(
        common::state(common::unreachable_pool()),
        LayerConfig::default(),
    );
    let response = get(&router, "/v1/countries").await;
    assert_eq!(response.status, 200, "{}", response.text);
    assert!(
        response.content_type().starts_with("application/json"),
        "{}",
        response.content_type()
    );
    let body = response.json();
    assert_eq!(
        body.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["countries"]
    );
    body["countries"].as_array().unwrap().clone()
}

fn find<'a>(countries: &'a [Value], code: &str) -> &'a Value {
    countries
        .iter()
        .find(|c| c["code"] == code)
        .unwrap_or_else(|| panic!("{code} missing"))
}

#[tokio::test]
async fn every_assigned_code_is_listed_once_in_order_without_credentials() {
    let countries = countries().await;
    assert_eq!(countries.len(), 249);
    let codes: Vec<&str> = countries
        .iter()
        .map(|c| c["code"].as_str().unwrap())
        .collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(codes, sorted, "sorted and unique");
    let keys: BTreeSet<&str> = [
        "code",
        "pack_id",
        "currency_code",
        "distance_unit",
        "organization_tax_id_kind",
    ]
    .into();
    for country in &countries {
        let object = country.as_object().unwrap();
        assert_eq!(
            object.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            keys
        );
        assert!(
            ["us", "eu", "br", "generic"].contains(&country["pack_id"].as_str().unwrap()),
            "{country}"
        );
        assert!(["km", "mi"].contains(&country["distance_unit"].as_str().unwrap()));
        let kind = &country["organization_tax_id_kind"];
        assert!(kind.is_null() || (kind["id"].is_string() && kind["label"].is_string()));
    }
}

#[tokio::test]
async fn entries_carry_the_pack_defaults_and_tax_id_kind() {
    let countries = countries().await;
    assert_eq!(
        *find(&countries, "BR"),
        json!({
            "code": "BR",
            "pack_id": "br",
            "currency_code": "BRL",
            "distance_unit": "km",
            "organization_tax_id_kind": { "id": "cnpj", "label": "CNPJ" },
        })
    );
    assert_eq!(
        *find(&countries, "US"),
        json!({
            "code": "US",
            "pack_id": "us",
            "currency_code": "USD",
            "distance_unit": "mi",
            "organization_tax_id_kind": { "id": "ein", "label": "EIN" },
        })
    );
    assert_eq!(
        *find(&countries, "BG"),
        json!({
            "code": "BG",
            "pack_id": "eu",
            "currency_code": "EUR",
            "distance_unit": "km",
            "organization_tax_id_kind": { "id": "vat", "label": "VAT number" },
        })
    );
    assert_eq!(find(&countries, "PL")["currency_code"], "PLN");
    assert_eq!(
        *find(&countries, "GB"),
        json!({
            "code": "GB",
            "pack_id": "generic",
            "currency_code": "GBP",
            "distance_unit": "mi",
            "organization_tax_id_kind": { "id": "tax_id", "label": "Tax ID" },
        })
    );
}

#[test]
fn the_operation_is_documented_with_its_schema() {
    let doc: Value = serde_json::from_str(&openapi::to_json()).unwrap();
    let operation = &doc["paths"]["/v1/countries"]["get"];
    assert_eq!(operation["operationId"], "listCountries");
    assert_eq!(
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/CountryList"
    );
    let country = &doc["components"]["schemas"]["Country"];
    let mut required: Vec<&str> = country["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    required.sort_unstable();
    assert_eq!(
        required,
        ["code", "currency_code", "distance_unit", "pack_id"],
        "{country}"
    );
    assert!(country["properties"]["organization_tax_id_kind"].is_object());
}
