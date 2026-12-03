//! ATS-001 S8a AC 3, REL-08: creating, using, listing, refusing, and revoking an API key logs
//! its security events with IDs, and no log line, and no response but the creation, ever
//! carries the key or its secret (spec §4, §7.7; ADR 0003 §4). A change made with a key is
//! logged as the key's, not as its creator's: a key outlives its creator (ADR 0003 §4). Every
//! user and invitation security event is driven with a key and checked for that.
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests.

mod common;

use std::sync::Arc;

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use ats_core::email::RecordingEmailSender;
use ats_core::testing;
use serde_json::json;

use common::keys::key_request;
use common::{AuthApp, CapturedLogs, call, send, session_for};

#[tokio::test]
async fn key_logs_carry_events_and_never_the_key() {
    let logs = CapturedLogs::default();
    let _guard = logs.install();
    let app = AuthApp::with_email(Arc::new(RecordingEmailSender::new())).await;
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
    let unsupported = testing::api_keys::insert_api_key(
        &app.pool,
        org,
        owner,
        "Stored unsupported grant",
        ApiKeyGrant::BusinessUnit {
            business_unit_id: unit,
            role: BusinessUnitRole::ClientReviewer,
        },
        common::start_time(),
        None,
    )
    .await;
    let refused = send(
        &app.router,
        key_request("GET", "/v1/me", unsupported.token.expose(), None, false),
    )
    .await;
    assert_eq!(refused.status, 401);
    texts.push(refused.text);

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

    // An organization-wide key drives every user and invitation operation: each security
    // event names the key as the actor, never the owner who created the key.
    let admin = call(
        &app.router,
        "POST",
        "/v1/api-keys",
        &token,
        Some(json!({ "name": "Actor probe", "grant": { "role": "admin" } })),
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

    let invited = send(
        &app.router,
        key_request(
            "POST",
            "/v1/invitations",
            &admin_key,
            Some(&json!({
                "email": "invitee.keys@example.com", "org_role": "member",
                "memberships": [{ "business_unit_id": unit, "role": "recruiter" }]
            })),
            false,
        ),
    )
    .await;
    assert_eq!(invited.status, 201, "{}", invited.text);
    let invitation = invited.json()["id"].as_str().unwrap().to_owned();
    texts.push(invited.text);
    for (method, uri, body, status) in [
        (
            "POST",
            format!("/v1/invitations/{invitation}/resend"),
            None,
            200,
        ),
        ("DELETE", format!("/v1/invitations/{invitation}"), None, 204),
        (
            "PUT",
            format!("/v1/users/{member}/memberships"),
            Some(json!([{ "business_unit_id": unit, "role": "recruiter" }])),
            200,
        ),
        ("POST", format!("/v1/users/{member}/deactivate"), None, 200),
        ("POST", format!("/v1/users/{member}/reactivate"), None, 200),
        (
            "PATCH",
            format!("/v1/users/{member}"),
            Some(json!({ "display_name": "Renamed member" })),
            200,
        ),
    ] {
        let response = send(
            &app.router,
            key_request(method, &uri, &admin_key, body.as_ref(), false),
        )
        .await;
        assert_eq!(response.status, status, "{method} {uri}: {}", response.text);
        texts.push(response.text);
    }

    let text = logs.contents();
    for (event, target) in [
        ("team.invitation.sent", &invitation),
        ("team.invitation.resent", &invitation),
        ("team.invitation.revoked", &invitation),
        ("team.user.memberships_changed", &member.to_string()),
        ("team.user.deactivated", &member.to_string()),
        ("team.user.reactivated", &member.to_string()),
        ("team.user.display_name_changed", &member.to_string()),
    ] {
        let lines: Vec<&str> = text
            .lines()
            .filter(|line| line.contains(&format!("event=\"{event}\"")))
            .collect();
        assert_eq!(lines.len(), 1, "one {event} line expected:\n{text}");
        let line = lines[0];
        assert!(line.contains(&format!("api_key_id={admin_id}")), "{line}");
        assert!(line.contains(target.as_str()), "{line}");
        assert!(!line.contains(&owner.to_string()), "{line}");
        assert!(!line.contains(" user_id="), "{line}");
    }
    for line in ["api_key.created", "api_key.revoked", "grant=\"recruiter\""] {
        assert!(text.contains(line), "missing {line}:\n{text}");
    }
    assert!(text.contains(&id), "{text}");
    assert!(text.contains(&org.to_string()), "{text}");
    assert!(text.contains(&owner.to_string()), "{text}");
    assert!(!text.contains("owner.keys@example.com"), "{text}");
    assert!(!text.contains("Renamed member"), "{text}");
    assert!(!text.contains(&unsupported.id.to_string()), "{text}");
    assert!(!text.contains(unsupported.token.key_id()), "{text}");
    texts.push(text);
    for text in texts {
        assert!(!text.contains(unsupported.token.expose()), "{text}");
        assert!(!text.contains(&key), "{text}");
        assert!(!text.contains(&secret), "{text}");
        assert!(!text.contains(&tampered), "{text}");
        assert!(!text.contains(&admin_key), "{text}");
    }
}
