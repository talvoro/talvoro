//! Spec §9.1 in the Enterprise build: until the PII masking of a later slice, no build grants
//! `client_reviewer`. A client reviewer would otherwise read the unmasked names and emails of
//! the unit member directory (§7.6). Inviting one, assigning one, and accepting an invitation
//! that names one never create the membership, as in the Community build.
#![cfg(feature = "enterprise")]

use std::sync::Arc;

use ats_api::app::{AppState, AuthConfig, LayerConfig, router};
use ats_core::ai::ManualClock;
use ats_core::auth::OrgRole;
use ats_core::auth::permissions::BusinessUnitRole;
use ats_core::testing::{self, TestDatabase};
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const ORIGIN: &str = "https://ats.talvoro.test";

/// Sends a JSON request with the public `Origin` and, when given, a session cookie. Returns
/// the status and the parsed body.
async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    session: Option<&str>,
    body: Value,
) -> (u16, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header("origin", ORIGIN)
        .header("content-type", "application/json");
    if let Some(session) = session {
        request = request.header("cookie", format!("__Host-talvoro_session={session}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body)
}

fn assert_enterprise_feature((status, body): &(u16, Value)) {
    assert_eq!(*status, 403, "{body}");
    assert_eq!(
        body["type"], "urn:talvoro:problem:enterprise-feature",
        "{body}"
    );
}

#[tokio::test]
async fn the_enterprise_build_grants_no_client_reviewer_before_pii_masking() {
    let test_db = TestDatabase::create().await;
    let pool = ats_core::db::connect(&test_db.settings()).await.unwrap();
    ats_core::db::migrate(&pool).await.unwrap();
    let now: jiff::Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
    let (org, unit) = testing::create_organization(&pool, "acme").await;
    testing::set_business_unit_state(&pool, unit, false, true).await;
    let owner = testing::insert_user(&pool, org, "ana@example.com", OrgRole::Owner, None).await;
    let session = testing::insert_session(&pool, org, owner, now).await;
    let session = session.cookie_value();
    let state = AppState::new(pool.clone())
        .with_extensions(ats_ee::extensions())
        .with_clock(Arc::new(ManualClock::new(now)))
        .with_auth(AuthConfig {
            public_origin: Some(ORIGIN.to_owned()),
            ..AuthConfig::default()
        });
    let app = router(state, LayerConfig::default());
    let reviewer = json!([{ "business_unit_id": unit.as_uuid(), "role": "client_reviewer" }]);

    // Inviting a client reviewer is refused and stores nothing.
    let invited = send(
        &app,
        "POST",
        "/v1/invitations",
        Some(session),
        json!({ "email": "client@example.com", "org_role": "member", "memberships": reviewer }),
    )
    .await;
    assert_enterprise_feature(&invited);
    assert!(testing::snapshot(&pool, "invitations").await.is_empty());

    // Assigning the role to an existing member is refused and stores nothing.
    let member = testing::insert_user(&pool, org, "ben@example.com", OrgRole::Member, None).await;
    let assigned = send(
        &app,
        "PUT",
        &format!("/v1/users/{}/memberships", member.as_uuid()),
        Some(session),
        reviewer,
    )
    .await;
    assert_enterprise_feature(&assigned);
    assert!(
        testing::snapshot(&pool, "business_unit_memberships")
            .await
            .is_empty()
    );

    // An invitation that names the role (stored directly, as no route creates one) still
    // creates the account, without the membership.
    let (_, token) = testing::insert_invitation(
        &pool,
        org,
        owner,
        "client@example.com",
        OrgRole::Member,
        &[(unit, BusinessUnitRole::ClientReviewer)],
        now,
    )
    .await;
    let (status, me) = send(
        &app,
        "POST",
        "/v1/invitations/accept",
        None,
        json!({
            "token": token.expose(),
            "display_name": "Client",
            "password": "client long password",
        }),
    )
    .await;
    assert_eq!(status, 200, "{me}");
    assert_eq!(me["edition"], "enterprise");
    let units = me["business_units"].as_array().unwrap();
    assert!(units.iter().all(|unit| unit["role"].is_null()), "{me}");
    assert!(
        testing::snapshot(&pool, "business_unit_memberships")
            .await
            .is_empty()
    );
    pool.close().await;
}
