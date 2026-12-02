//! ATS-001 S8a, spec §5.5 and §9.1 in the Enterprise build: an API key with the
//! `client_reviewer` role in an external-client unit is created through the API and is masked as
//! a `client_reviewer` member is. On `GET /v1/business-units/{business_unit_id}/members` and on
//! the candidate list and read, it sees names shortened and emails and phones as `null`, listed
//! in `masked_fields`; an organization-wide `admin` key sees every value. A `client_reviewer`
//! key outside an external-client unit is refused.
#![cfg(feature = "enterprise")]

mod common;

use ats_core::auth::OrgRole;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use common::{EnterpriseApp, Response, assert_problem, error_codes};

/// A request with `Authorization: Bearer <key>` and no `Origin`.
async fn with_key(
    app: &EnterpriseApp,
    method: &str,
    uri: &str,
    key: &str,
    body: Value,
) -> Response {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {key}"));
    let request = if body.is_null() {
        builder.body(Body::empty())
    } else {
        builder
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
    };
    let response = app.router.clone().oneshot(request.unwrap()).await.unwrap();
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Response { status, text, json }
}

async fn create_key(app: &EnterpriseApp, body: Value) -> String {
    let response = app
        .send("POST", "/v1/api-keys", Some(&app.owner_session), body)
        .await;
    assert_eq!(response.status, 201, "{}", response.text);
    response.json["key"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_client_reviewer_key_reads_masked_people_and_an_admin_key_reads_every_value() {
    let app = EnterpriseApp::new().await;
    let unit = ats_core::testing::create_business_unit(&app.pool, app.organization, "Client").await;
    ats_core::testing::set_business_unit_state(&app.pool, unit, false, true).await;

    // A recruiter of the unit, with a full name to shorten.
    let (recruiter, _) = app.user("rita@example.com", OrgRole::Member).await;
    ats_core::testing::insert_membership(
        &app.pool,
        app.organization,
        recruiter,
        unit,
        ats_core::auth::permissions::BusinessUnitRole::Recruiter,
    )
    .await;
    let renamed = app
        .send(
            "PATCH",
            &format!("/v1/users/{recruiter}"),
            Some(&app.owner_session),
            json!({ "display_name": "Rita Zanetti" }),
        )
        .await;
    assert_eq!(renamed.status, 200, "{}", renamed.text);
    let candidate = app
        .send(
            "POST",
            &format!("/v1/business-units/{unit}/candidates"),
            Some(&app.owner_session),
            json!({
                "full_name": "Valentina Bittencourt",
                "email": "valentina@candidates.example",
                "phone": "+5511987650001",
            }),
        )
        .await;
    assert_eq!(candidate.status, 201, "{}", candidate.text);
    let candidate_id = candidate.json["id"].as_str().unwrap().to_owned();

    let reviewer = create_key(
        &app,
        json!({
            "name": "Client portal sync",
            "grant": { "role": "client_reviewer", "business_unit_id": unit },
        }),
    )
    .await;
    let admin = create_key(
        &app,
        json!({ "name": "Admin", "grant": { "role": "admin" } }),
    )
    .await;

    // The reviewer key: names shortened, emails and phones masked.
    let me = with_key(&app, "GET", "/v1/me", &reviewer, Value::Null).await;
    assert_eq!(me.status, 200, "{}", me.text);
    assert_eq!(me.json["business_units"][0]["role"], "client_reviewer");
    let members = with_key(
        &app,
        "GET",
        &format!("/v1/business-units/{unit}/members"),
        &reviewer,
        Value::Null,
    )
    .await;
    assert_eq!(members.status, 200, "{}", members.text);
    let member = members.json["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == recruiter.to_string())
        .unwrap()
        .clone();
    assert_eq!(member["display_name"], "Rita Z.", "{member}");
    assert_eq!(member["email"], Value::Null, "{member}");
    assert_eq!(member["masked_fields"], json!(["email"]), "{member}");
    for hidden in ["Zanetti", "rita@example.com"] {
        assert!(!members.text.contains(hidden), "{}", members.text);
    }
    let read = with_key(
        &app,
        "GET",
        &format!("/v1/business-units/{unit}/candidates/{candidate_id}"),
        &reviewer,
        Value::Null,
    )
    .await;
    assert_eq!(read.status, 200, "{}", read.text);
    assert_eq!(read.json["full_name"], "Valentina B.", "{}", read.text);
    assert_eq!(read.json["email"], Value::Null);
    assert_eq!(read.json["phone"], Value::Null);
    for hidden in [
        "Bittencourt",
        "valentina@candidates.example",
        "+5511987650001",
    ] {
        assert!(!read.text.contains(hidden), "{}", read.text);
    }

    // The admin key reads every value.
    let members = with_key(
        &app,
        "GET",
        &format!("/v1/business-units/{unit}/members"),
        &admin,
        Value::Null,
    )
    .await;
    assert!(members.text.contains("Rita Zanetti"), "{}", members.text);
    assert!(
        members.text.contains("rita@example.com"),
        "{}",
        members.text
    );
    let read = with_key(
        &app,
        "GET",
        &format!("/v1/business-units/{unit}/candidates/{candidate_id}"),
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(
        read.json["full_name"], "Valentina Bittencourt",
        "{}",
        read.text
    );
    assert_eq!(read.json["masked_fields"], json!([]));
}

#[tokio::test]
async fn a_client_reviewer_key_exists_only_in_an_external_client_unit() {
    let app = EnterpriseApp::new().await;
    let response = app
        .send(
            "POST",
            "/v1/api-keys",
            Some(&app.owner_session),
            json!({
                "name": "Internal reviewer",
                "grant": { "role": "client_reviewer", "business_unit_id": app.unit },
            }),
        )
        .await;
    assert_problem(&response, 422, "validation-failed");
    assert_eq!(
        error_codes(&response),
        ["grant.role.client_reviewer_not_external"]
    );
}
