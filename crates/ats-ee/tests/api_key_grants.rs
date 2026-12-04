//! Enterprise uses the same API key grants as Community, including for stored keys.
#![cfg(feature = "enterprise")]

mod common;

use ats_core::auth::api_keys::ApiKeyToken;
use ats_core::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use ats_core::{repo, testing};
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use common::{EnterpriseApp, Response, assert_problem, now};

async fn with_key(app: &EnterpriseApp, uri: &str, key: &ApiKeyToken) -> Response {
    let request = Request::builder()
        .uri(uri)
        .header("authorization", format!("Bearer {}", key.expose()))
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Response { status, text, json }
}

#[tokio::test]
async fn enterprise_rejects_unsupported_key_grants_at_creation_and_authentication() {
    let app = EnterpriseApp::new().await;
    testing::set_business_unit_state(&app.pool, app.unit, false, true).await;
    for role in ["client_reviewer", "owner", "member", "unknown"] {
        let response = app.send(
            "POST", "/v1/api-keys", Some(&app.owner_session),
            json!({ "name": "Unsupported", "grant": { "role": role, "business_unit_id": app.unit } }),
        ).await;
        assert_eq!(response.status, 422, "{role}");
        assert_problem(&response, 422, "validation-failed");
    }
    assert!(testing::snapshot(&app.pool, "api_keys").await.is_empty());

    let reviewer = testing::api_keys::insert_api_key(
        &app.pool,
        app.organization,
        app.owner,
        "Stored reviewer",
        ApiKeyGrant::BusinessUnit {
            business_unit_id: app.unit,
            role: BusinessUnitRole::ClientReviewer,
        },
        now(),
        None,
    )
    .await;
    let control = testing::api_keys::insert_api_key(
        &app.pool,
        app.organization,
        app.owner,
        "Organization control",
        ApiKeyGrant::OrganizationAdmin,
        now(),
        None,
    )
    .await;
    assert_eq!(
        with_key(&app, "/v1/users", &control.token).await.status,
        200
    );

    let unknown = ApiKeyToken::generate();
    for uri in [
        "/v1/users".to_owned(),
        "/v1/me".to_owned(),
        format!("/v1/business-units/{}/members", app.unit),
    ] {
        let refused = with_key(&app, &uri, &reviewer.token).await;
        let unknown = with_key(&app, &uri, &unknown).await;
        assert_eq!(refused.status, 401);
        assert_problem(&refused, 401, "unauthenticated");
        assert_eq!(refused.json["detail"], unknown.json["detail"]);
    }
    for key in testing::api_keys::keys_with_inconsistent_grants(
        &app.pool,
        app.organization,
        app.owner,
        app.unit,
        now(),
    )
    .await
    {
        let response = with_key(&app, "/v1/users", &key.token).await;
        assert_problem(&response, 401, "unauthenticated");
    }
    let mut tx = testing::tenant_tx(&app.pool, app.organization).await;
    assert_eq!(
        repo::api_keys::get(&mut tx, reviewer.id)
            .await
            .unwrap()
            .unwrap()
            .last_used_at,
        None
    );
}
