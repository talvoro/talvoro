//! ATS-001 S8a AC 3, REL-08: creating, using, listing, refusing, and revoking an API key logs
//! its security events with IDs, and no log line, and no response but the creation, ever
//! carries the key or its secret (spec §4, §7.7; ADR 0003 §4). A change made with a key is
//! logged as the key's, not as its creator's: a key outlives its creator (ADR 0003 §4).
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests.

mod common;

use ats_core::auth::OrgRole;
use ats_core::testing;
use serde_json::json;

use common::keys::key_request;
use common::{AuthApp, CapturedLogs, call, send, session_for};

#[tokio::test]
async fn key_logs_carry_events_and_never_the_key() {
    let logs = CapturedLogs::default();
    let _guard = logs.install();
    let app = AuthApp::new().await;
    let (org, unit) = testing::create_organization(&app.pool, "key-logs").await;
    let owner = testing::insert_user(
        &app.pool,
        org,
        "owner.keys@example.com",
        OrgRole::Owner,
        None,
    )
    .await;
    let token = session_for(&app.pool, org, owner).await;

    let created = call(
        &app.router,
        "POST",
        "/v1/api-keys",
        &token,
        Some(json!({
            "name": "Log probe",
            "grant": { "role": "recruiter", "business_unit_id": unit },
        })),
    )
    .await;
    assert_eq!(created.status, 201, "{}", created.text);
    let body = created.json();
    let key = body["key"].as_str().unwrap().to_owned();
    let id = body["api_key"]["id"].as_str().unwrap().to_owned();
    let secret = key.rsplit('_').next().unwrap().to_owned();
    assert_eq!(secret.len(), 52);

    let mut texts = Vec::new();
    for (method, uri) in [
        ("GET", "/v1/me".to_owned()),
        ("GET", format!("/v1/business-units/{unit}/members")),
    ] {
        let response = send(&app.router, key_request(method, &uri, &key, None, false)).await;
        assert_eq!(response.status, 200, "{uri}: {}", response.text);
        texts.push(response.text);
    }
    // A refused key (the right key ID, the secret changed) and a malformed one.
    let tampered = format!(
        "{}{}",
        &key[..key.len() - 1],
        if key.ends_with('a') { 'b' } else { 'a' }
    );
    for bad in [tampered.as_str(), "tlv_short"] {
        let response = send(&app.router, key_request("GET", "/v1/me", bad, None, false)).await;
        assert_eq!(response.status, 401);
        texts.push(response.text);
    }
    let list = call(&app.router, "GET", "/v1/api-keys", &token, None).await;
    assert_eq!(list.status, 200);
    texts.push(list.text);
    let revoked = call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{id}"),
        &token,
        None,
    )
    .await;
    assert_eq!(revoked.status, 204);
    let refused = send(&app.router, key_request("GET", "/v1/me", &key, None, false)).await;
    assert_eq!(refused.status, 401);
    texts.push(refused.text);

    // An organization-wide key changes a member's role: the security event names the key as
    // the actor, never the owner who created the key.
    let admin = call(
        &app.router,
        "POST",
        "/v1/api-keys",
        &token,
        Some(json!({ "name": "Role probe", "grant": { "role": "admin" } })),
    )
    .await;
    assert_eq!(admin.status, 201, "{}", admin.text);
    let admin_body = admin.json();
    let admin_key = admin_body["key"].as_str().unwrap().to_owned();
    let admin_id = admin_body["api_key"]["id"].as_str().unwrap().to_owned();
    let member = testing::insert_user(
        &app.pool,
        org,
        "member.keys@example.com",
        OrgRole::Member,
        None,
    )
    .await;
    let changed = send(
        &app.router,
        key_request(
            "PATCH",
            &format!("/v1/users/{member}"),
            &admin_key,
            Some(&json!({ "org_role": "admin" })),
            false,
        ),
    )
    .await;
    assert_eq!(changed.status, 200, "{}", changed.text);
    texts.push(changed.text);

    let text = logs.contents();
    let role_changed = text
        .lines()
        .find(|line| line.contains("team.user.role_changed"))
        .unwrap_or_else(|| panic!("missing team.user.role_changed:\n{text}"));
    assert!(role_changed.contains(&admin_id), "{role_changed}");
    assert!(role_changed.contains(&member.to_string()), "{role_changed}");
    assert!(!role_changed.contains(&owner.to_string()), "{role_changed}");
    for line in ["api_key.created", "api_key.revoked", "grant=\"recruiter\""] {
        assert!(text.contains(line), "missing {line}:\n{text}");
    }
    assert!(text.contains(&id), "{text}");
    assert!(text.contains(&org.to_string()), "{text}");
    assert!(text.contains(&owner.to_string()), "{text}");
    assert!(!text.contains("owner.keys@example.com"), "{text}");
    texts.push(text);
    for text in texts {
        assert!(!text.contains(&key), "{text}");
        assert!(!text.contains(&secret), "{text}");
        assert!(!text.contains(&tampered), "{text}");
        assert!(!text.contains(&admin_key), "{text}");
    }
}
