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
use std::time::Duration;

use ats_core::auth::OrgRole;
use ats_core::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use ats_core::email::RecordingEmailSender;
use ats_core::testing;
use serde_json::json;

use common::keys::key_request;
use common::team::{invite, lookup, recorded_token};
use common::{AuthApp, CapturedLogs, call, send, session_for};

#[tokio::test]
async fn key_logs_carry_events_and_never_the_key() {
    let logs = CapturedLogs::default();
    let _guard = logs.install();
    let mail = Arc::new(RecordingEmailSender::new());
    let app = AuthApp::with_email(mail.clone()).await;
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
    let key_id: uuid::Uuid = id.parse().unwrap();
    let mut blocker = app.pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('talvoro.system_access', 'on', true)")
        .execute(&mut *blocker)
        .await
        .unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    sqlx::query("SELECT id FROM api_keys WHERE organization_id = $1 AND id = $2 FOR UPDATE")
        .bind(org.as_uuid())
        .bind(key_id)
        .fetch_one(&mut *blocker)
        .await
        .unwrap();
    let path = format!("/v1/api-keys/{id}");
    let revoke = || call(&app.router, "DELETE", &path, &token, None);
    let release = async {
        testing::until_waiters_on(&app.pool, pid, 2).await;
        blocker.commit().await.unwrap();
    };
    let (first, second, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(revoke(), revoke(), release)
    })
    .await
    .expect("both revocations reached the key row");
    assert_eq!(first.status, 204);
    assert_eq!(second.status, 204);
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
    assert!(!text.contains("event=\"team.user.role_changed\""));
    assert_eq!(text.matches("event=\"api_key.revoked\"").count(), 1);
    for line in ["api_key.created", "grant=\"recruiter\""] {
        assert!(text.contains(line), "missing {line}:\n{text}");
    }
    assert!(text.contains(&id), "{text}");
    assert!(text.contains(&org.to_string()), "{text}");
    assert!(text.contains(&owner.to_string()), "{text}");
    assert!(!text.contains("owner.keys@example.com"), "{text}");
    assert!(!text.contains("Renamed member"), "{text}");
    assert!(!text.contains(&unsupported.id.to_string()), "{text}");
    assert!(!text.contains(unsupported.token.key_id()), "{text}");
    let original_issuer = testing::insert_user(
        &app.pool,
        org,
        "original-issuer@example.com",
        OrgRole::Admin,
        None,
    )
    .await;
    let issuer_session = session_for(&app.pool, org, original_issuer).await;
    let invitation = invite(
        &app,
        &issuer_session,
        "resent-by-key@example.com",
        "member",
        json!([]),
    )
    .await;
    assert_eq!(invitation.status, 201);
    let invitation_id = invitation.json()["id"].as_str().unwrap().to_owned();
    let offset = logs.contents().len();
    let resent = send(
        &app.router,
        key_request(
            "POST",
            &format!("/v1/invitations/{invitation_id}/resend"),
            &admin_key,
            None,
            false,
        ),
    )
    .await;
    assert_eq!(resent.status, 200);
    assert_eq!(resent.json()["invited_by"], original_issuer.to_string());
    let log = logs.contents();
    let resent_log = &log[offset..];
    let resend_lines: Vec<_> = resent_log
        .lines()
        .filter(|line| line.contains("event=\"team.invitation.resent\""))
        .collect();
    assert_eq!(resend_lines.len(), 1);
    assert!(resend_lines[0].contains(&format!("api_key_id={admin_id}")));
    assert!(resend_lines[0].contains(&format!("invitation_id={invitation_id}")));
    assert!(!resend_lines[0].contains("user_id="));
    assert!(!resent_log.contains("event=\"team.invitation.sent\""));

    for (email, actor) in [
        (
            "replacement-session@example.com",
            format!("user_id={original_issuer}"),
        ),
        (
            "replacement-key@example.com",
            format!("api_key_id={admin_id}"),
        ),
    ] {
        let offset = logs.contents().len();
        let new = json!({"email": email, "org_role": "member"});
        let send_invite = || {
            let request = if actor.starts_with("user_id=") {
                common::session_request(
                    "POST",
                    "/v1/invitations",
                    Some(&issuer_session),
                    Some(&new),
                )
            } else {
                key_request("POST", "/v1/invitations", &admin_key, Some(&new), false)
            };
            send(&app.router, request)
        };
        let first = send_invite().await;
        assert_eq!(first.status, 201);
        let first_id = first.json()["id"].as_str().unwrap().to_owned();
        let original = recorded_token(&mail, "/auth/accept-invitation");
        let second = send_invite().await;
        assert_eq!(second.status, 201);
        let second_id = second.json()["id"].as_str().unwrap().to_owned();
        assert_eq!(lookup(&app, &original).await.status, 400);
        let log = logs.contents();
        let replacement = &log[offset..];
        let sent: Vec<_> = replacement
            .lines()
            .filter(|line| line.contains("event=\"team.invitation.sent\""))
            .collect();
        assert_eq!(sent.len(), 2);
        assert!(sent[0].contains(&format!("invitation_id={first_id}")));
        assert!(!sent[0].contains("replaced_invitation_id="));
        assert!(sent[1].contains(&format!("invitation_id={second_id}")));
        assert!(sent[1].contains(&format!("replaced_invitation_id={first_id}")));
        assert!(sent.iter().all(|line| line.contains(&actor)));
        if actor.starts_with("api_key_id=") {
            assert!(sent.iter().all(|line| !line.contains("user_id=")));
        }
        assert!(!replacement.contains("event=\"team.invitation.revoked\""));
    }

    texts.push(logs.contents());
    for text in texts {
        assert!(!text.contains(unsupported.token.expose()), "{text}");
        assert!(!text.contains(&key), "{text}");
        assert!(!text.contains(&secret), "{text}");
        assert!(!text.contains(&tampered), "{text}");
        assert!(!text.contains(&admin_key), "{text}");
    }
}
