//! Team writes by API keys are limited to members, independently of the permission matrix.

mod common;

use std::time::Duration;

use ats_core::auth::permissions::BusinessUnitRole;
use ats_core::auth::{OrgRole, UserStatus};
use ats_core::ids::{OrganizationId, UserId};
use ats_core::{repo, testing};
use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};

use common::keys::key_request;
use common::team::{MailpitSender, assert_problem, invite, link_token, lookup};
use common::{AuthApp, call, send, session_for, session_request};

fn invitation(email: &str, role: &str) -> Value {
    json!({ "email": email, "org_role": role, "memberships": [] })
}

async fn create_key(app: &AuthApp, owner: &str, name: &str, grant: Value) -> String {
    let response = call(
        &app.router,
        "POST",
        "/v1/api-keys",
        owner,
        Some(json!({ "name": name, "grant": grant })),
    )
    .await;
    assert_eq!(response.status, 201, "{}", response.text);
    response.json()["key"].as_str().unwrap().to_owned()
}

async fn user_with_session(
    app: &AuthApp,
    org: OrganizationId,
    email: &str,
    role: OrgRole,
) -> (UserId, String) {
    let user = testing::insert_user(&app.pool, org, email, role, None).await;
    (user, session_for(&app.pool, org, user).await)
}

async fn assert_denied_without_changes(
    app: &AuthApp,
    mail: &MailpitSender,
    key: &str,
    method: &str,
    uri: &str,
    body: Option<&Value>,
) {
    assert_forbidden_without_changes(app, mail, key_request(method, uri, key, body, false)).await;
}

async fn assert_forbidden_without_changes(
    app: &AuthApp,
    mail: &MailpitSender,
    request: Request<Body>,
) {
    let method = request.method().clone();
    let uri = request.uri().clone();
    let mut before = Vec::new();
    for table in [
        "invitations",
        "invitation_memberships",
        "users",
        "business_unit_memberships",
        "sessions",
    ] {
        before.push((table, testing::snapshot(&app.pool, table).await));
    }
    let mail_before = mail.sent();
    let response = send(&app.router, request).await;
    assert_eq!(response.status, 403, "{method} {uri}: {}", response.text);
    assert_problem(&response, 403, "forbidden");
    for (table, rows) in before {
        assert_eq!(
            testing::snapshot(&app.pool, table).await,
            rows,
            "{method} {uri} changed {table}"
        );
    }
    assert_eq!(mail.sent(), mail_before, "{method} {uri} sent email");
}

#[tokio::test]
async fn api_keys_cannot_grant_or_manage_organization_roles_above_member() {
    let mail = MailpitSender::new();
    let app = AuthApp::with_email(mail.clone()).await;
    let (org, unit) = testing::create_organization(&app.pool, "key-team").await;
    let (owner, owner_session) =
        user_with_session(&app, org, "owner@example.com", OrgRole::Owner).await;
    let (_, admin_session) =
        user_with_session(&app, org, "admin@example.com", OrgRole::Admin).await;
    let (admin, _) = user_with_session(&app, org, "target@example.com", OrgRole::Admin).await;
    let (member, _) = user_with_session(&app, org, "member@example.com", OrgRole::Member).await;
    let admin_key = create_key(
        &app,
        &owner_session,
        "Provisioning",
        json!({ "role": "admin" }),
    )
    .await;
    let unit_key = create_key(
        &app,
        &owner_session,
        "Unit",
        json!({ "role": "recruiter", "business_unit_id": unit }),
    )
    .await;
    let memberships = json!([{ "business_unit_id": unit, "role": "recruiter" }]);
    let rename = json!({ "display_name": "Renamed" });
    let demote = json!({ "org_role": "member" });

    for role in ["admin", "owner"] {
        let email = format!("new-{role}@example.com");
        assert_denied_without_changes(
            &app,
            &mail,
            &admin_key,
            "POST",
            "/v1/invitations",
            Some(&invitation(&email, role)),
        )
        .await;

        let session = if role == "owner" {
            &owner_session
        } else {
            &admin_session
        };
        if role == "owner" {
            assert_forbidden_without_changes(
                &app,
                &mail,
                session_request(
                    "POST",
                    "/v1/invitations",
                    Some(&admin_session),
                    Some(&invitation(&email, role)),
                ),
            )
            .await;
        }
        let created = invite(&app, session, &email, role, json!([])).await;
        assert_eq!(created.status, 201, "{}", created.text);
        let invitation_id = created.json()["id"].as_str().unwrap().to_owned();
        let original_token = link_token(&mail.last().await.text, "/auth/accept-invitation");
        let invite_uri = format!("/v1/invitations/{invitation_id}");
        let resend_uri = format!("{invite_uri}/resend");
        for (method, uri, body) in [
            (
                "POST",
                "/v1/invitations",
                Some(invitation(&email, "member")),
            ),
            ("POST", resend_uri.as_str(), None),
            ("DELETE", invite_uri.as_str(), None),
        ] {
            assert_denied_without_changes(&app, &mail, &admin_key, method, uri, body.as_ref())
                .await;
            if role == "owner" {
                assert_forbidden_without_changes(
                    &app,
                    &mail,
                    session_request(method, uri, Some(&admin_session), body.as_ref()),
                )
                .await;
            }
            assert_eq!(lookup(&app, &original_token).await.status, 200);
        }
        assert_eq!(
            call(&app.router, "POST", &resend_uri, session, None)
                .await
                .status,
            200
        );
        assert_eq!(
            call(&app.router, "DELETE", &invite_uri, session, None)
                .await
                .status,
            204
        );

        // The same user can replace their own kind of privileged invitation with a member one.
        assert_eq!(
            invite(&app, session, &email, role, json!([])).await.status,
            201
        );
        assert_eq!(
            invite(&app, session, &email, "member", memberships.clone())
                .await
                .status,
            201
        );
    }
    for role in ["admin", "owner"] {
        assert_denied_without_changes(
            &app,
            &mail,
            &admin_key,
            "PATCH",
            &format!("/v1/users/{member}"),
            Some(&json!({ "org_role": role })),
        )
        .await;
    }
    for target in [owner, admin] {
        let uri = format!("/v1/users/{target}");
        for (method, path, body) in [
            ("PATCH", uri.clone(), Some(&rename)),
            ("PATCH", uri.clone(), Some(&demote)),
            ("PUT", format!("{uri}/memberships"), Some(&memberships)),
            ("POST", format!("{uri}/deactivate"), None),
            ("POST", format!("{uri}/reactivate"), None),
        ] {
            assert_denied_without_changes(&app, &mail, &admin_key, method, &path, body).await;
            if method == "PUT" {
                for session in [&admin_session, &owner_session] {
                    let response = call(&app.router, method, &path, session, body.cloned()).await;
                    assert_eq!(
                        common::team::error_codes(&response),
                        ["memberships.not_member"]
                    );
                }
            } else if target == owner {
                assert_forbidden_without_changes(
                    &app,
                    &mail,
                    session_request(method, &path, Some(&admin_session), body),
                )
                .await;
            }
        }
    }
    assert_forbidden_without_changes(
        &app,
        &mail,
        session_request(
            "PATCH",
            &format!("/v1/users/{member}"),
            Some(&admin_session),
            Some(&json!({ "org_role": "owner" })),
        ),
    )
    .await;
    let admin_uri = format!("/v1/users/{admin}");
    assert_eq!(
        call(
            &app.router,
            "POST",
            &format!("{admin_uri}/deactivate"),
            &admin_session,
            None
        )
        .await
        .status,
        200
    );
    for (method, path, body) in [
        ("PATCH", admin_uri.clone(), Some(&rename)),
        ("PATCH", admin_uri.clone(), Some(&demote)),
        (
            "PUT",
            format!("{admin_uri}/memberships"),
            Some(&memberships),
        ),
        ("POST", format!("{admin_uri}/deactivate"), None),
        ("POST", format!("{admin_uri}/reactivate"), None),
    ] {
        assert_denied_without_changes(&app, &mail, &admin_key, method, &path, body).await;
    }
    assert_eq!(
        call(
            &app.router,
            "POST",
            &format!("{admin_uri}/reactivate"),
            &admin_session,
            None
        )
        .await
        .status,
        200
    );
    assert_eq!(
        call(
            &app.router,
            "PATCH",
            &admin_uri,
            &admin_session,
            Some(rename.clone())
        )
        .await
        .status,
        200
    );
    assert_problem(
        &call(
            &app.router,
            "PUT",
            &format!("{admin_uri}/memberships"),
            &admin_session,
            Some(memberships.clone()),
        )
        .await,
        422,
        "validation-failed",
    );
    assert_eq!(
        call(
            &app.router,
            "PATCH",
            &admin_uri,
            &admin_session,
            Some(demote)
        )
        .await
        .status,
        200
    );

    let invite_member = json!({
        "email": "new-member@example.com", "org_role": "member", "memberships": memberships,
    });
    assert_denied_without_changes(
        &app,
        &mail,
        &unit_key,
        "POST",
        "/v1/invitations",
        Some(&invite_member),
    )
    .await;
    assert_problem(
        &send(
            &app.router,
            key_request("GET", "/v1/invitations", &unit_key, None, false),
        )
        .await,
        403,
        "forbidden",
    );
    let created = send(
        &app.router,
        key_request(
            "POST",
            "/v1/invitations",
            &admin_key,
            Some(&invite_member),
            false,
        ),
    )
    .await;
    assert_eq!(created.status, 201, "{}", created.text);
    assert_eq!(created.json()["memberships"], memberships);
    let invitation_id = created.json()["id"].as_str().unwrap().to_owned();
    let user = format!("/v1/users/{member}");
    for (method, path, body, expected) in [
        (
            "POST",
            format!("/v1/invitations/{invitation_id}/resend"),
            None,
            200,
        ),
        (
            "DELETE",
            format!("/v1/invitations/{invitation_id}"),
            None,
            204,
        ),
        ("PATCH", user.clone(), Some(&rename), 200),
        (
            "PUT",
            format!("{user}/memberships"),
            Some(&memberships),
            200,
        ),
        ("POST", format!("{user}/deactivate"), None, 200),
        ("POST", format!("{user}/reactivate"), None, 200),
    ] {
        assert_denied_without_changes(&app, &mail, &unit_key, method, &path, body).await;
        let response = send(
            &app.router,
            key_request(method, &path, &admin_key, body, false),
        )
        .await;
        assert_eq!(
            response.status, expected,
            "{method} {path}: {}",
            response.text
        );
    }
    let member_session = session_for(&app.pool, org, member).await;
    assert_member_has_no_privileged_access(&app, &member_session).await;
    let me = send(
        &app.router,
        key_request("GET", "/v1/me", &admin_key, None, false),
    )
    .await;
    assert_eq!(me.status, 200);
    let key_id = me.json()["api_key"]["id"].as_str().unwrap().to_owned();
    let revoked = call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{key_id}"),
        &owner_session,
        None,
    )
    .await;
    assert_eq!(revoked.status, 204);
    assert_problem(
        &send(
            &app.router,
            key_request("GET", "/v1/me", &admin_key, None, false),
        )
        .await,
        401,
        "unauthenticated",
    );
    assert_member_has_no_privileged_access(&app, &member_session).await;

    let promoted = call(
        &app.router,
        "PATCH",
        &user,
        &admin_session,
        Some(json!({ "org_role": "admin" })),
    )
    .await;
    assert_eq!(promoted.status, 200, "{}", promoted.text);
    assert_eq!(promoted.json()["org_role"], "admin");
    let promoted_to_owner = call(
        &app.router,
        "PATCH",
        &user,
        &owner_session,
        Some(json!({ "org_role": "owner" })),
    )
    .await;
    assert_eq!(promoted_to_owner.status, 200);
    assert_eq!(promoted_to_owner.json()["org_role"], "owner");
    for (method, path, body) in [
        ("PATCH", user.clone(), Some(rename)),
        ("POST", format!("{user}/deactivate"), None),
        ("POST", format!("{user}/reactivate"), None),
    ] {
        assert_eq!(
            call(&app.router, method, &path, &owner_session, body)
                .await
                .status,
            200
        );
    }
}

async fn assert_member_has_no_privileged_access(app: &AuthApp, session: &str) {
    let me = common::me(&app.router, session).await;
    assert_eq!(me.status, 200);
    assert_eq!(me.json()["user"]["org_role"], "member");
    for (method, uri) in [
        ("GET", "/v1/api-keys"),
        ("GET", "/v1/llm-credentials"),
        ("POST", "/v1/ai-audit-logs/verify"),
    ] {
        assert_problem(
            &call(&app.router, method, uri, session, None).await,
            403,
            "forbidden",
        );
    }
}

#[tokio::test]
async fn a_key_cannot_change_a_user_promoted_while_its_request_is_in_flight() {
    let app = AuthApp::new().await;
    let (org, unit) = testing::create_organization(&app.pool, "key-promotion").await;
    let owner =
        testing::insert_user(&app.pool, org, "owner@example.com", OrgRole::Owner, None).await;
    let owner_session = session_for(&app.pool, org, owner).await;
    let key = create_key(
        &app,
        &owner_session,
        "Provisioning",
        json!({"role":"admin"}),
    )
    .await;

    for (index, (method, suffix, body, status)) in [
        (
            "PATCH",
            "",
            Some(json!({ "display_name": "Unexpected rename" })),
            UserStatus::Active,
        ),
        (
            "PATCH",
            "",
            Some(json!({ "org_role": "member" })),
            UserStatus::Active,
        ),
        (
            "PUT",
            "/memberships",
            Some(json!([{ "business_unit_id": unit, "role": "interviewer" }])),
            UserStatus::Active,
        ),
        ("POST", "/deactivate", None, UserStatus::Active),
        ("POST", "/reactivate", None, UserStatus::Deactivated),
    ]
    .into_iter()
    .enumerate()
    {
        let member = testing::insert_user(
            &app.pool,
            org,
            &format!("target-{index}@example.com"),
            OrgRole::Member,
            None,
        )
        .await;
        session_for(&app.pool, org, member).await;
        testing::set_user_status(&app.pool, member, status).await;
        testing::insert_membership(&app.pool, org, member, unit, BusinessUnitRole::Recruiter).await;
        let sessions_before = testing::snapshot(&app.pool, "sessions").await;
        let uri = format!("/v1/users/{member}");
        let key_uri = format!("{uri}{suffix}");

        // Queue both requests behind the same organization lock, with the promotion first.
        let mut blocker = testing::tenant_tx(&app.pool, org).await;
        repo::organizations::lock(&mut blocker).await.unwrap();
        let pid = testing::backend_pid(&mut blocker).await;
        let original = repo::users::get(&mut blocker, member)
            .await
            .unwrap()
            .unwrap();
        let key_can_start = tokio::sync::Barrier::new(2);
        let promote = call(
            &app.router,
            "PATCH",
            &uri,
            &owner_session,
            Some(json!({ "org_role": "admin" })),
        );
        let mutate = async {
            key_can_start.wait().await;
            send(
                &app.router,
                key_request(method, &key_uri, &key, body.as_ref(), false),
            )
            .await
        };
        let release = async {
            testing::until_waiters_on(&app.pool, pid, 1).await;
            key_can_start.wait().await;
            testing::until_waiters_on(&app.pool, pid, 2).await;
            blocker.commit().await.unwrap();
        };
        let (promoted, denied, ()) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(promote, mutate, release)
        })
        .await
        .expect("both requests reached the organization lock");
        assert_eq!(promoted.status, 200, "{}", promoted.text);
        assert_eq!(denied.status, 403, "{method} {key_uri}: {}", denied.text);
        assert_problem(&denied, 403, "forbidden");

        let mut tx = testing::tenant_tx(&app.pool, org).await;
        let stored = repo::users::get(&mut tx, member).await.unwrap().unwrap();
        assert_eq!(stored.org_role, OrgRole::Admin);
        assert_eq!(stored.display_name, original.display_name);
        assert_eq!(stored.status, status);
        assert!(
            repo::memberships::for_user(&mut tx, member)
                .await
                .unwrap()
                .is_empty()
        );
        tx.commit().await.unwrap();
        assert_eq!(
            testing::snapshot(&app.pool, "sessions").await,
            sessions_before
        );
    }
}
