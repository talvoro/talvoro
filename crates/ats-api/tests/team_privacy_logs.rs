//! ATS-001 S6, REL-08: the logs of the team paths (invitation sent, resent, revoked, looked up,
//! accepted; role and membership changes; deactivation; password reset request and confirm;
//! password change) carry their security events with IDs, and never an email address, a name,
//! a slug, a password, or a token (spec §4).
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests. The test runs on one thread, so the background reset
//! email logs into the same subscriber.

mod common;

use std::sync::Arc;

use ats_core::email::RecordingEmailSender;
use serde_json::json;

use common::team::{accept, invite, lookup, public_post, recorded_token};
use common::{AuthApp, CapturedLogs};

const SLUG: &str = "privacy-team-5e1c";
const OWNER_EMAIL: &str = "privacy.owner@example.org";
const OWNER_PASSWORD: &str = "privacy owner password";
const INVITEE: &str = "privacy.invitee@example.org";
const INVITEE_NAME: &str = "Priscilla Invitee";
const INVITEE_PASSWORD: &str = "privacy invitee password";
const NEW_PASSWORD: &str = "privacy changed password";

#[tokio::test]
async fn team_logs_carry_events_with_ids_and_no_personal_data_or_secrets() {
    let logs = CapturedLogs::default();
    let guard = logs.install();
    let sender = Arc::new(RecordingEmailSender::new());
    let app = AuthApp::with_email(sender.clone()).await;
    let created = app.bootstrap(SLUG, OWNER_EMAIL, OWNER_PASSWORD).await;
    let owner = common::session_for(&app.pool, created.organization_id, created.owner_id).await;
    let mut tokens = Vec::new();

    let invited = invite(
        &app,
        &owner,
        INVITEE,
        "member",
        json!([{ "business_unit_id": created.business_unit_id, "role": "recruiter" }]),
    )
    .await;
    assert_eq!(invited.status, 201, "{}", invited.text);
    let id = invited.json()["id"].as_str().unwrap().to_owned();
    tokens.push(recorded_token(&sender, "/auth/accept-invitation"));
    let resent = common::call(
        &app.router,
        "POST",
        &format!("/v1/invitations/{id}/resend"),
        &owner,
        None,
    )
    .await;
    assert_eq!(resent.status, 200);
    let token = recorded_token(&sender, "/auth/accept-invitation");
    tokens.push(token.clone());
    assert_eq!(lookup(&app, &token).await.status, 200);
    let accepted = accept(&app, &token, INVITEE_NAME, INVITEE_PASSWORD).await;
    assert_eq!(accepted.status, 200, "{}", accepted.text);
    let invitee_id = accepted.json()["user"]["id"].as_str().unwrap().to_owned();
    tokens.push(accepted.session_cookie());

    let other = invite(
        &app,
        &owner,
        "revoked.person@example.org",
        "admin",
        json!([]),
    )
    .await;
    let other_id = other.json()["id"].as_str().unwrap().to_owned();
    tokens.push(recorded_token(&sender, "/auth/accept-invitation"));
    common::call(
        &app.router,
        "DELETE",
        &format!("/v1/invitations/{other_id}"),
        &owner,
        None,
    )
    .await;

    let memberships = common::call(
        &app.router,
        "PUT",
        &format!("/v1/users/{invitee_id}/memberships"),
        &owner,
        Some(json!([{ "business_unit_id": created.business_unit_id, "role": "interviewer" }])),
    )
    .await;
    assert_eq!(memberships.status, 200);
    let renamed = common::call(
        &app.router,
        "PATCH",
        &format!("/v1/users/{invitee_id}"),
        &owner,
        Some(json!({ "org_role": "admin", "display_name": "Renamed Privately" })),
    )
    .await;
    assert_eq!(renamed.status, 200, "{}", renamed.text);
    let deactivated = common::call(
        &app.router,
        "POST",
        &format!("/v1/users/{invitee_id}/deactivate"),
        &owner,
        None,
    )
    .await;
    assert_eq!(deactivated.status, 200);

    let requested = public_post(
        &app,
        "/v1/auth/password-reset",
        json!({ "organization_slug": SLUG, "email": OWNER_EMAIL }),
    )
    .await;
    assert_eq!(requested.status, 202);
    public_post(
        &app,
        "/v1/auth/password-reset",
        json!({ "organization_slug": SLUG, "email": "unknown.person@example.org" }),
    )
    .await;
    app.background.idle().await;
    let reset = recorded_token(&sender, "/auth/reset-password");
    tokens.push(reset.clone());
    let confirmed = public_post(
        &app,
        "/v1/auth/password-reset/confirm",
        json!({ "token": reset, "new_password": OWNER_PASSWORD.to_owned() + " 2" }),
    )
    .await;
    assert_eq!(confirmed.status, 204, "{}", confirmed.text);

    let owner = common::session_for(&app.pool, created.organization_id, created.owner_id).await;
    let changed = common::call(
        &app.router,
        "POST",
        "/v1/me/password",
        &owner,
        Some(json!({ "current_password": OWNER_PASSWORD.to_owned() + " 2", "new_password": NEW_PASSWORD })),
    )
    .await;
    assert_eq!(changed.status, 204, "{}", changed.text);
    drop(guard);

    let text = logs.contents();
    for secret in [
        SLUG,
        OWNER_EMAIL,
        INVITEE,
        INVITEE_NAME,
        INVITEE_PASSWORD,
        OWNER_PASSWORD,
        NEW_PASSWORD,
        "Renamed Privately",
        "revoked.person@example.org",
        "unknown.person@example.org",
        "example.org",
    ] {
        assert!(
            !text.contains(secret),
            "the logs contain {secret:?}:\n{text}"
        );
    }
    for token in &tokens {
        assert!(
            !text.contains(token.as_str()),
            "the logs contain a token:\n{text}"
        );
    }
    for event in [
        "team.invitation.sent",
        "team.invitation.resent",
        "team.invitation.revoked",
        "team.invitation.accepted",
        "team.user.role_changed",
        "team.user.memberships_changed",
        "team.user.deactivated",
        "auth.password_reset.requested",
        "auth.password_reset.confirmed",
        "auth.password.changed",
    ] {
        assert!(text.contains(event), "no {event} event:\n{text}");
    }
    assert!(text.contains(&created.organization_id.to_string()));
    assert!(text.contains(&invitee_id));
}
