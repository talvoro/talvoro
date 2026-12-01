//! Consent and privacy spec §9 S1 AC 6: `GET /v1/countries/{country_code}/privacy-profile`
//! returns a country's privacy profile without notice texts, needs no credential, answers `404`
//! for anything but an assigned code, and is in the OpenAPI document.

mod common;

use std::collections::BTreeSet;

use ats_api::app::{self, LayerConfig};
use ats_api::openapi;
use ats_core::country_packs::{
    CountryCode, CountryPackRegistry, NoticeKind, NoticeLocale, NoticeValues,
};
use axum::Router;
use common::{TestResponse, get};
use serde_json::{Value, json};

fn router() -> Router {
    // No database and no credential: the route reads only the committed Country Pack data.
    app::router(
        common::state(common::unreachable_pool()),
        LayerConfig::default(),
    )
}

async fn profile(router: &Router, code: &str) -> Value {
    let response = get(router, &format!("/v1/countries/{code}/privacy-profile")).await;
    assert_eq!(response.status, 200, "{code}: {}", response.text);
    assert!(
        response.content_type().starts_with("application/json"),
        "{}",
        response.content_type()
    );
    response.json()
}

/// The `notices` the core says `code`'s pack has: versions and hashes, in the documented order.
fn expected_notices(code: &str) -> Value {
    let profile = CountryPackRegistry::privacy_profile(CountryCode::parse(code).unwrap());
    NoticeKind::ALL
        .into_iter()
        .map(|kind| {
            let min_valid_version = match kind {
                NoticeKind::Privacy => Value::Null,
                NoticeKind::Purpose(purpose) => json!(profile.min_valid_notice_version[&purpose]),
            };
            json!({
                "kind": kind.as_str(),
                "version": profile.notices.version(kind),
                "min_valid_version": min_valid_version,
                "locales": NoticeLocale::ALL.map(|locale| json!({
                    "locale": locale.as_str(),
                    "sha256": profile.notices.get(kind, locale).sha256_hex(),
                })),
            })
        })
        .collect()
}

#[tokio::test]
async fn the_profiles_of_de_br_us_and_a_generic_country_hold_the_spec_values() {
    let router = router();
    for (code, pack, days, retention, hold) in [
        ("DE", "eu", 30, (180, 30, 730), 0),
        ("BR", "br", 15, (180, 30, 730), 0),
        ("US", "us", 45, (365, 365, 1095), 365),
        ("JP", "generic", 30, (180, 30, 730), 0),
    ] {
        assert_eq!(
            profile(&router, code).await,
            json!({
                "country_code": code,
                "pack_id": pack,
                "response_days": { "export": days, "erasure": days, "review": days },
                "retention": {
                    "default_days": retention.0,
                    "min_days": retention.1,
                    "max_days": retention.2,
                },
                "legal_hold_days": hold,
                "talent_pool_validity_months": 24,
                "notices": expected_notices(code),
            }),
            "{code}"
        );
    }
}

#[tokio::test]
async fn every_assigned_code_has_its_pack_profile_with_every_notice_version() {
    let router = router();
    for code in CountryCode::all() {
        let body = profile(&router, code.as_str()).await;
        assert_eq!(body["country_code"], code.as_str());
        assert_eq!(
            body["pack_id"],
            CountryPackRegistry::for_country(code).id().as_str()
        );
        let kinds: Vec<&str> = body["notices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["kind"].as_str().unwrap())
            .collect();
        assert_eq!(
            kinds,
            [
                "privacy",
                "ai_scoring",
                "interview_recording",
                "talent_pool"
            ]
        );
        for notice in body["notices"].as_array().unwrap() {
            let locales: Vec<&str> = notice["locales"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["locale"].as_str().unwrap())
                .collect();
            assert_eq!(locales, ["en-US", "pt-BR"], "{code}");
            for locale in notice["locales"].as_array().unwrap() {
                let sha256 = locale["sha256"].as_str().unwrap();
                assert_eq!(sha256.len(), 64);
                assert!(
                    sha256
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                );
            }
        }
    }
}

#[tokio::test]
async fn the_profile_carries_no_notice_text() {
    let router = router();
    for code in ["DE", "BR", "US", "JP"] {
        let response = get(&router, &format!("/v1/countries/{code}/privacy-profile")).await;
        let profile = CountryPackRegistry::privacy_profile(CountryCode::parse(code).unwrap());
        for notice in profile.notices.iter() {
            // The first line of every template is its title; no line of any notice is sent.
            for line in notice.template().lines().filter(|l| l.len() > 12) {
                assert!(!response.text.contains(line), "{code}: {line}");
            }
            let rendered = notice.render(&NoticeValues {
                organization_name: "Acme".to_owned(),
                business_unit_name: "Acme Unit".to_owned(),
                privacy_contact: "privacy@acme.example".to_owned(),
                retention_days: 180,
                portal_url: "https://acme.example/privacy".to_owned(),
            });
            assert!(!response.text.contains(&rendered));
        }
        let body = response.json();
        let keys: BTreeSet<&str> = body
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "country_code",
                "legal_hold_days",
                "notices",
                "pack_id",
                "response_days",
                "retention",
                "talent_pool_validity_months",
            ])
        );
    }
}

#[tokio::test]
async fn unknown_codes_are_not_found() {
    let router = router();
    for code in ["XX", "de", "De", "DEU", "UK", "ZZ", "D", "00", "%20DE"] {
        let path = format!("/v1/countries/{code}/privacy-profile");
        let response: TestResponse = get(&router, &path).await;
        response.assert_problem("urn:talvoro:problem:not-found", "Not Found", 404, &path);
    }
}

#[test]
fn the_operation_is_documented_with_its_schema_and_404() {
    let doc: Value = serde_json::from_str(&openapi::to_json()).unwrap();
    let operation = &doc["paths"]["/v1/countries/{country_code}/privacy-profile"]["get"];
    assert_eq!(operation["operationId"], "getCountryPrivacyProfile");
    assert_eq!(operation["tags"], json!(["countries"]));
    assert!(
        operation.get("security").is_none(),
        "public: needs no credential"
    );
    assert_eq!(operation["parameters"][0]["name"], "country_code");
    assert_eq!(operation["parameters"][0]["in"], "path");
    assert_eq!(
        operation["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
        "#/components/schemas/CountryPrivacyProfile"
    );
    assert_eq!(
        operation["responses"]["404"]["content"]["application/problem+json"]["schema"]["$ref"],
        "#/components/schemas/ProblemDetails"
    );
    let schema = &doc["components"]["schemas"]["CountryPrivacyProfile"];
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    required.sort_unstable();
    assert_eq!(
        required,
        [
            "country_code",
            "legal_hold_days",
            "notices",
            "pack_id",
            "response_days",
            "retention",
            "talent_pool_validity_months",
        ],
        "{schema}"
    );
    assert_eq!(
        doc["components"]["schemas"]["NoticeKindName"]["enum"],
        json!([
            "privacy",
            "ai_scoring",
            "interview_recording",
            "talent_pool"
        ])
    );
    assert_eq!(
        doc["components"]["schemas"]["NoticeLocaleName"]["enum"],
        json!(["en-US", "pt-BR"])
    );
}
