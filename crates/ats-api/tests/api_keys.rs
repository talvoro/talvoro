//! ATS-001 S8a: API keys (spec §5.5, §7.1, §7.7; ADR 0003 §3, §4).
//!
//! - AC 1: the endpoints of §7.7; Bearer authentication in `AuthContext`; a revoked or expired
//!   key is `401`; a key and a cookie in one request are `401`.
//! - AC 2: an admin key cannot call `api_keys.manage` or `llm_credentials.manage` operations
//!   (`403`); a business unit key sees only its unit and gets `404` for the others.
//! - AC 3: the key's shape, returned once, its display prefix, and no list carries the secret
//!   (the log half is `api_keys_privacy_logs.rs`).
//! - AC 4: a request that a key authenticates skips the `Origin` check; a cookie request, or one
//!   whose Bearer key does not authenticate, does not.
//! - S1 review: a request with a Bearer header never sets or clears the session cookie.

mod common;

use std::time::Duration;

use ats_core::auth::permissions::{ApiKeyGrant, BusinessUnitRole};
use ats_core::auth::{OrgRole, UserStatus};
use ats_core::ids::{BusinessUnitId, OrganizationId, UserId};
use ats_core::testing;
use serde_json::{Value, json};

use common::keys::key_request;
use common::{AuthApp, TestResponse, call, send, session_for, session_request};

struct Org {
    id: OrganizationId,
    unit: BusinessUnitId,
    other_unit: BusinessUnitId,
    owner: UserId,
    owner_token: String,
}

async fn org(app: &AuthApp, slug: &str) -> Org {
    let (id, unit) = testing::create_organization(&app.pool, slug).await;
    let other_unit = testing::create_business_unit(&app.pool, id, "Other unit").await;
    let owner = testing::insert_user(
        &app.pool,
        id,
        &format!("owner@{slug}.example"),
        OrgRole::Owner,
        None,
    )
    .await;
    let owner_token = session_for(&app.pool, id, owner).await;
    Org {
        id,
        unit,
        other_unit,
        owner,
        owner_token,
    }
}

async fn create(app: &AuthApp, token: &str, body: Value) -> TestResponse {
    call(&app.router, "POST", "/v1/api-keys", token, Some(body)).await
}

/// Creates a key through the API and returns its ID and full key.
async fn created(app: &AuthApp, token: &str, body: Value) -> (String, String) {
    let response = create(app, token, body).await;
    assert_eq!(response.status, 201, "{}", response.text);
    let json = response.json();
    (
        json["api_key"]["id"].as_str().unwrap().to_owned(),
        json["key"].as_str().unwrap().to_owned(),
    )
}

async fn with_key(
    app: &AuthApp,
    method: &str,
    uri: &str,
    key: &str,
    body: Option<Value>,
) -> TestResponse {
    send(
        &app.router,
        key_request(method, uri, key, body.as_ref(), false),
    )
    .await
}

fn shaped(key: &str) -> bool {
    let lower32 = |s: &str| s.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'));
    key.strip_prefix("tlv_")
        .and_then(|rest| rest.split_once('_'))
        .is_some_and(|(id, secret)| {
            id.len() == 16 && secret.len() == 52 && lower32(id) && lower32(secret)
        })
}

#[tokio::test]
async fn a_created_key_is_shown_once_and_authenticates_as_its_grant() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-keys").await;

    let response = create(
        &app,
        &acme.owner_token,
        json!({ "name": "  CI pipeline ", "grant": { "role": "admin" } }),
    )
    .await;
    assert_eq!(response.status, 201, "{}", response.text);
    assert_eq!(response.headers["cache-control"], "no-store");
    let body = response.json();
    let key = body["key"].as_str().unwrap();
    assert!(shaped(key), "{key}");
    let key_id = &key[4..20];
    let api_key = &body["api_key"];
    assert_eq!(api_key["name"], "CI pipeline");
    assert_eq!(api_key["display_prefix"], format!("tlv_{key_id}"));
    assert_eq!(
        api_key["grant"],
        json!({ "role": "admin", "business_unit_id": null })
    );
    assert_eq!(api_key["created_by"], acme.owner.to_string());
    assert_eq!(api_key["last_used_at"], Value::Null);
    assert_eq!(api_key["revoked_at"], Value::Null);

    // The key authenticates: `Me` names the key, not a user.
    let me = with_key(&app, "GET", "/v1/me", key, None).await;
    assert_eq!(me.status, 200, "{}", me.text);
    let me = me.json();
    assert_eq!(me["user"], Value::Null);
    assert_eq!(me["api_key"]["id"], api_key["id"]);
    assert_eq!(me["api_key"]["display_prefix"], api_key["display_prefix"]);
    assert_eq!(me["organization"]["id"], acme.id.to_string());
    let organization: Vec<&str> = me["permissions"]["organization"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap())
        .collect();
    assert!(organization.contains(&"business_units.manage"));
    for never in [
        "api_keys.manage",
        "llm_credentials.manage",
        "privacy.manage",
        "owners.manage",
    ] {
        assert!(!organization.contains(&never), "{never}");
    }

    // The list shows the key's prefix and its first use, never the key or its secret.
    let list = call(&app.router, "GET", "/v1/api-keys", &acme.owner_token, None).await;
    assert_eq!(list.status, 200, "{}", list.text);
    assert!(!list.text.contains(key), "{}", list.text);
    assert!(!list.text.contains(&key[21..]), "{}", list.text);
    let listed = &list.json()["api_keys"][0];
    assert_eq!(listed["display_prefix"], api_key["display_prefix"]);
    assert_eq!(listed["last_used_at"], "2026-11-30T10:00:00Z");
    assert!(listed.get("key").is_none());
}

#[tokio::test]
async fn revoked_expired_unknown_and_malformed_keys_get_the_same_401() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-revoke").await;
    let (id, key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Revoked", "grant": { "role": "admin" } }),
    )
    .await;
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &key, None).await.status,
        200
    );

    let revoked = call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{id}"),
        &acme.owner_token,
        None,
    )
    .await;
    assert_eq!(revoked.status, 204, "{}", revoked.text);
    let refused = with_key(&app, "GET", "/v1/me", &key, None).await;
    refused.assert_problem(
        "urn:talvoro:problem:unauthenticated",
        "Unauthenticated",
        401,
        "/v1/me",
    );
    // Idempotent, and the list shows when.
    let again = call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{id}"),
        &acme.owner_token,
        None,
    )
    .await;
    assert_eq!(again.status, 204);
    let list = call(&app.router, "GET", "/v1/api-keys", &acme.owner_token, None).await;
    assert_eq!(
        list.json()["api_keys"][0]["revoked_at"],
        "2026-11-30T10:00:00Z"
    );

    // Expiry is measured on the clock.
    let (_, expiring) = created(
        &app,
        &acme.owner_token,
        json!({
            "name": "Expiring",
            "grant": { "role": "admin" },
            "expires_at": "2026-11-30T11:00:00Z",
        }),
    )
    .await;
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &expiring, None)
            .await
            .status,
        200
    );
    app.clock.advance(Duration::from_secs(3600));
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &expiring, None)
            .await
            .status,
        401
    );

    // A well-formed key nobody issued, one with the right key ID and another secret, and
    // garbage.
    let unknown = ats_core::auth::api_keys::ApiKeyToken::generate();
    let (_, live) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Live", "grant": { "role": "admin" } }),
    )
    .await;
    let forged = format!("{}{}", &live[..21], &unknown.expose()[21..]);
    for bad in [
        unknown.expose(),
        forged.as_str(),
        "tlv_x",
        "not a key",
        &live.to_uppercase(),
    ] {
        let response = with_key(&app, "GET", "/v1/me", bad, None).await;
        assert_eq!(response.status, 401, "{bad}: {}", response.text);
        assert_eq!(
            response.json()["type"],
            "urn:talvoro:problem:unauthenticated"
        );
    }
    // Another scheme, and two Bearer headers.
    for headers in [
        vec![format!("Basic {live}")],
        vec![format!("Bearer {live}"), format!("Bearer {live}")],
    ] {
        let mut builder = axum::http::Request::get("/v1/me");
        for value in &headers {
            builder = builder.header("authorization", value);
        }
        let response = send(
            &app.router,
            builder.body(axum::body::Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(response.status, 401, "{headers:?}");
    }
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &live, None).await.status,
        200
    );
}

#[tokio::test]
async fn a_key_and_a_cookie_in_one_request_are_refused() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-both").await;
    let (_, key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Both", "grant": { "role": "admin" } }),
    )
    .await;
    for (method, uri, body) in [
        ("GET", "/v1/me", None),
        ("GET", "/v1/business-units", None),
        (
            "POST",
            "/v1/business-units",
            Some(json!({ "name": "Both ways", "country_code": "BR" })),
        ),
    ] {
        let mut request = key_request(method, uri, &key, body.as_ref(), true);
        request.headers_mut().insert(
            "cookie",
            format!("__Host-talvoro_session={}", acme.owner_token)
                .parse()
                .unwrap(),
        );
        let response = send(&app.router, request).await;
        assert_eq!(response.status, 401, "{method} {uri}: {}", response.text);
        assert_eq!(
            response.json()["type"],
            "urn:talvoro:problem:unauthenticated"
        );
    }
    // Nothing was created, and the session still works.
    let units = call(
        &app.router,
        "GET",
        "/v1/business-units",
        &acme.owner_token,
        None,
    )
    .await;
    assert_eq!(units.json()["business_units"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn keys_keep_working_after_their_creator_is_deactivated_and_record_use_once_a_minute() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-creator").await;
    let admin = testing::insert_user(
        &app.pool,
        acme.id,
        "admin@acme-creator.example",
        OrgRole::Admin,
        None,
    )
    .await;
    let admin_token = session_for(&app.pool, acme.id, admin).await;
    let (_, key) = created(
        &app,
        &admin_token,
        json!({ "name": "Survives", "grant": { "role": "admin" } }),
    )
    .await;
    testing::set_user_status(&app.pool, admin, UserStatus::Deactivated).await;
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &key, None).await.status,
        200
    );

    let last_used = || async {
        let list = call(&app.router, "GET", "/v1/api-keys", &acme.owner_token, None).await;
        list.json()["api_keys"][0]["last_used_at"].clone()
    };
    assert_eq!(last_used().await, "2026-11-30T10:00:00Z");
    app.clock.advance(Duration::from_secs(59));
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &key, None).await.status,
        200
    );
    assert_eq!(last_used().await, "2026-11-30T10:00:00Z");
    app.clock.advance(Duration::from_secs(1));
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &key, None).await.status,
        200
    );
    assert_eq!(last_used().await, "2026-11-30T10:01:00Z");
}

#[tokio::test]
async fn an_admin_key_cannot_manage_keys_or_llm_credentials() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-admin-key").await;
    let (id, key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Admin", "grant": { "role": "admin" } }),
    )
    .await;
    for (method, uri, body) in [
        ("GET", "/v1/api-keys".to_owned(), None),
        (
            "POST",
            "/v1/api-keys".to_owned(),
            Some(json!({ "name": "Child", "grant": { "role": "admin" } })),
        ),
        (
            "POST",
            "/v1/api-keys".to_owned(),
            Some(json!({
                "name": "Unit child",
                "grant": { "role": "recruiter", "business_unit_id": acme.unit },
            })),
        ),
        ("DELETE", format!("/v1/api-keys/{id}"), None),
        ("GET", "/v1/llm-credentials".to_owned(), None),
        (
            "PUT",
            "/v1/llm-credentials".to_owned(),
            Some(json!({ "provider": "anthropic", "model": "m", "api_key": "sk-x" })),
        ),
        ("DELETE", "/v1/llm-credentials".to_owned(), None),
    ] {
        let response = with_key(&app, method, &uri, &key, body).await;
        assert_eq!(response.status, 403, "{method} {uri}: {}", response.text);
        assert_eq!(response.json()["type"], "urn:talvoro:problem:forbidden");
    }
    // The key itself was not revoked, and no key was created.
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &key, None).await.status,
        200
    );
    let list = call(&app.router, "GET", "/v1/api-keys", &acme.owner_token, None).await;
    assert_eq!(list.json()["api_keys"].as_array().unwrap().len(), 1);

    // It does hold the rest of the admin row: it creates a unit, and invites someone in the
    // name of the user who created it.
    let unit = with_key(
        &app,
        "POST",
        "/v1/business-units",
        &key,
        Some(json!({ "name": "Made by a key", "country_code": "BR" })),
    )
    .await;
    assert_eq!(unit.status, 201, "{}", unit.text);
}

/// ADR 0004: an API key never verifies the AI audit chain, whatever its grant, even one an owner
/// created. A refused key does not use up the organization's five runs an hour either.
#[tokio::test]
async fn no_key_verifies_the_ai_audit_chain() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-verify-key").await;
    let (_, admin_key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Admin", "grant": { "role": "admin" } }),
    )
    .await;
    let (_, unit_key) = created(
        &app,
        &acme.owner_token,
        json!({
            "name": "Unit",
            "grant": { "role": "hiring_manager", "business_unit_id": acme.unit },
        }),
    )
    .await;
    for _ in 0..3 {
        for key in [&admin_key, &unit_key] {
            let refused = with_key(&app, "POST", "/v1/ai-audit-logs/verify", key, None).await;
            assert_eq!(refused.status, 403, "{}", refused.text);
            assert_eq!(refused.json()["type"], "urn:talvoro:problem:forbidden");
        }
    }
    let verified = |rows: Vec<String>| {
        rows.iter()
            .filter(|row| row.contains("ai_audit.chain_verified"))
            .count()
    };
    assert_eq!(
        verified(testing::snapshot(&app.pool, "audit_logs").await),
        0,
        "a refused key records no run"
    );
    // The owner still has all five runs of the hour.
    for _ in 0..5 {
        let run = call(
            &app.router,
            "POST",
            "/v1/ai-audit-logs/verify",
            &acme.owner_token,
            None,
        )
        .await;
        assert_eq!(run.status, 200, "{}", run.text);
    }
    assert_eq!(
        verified(testing::snapshot(&app.pool, "audit_logs").await),
        5
    );
}

#[tokio::test]
async fn a_business_unit_key_sees_only_its_unit() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-unit-key").await;
    let globex = org(&app, "globex-unit-key").await;
    let (_, key) = created(
        &app,
        &acme.owner_token,
        json!({
            "name": "Recruiting bot",
            "grant": { "role": "recruiter", "business_unit_id": acme.unit },
        }),
    )
    .await;

    let units = with_key(&app, "GET", "/v1/business-units", &key, None).await;
    assert_eq!(units.status, 200, "{}", units.text);
    let ids: Vec<String> = units.json()["business_units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|unit| unit["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, [acme.unit.to_string()]);
    let me = with_key(&app, "GET", "/v1/me", &key, None).await.json();
    assert_eq!(me["business_units"][0]["role"], "recruiter");
    assert_eq!(
        me["permissions"]["organization"],
        json!(["organization.read"])
    );

    for suffix in ["", "/members", "/candidates"] {
        let own = with_key(
            &app,
            "GET",
            &format!("/v1/business-units/{}{suffix}", acme.unit),
            &key,
            None,
        )
        .await;
        assert_eq!(own.status, 200, "{suffix}: {}", own.text);
        // Another unit of its own organization is as invisible as one of another organization.
        for other in [acme.other_unit, globex.unit] {
            let response = with_key(
                &app,
                "GET",
                &format!("/v1/business-units/{other}{suffix}"),
                &key,
                None,
            )
            .await;
            assert_eq!(response.status, 404, "{other}{suffix}: {}", response.text);
            assert_eq!(response.json()["type"], "urn:talvoro:problem:not-found");
        }
    }
    let created_candidate = with_key(
        &app,
        "POST",
        &format!("/v1/business-units/{}/candidates", acme.other_unit),
        &key,
        Some(json!({ "full_name": "Elsewhere", "email": "e@example.com", "country_code": "DE" })),
    )
    .await;
    assert_eq!(created_candidate.status, 404, "{}", created_candidate.text);
    // Organization-wide operations it does not hold are `403`.
    for uri in ["/v1/users", "/v1/invitations", "/v1/audit-logs"] {
        assert_eq!(
            with_key(&app, "GET", uri, &key, None).await.status,
            403,
            "{uri}"
        );
    }
    // A candidate it creates names the key, not a user.
    let candidate = with_key(
        &app,
        "POST",
        &format!("/v1/business-units/{}/candidates", acme.unit),
        &key,
        Some(json!({ "full_name": "Keyed In", "email": "k@example.com", "country_code": "DE" })),
    )
    .await;
    assert_eq!(candidate.status, 201, "{}", candidate.text);
}

#[tokio::test]
async fn requests_a_key_authenticates_skip_the_origin_check_and_no_others_do() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-origin").await;
    let (id, key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "No origin", "grant": { "role": "admin" } }),
    )
    .await;
    let body = |n: u32| json!({ "name": format!("Unit {n}"), "country_code": "BR" });

    // A key: no `Origin` needed.
    let response = send(
        &app.router,
        key_request("POST", "/v1/business-units", &key, Some(&body(1)), false),
    )
    .await;
    assert_eq!(response.status, 201, "{}", response.text);

    // A cookie: `Origin` needed.
    let mut request = session_request(
        "POST",
        "/v1/business-units",
        Some(&acme.owner_token),
        Some(&body(2)),
    );
    request.headers_mut().remove("origin");
    let response = send(&app.router, request).await;
    assert_eq!(response.status, 403, "{}", response.text);
    assert_eq!(response.json()["type"], "urn:talvoro:problem:csrf-rejected");

    // A Bearer header that does not authenticate is not exempt: without `Origin` it is
    // rejected as CSRF; with the right `Origin` it reaches the handler, which refuses the key.
    let revoked = call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{id}"),
        &acme.owner_token,
        None,
    )
    .await;
    assert_eq!(revoked.status, 204);
    let unknown = ats_core::auth::api_keys::ApiKeyToken::generate();
    for bad in [key.as_str(), unknown.expose(), "garbage"] {
        let response = send(
            &app.router,
            key_request("POST", "/v1/business-units", bad, Some(&body(3)), false),
        )
        .await;
        assert_eq!(response.status, 403, "{bad}: {}", response.text);
        assert_eq!(response.json()["type"], "urn:talvoro:problem:csrf-rejected");
        let response = send(
            &app.router,
            key_request("POST", "/v1/business-units", bad, Some(&body(3)), true),
        )
        .await;
        assert_eq!(response.status, 401, "{bad}: {}", response.text);
    }

    // A valid key sent with a session cookie is not exempt either.
    let (_, live) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Live", "grant": { "role": "admin" } }),
    )
    .await;
    let mut request = key_request("POST", "/v1/business-units", &live, Some(&body(4)), false);
    request.headers_mut().insert(
        "cookie",
        format!("__Host-talvoro_session={}", acme.owner_token)
            .parse()
            .unwrap(),
    );
    let response = send(&app.router, request).await;
    assert_eq!(response.status, 403, "{}", response.text);
    assert_eq!(response.json()["type"], "urn:talvoro:problem:csrf-rejected");

    let units = call(
        &app.router,
        "GET",
        "/v1/business-units",
        &acme.owner_token,
        None,
    )
    .await;
    assert_eq!(units.json()["business_units"].as_array().unwrap().len(), 3);
}

struct OriginKeys {
    live: String,
    unknown: String,
    wrong_secret: String,
    revoked: String,
    expired: String,
}

impl OriginKeys {
    fn invalid(&self) -> [&str; 4] {
        [
            &self.unknown,
            &self.wrong_secret,
            &self.revoked,
            &self.expired,
        ]
    }
}

async fn origin_keys(app: &AuthApp, owner_token: &str) -> OriginKeys {
    use ats_core::auth::api_keys::ApiKeyToken;

    let (_, live) = created(
        app,
        owner_token,
        json!({"name": "Live", "grant": {"role": "admin"}}),
    )
    .await;
    let (revoked_id, revoked) = created(
        app,
        owner_token,
        json!({"name": "Revoked", "grant": {"role": "admin"}}),
    )
    .await;
    assert_eq!(
        call(
            &app.router,
            "DELETE",
            &format!("/v1/api-keys/{revoked_id}"),
            owner_token,
            None,
        )
        .await
        .status,
        204,
    );
    let (_, expired) = created(
        app,
        owner_token,
        json!({
            "name": "Expired", "grant": {"role": "admin"},
            "expires_at": "2026-11-30T10:00:01Z",
        }),
    )
    .await;
    assert_eq!(
        with_key(app, "GET", "/v1/me", &live, None).await.status,
        200
    );
    app.clock.advance(Duration::from_secs(61));
    let unknown = ApiKeyToken::generate();
    let wrong_secret = format!("{}{}", &live[..21], &unknown.expose()[21..]);
    OriginKeys {
        live,
        unknown: unknown.expose().to_owned(),
        wrong_secret,
        revoked,
        expired,
    }
}

/// Session routes check Origin before refusing any Authorization header.
#[tokio::test]
async fn a_bearer_request_never_sets_or_clears_a_session() {
    use ats_core::email::RecordingEmailSender;
    use common::team::{
        OWNER_EMAIL, OWNER_PASSWORD, accept, assert_problem, invite, recorded_token,
    };
    use std::sync::Arc;

    let mail = Arc::new(RecordingEmailSender::new());
    let app = AuthApp::with_email(mail.clone()).await;
    let acme = common::team::org(&app, "acme-no-cookie").await;
    let keys = origin_keys(&app, &acme.owner_token).await;
    let authorization: Vec<_> = std::iter::once(keys.live.as_str())
        .chain(keys.invalid())
        .map(|key| format!("Bearer {key}"))
        .chain(std::iter::once("Basic Zml4dHVyZQ==".to_owned()))
        .collect();
    assert_eq!(
        invite(
            &app,
            &acme.owner_token,
            "invitee@example.com",
            "member",
            json!([])
        )
        .await
        .status,
        201,
    );
    let invitation_token = recorded_token(&mail, "/auth/accept-invitation");
    let sessions = testing::snapshot(&app.pool, "sessions").await;
    let users = testing::snapshot(&app.pool, "users").await;
    let invitations = testing::snapshot(&app.pool, "invitations").await;
    let keys = testing::snapshot(&app.pool, "api_keys").await;

    for (method, uri, body) in [
        (
            "POST",
            "/v1/auth/sessions",
            Some(json!({
                "organization_slug": acme.slug,
                "email": OWNER_EMAIL,
                "password": OWNER_PASSWORD,
            })),
        ),
        ("DELETE", "/v1/auth/sessions/current", None),
        (
            "POST",
            "/v1/invitations/accept",
            Some(json!({
                "token": invitation_token,
                "display_name": "Invitee",
                "password": "a long new password",
            })),
        ),
    ] {
        for authorization in &authorization {
            for (origin, status, problem) in [
                (Some(common::ORIGIN), 401, "unauthenticated"),
                (Some("https://foreign.example"), 403, "csrf-rejected"),
                (None, 403, "csrf-rejected"),
            ] {
                for cookie in [None, Some(acme.owner_token.as_str())] {
                    let mut request = session_request(method, uri, cookie, body.as_ref());
                    request.headers_mut().remove("origin");
                    if let Some(origin) = origin {
                        request
                            .headers_mut()
                            .insert("origin", origin.parse().unwrap());
                    }
                    request
                        .headers_mut()
                        .insert("authorization", authorization.parse().unwrap());
                    let response = send(&app.router, request).await;
                    assert_problem(&response, status, problem);
                    assert!(!response.headers.contains_key("set-cookie"));
                }
            }
        }
    }
    assert_eq!(testing::snapshot(&app.pool, "sessions").await, sessions);
    assert_eq!(testing::snapshot(&app.pool, "users").await, users);
    assert_eq!(
        testing::snapshot(&app.pool, "invitations").await,
        invitations
    );
    assert_eq!(testing::snapshot(&app.pool, "api_keys").await, keys);
    assert_eq!(common::me(&app.router, &acme.owner_token).await.status, 200);
    assert_eq!(
        common::sign_in(&app.router, &acme.slug, OWNER_EMAIL, OWNER_PASSWORD)
            .await
            .status,
        200
    );
    assert_eq!(
        accept(&app, &invitation_token, "Invitee", "a long new password")
            .await
            .status,
        200
    );
}

#[tokio::test]
async fn creation_checks_ids_then_permission_then_input_then_names() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-create").await;
    let globex = org(&app, "globex-create").await;
    let member = testing::insert_user(
        &app.pool,
        acme.id,
        "member@acme-create.example",
        OrgRole::Member,
        None,
    )
    .await;
    testing::insert_membership(
        &app.pool,
        acme.id,
        member,
        acme.unit,
        BusinessUnitRole::Recruiter,
    )
    .await;
    let member_token = session_for(&app.pool, acme.id, member).await;

    // Another organization's unit, or none at all: `404`, whoever asks.
    for token in [&acme.owner_token, &member_token] {
        for unit in [globex.unit.to_string(), uuid::Uuid::new_v4().to_string()] {
            let response = create(
                &app,
                token,
                json!({ "name": "X", "grant": { "role": "recruiter", "business_unit_id": unit } }),
            )
            .await;
            assert_eq!(response.status, 404, "{}", response.text);
        }
    }
    // A member: `403`, for every operation.
    let response = create(
        &app,
        &member_token,
        json!({ "name": "X", "grant": { "role": "admin" } }),
    )
    .await;
    assert_eq!(response.status, 403);
    assert_eq!(
        call(&app.router, "GET", "/v1/api-keys", &member_token, None)
            .await
            .status,
        403
    );
    // Validation, with stable codes.
    let codes = |response: &TestResponse| -> Vec<String> {
        assert_eq!(response.status, 422, "{}", response.text);
        response.json()["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["code"].as_str().map(str::to_owned))
            .collect()
    };
    let response = create(
        &app,
        &acme.owner_token,
        json!({
            "name": " ",
            "grant": { "role": "admin", "business_unit_id": acme.unit },
            "expires_at": "2026-11-30T09:00:00Z",
        }),
    )
    .await;
    assert_eq!(
        codes(&response),
        [
            "name.invalid_length",
            "grant.business_unit_id.not_allowed",
            "expires_at.in_past"
        ]
    );
    let response = create(
        &app,
        &acme.owner_token,
        json!({ "name": "x".repeat(81), "grant": { "role": "interviewer" }, "expires_at": "soon" }),
    )
    .await;
    assert_eq!(
        codes(&response),
        [
            "name.invalid_length",
            "grant.business_unit_id.required",
            "expires_at.invalid"
        ]
    );
    testing::set_business_unit_state(&app.pool, acme.other_unit, true, false).await;
    let response = create(
        &app,
        &acme.owner_token,
        json!({
            "name": "Archived",
            "grant": { "role": "recruiter", "business_unit_id": acme.other_unit },
        }),
    )
    .await;
    assert_eq!(codes(&response), ["grant.business_unit_id.archived"]);
    let response = create(
        &app,
        &acme.owner_token,
        json!({ "name": "Extra", "grant": { "role": "admin" }, "secret": "mine" }),
    )
    .await;
    assert_eq!(response.status, 422, "{}", response.text);

    // Names are unique among keys that are not revoked.
    let (first, _) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Nightly", "grant": { "role": "admin" } }),
    )
    .await;
    let duplicate = create(
        &app,
        &acme.owner_token,
        json!({ "name": " Nightly", "grant": { "role": "admin" } }),
    )
    .await;
    assert_eq!(duplicate.status, 409, "{}", duplicate.text);
    assert_eq!(duplicate.json()["type"], "urn:talvoro:problem:conflict");
    // Another organization may use the name, and so may this one after a revocation.
    created(
        &app,
        &globex.owner_token,
        json!({ "name": "Nightly", "grant": { "role": "admin" } }),
    )
    .await;
    call(
        &app.router,
        "DELETE",
        &format!("/v1/api-keys/{first}"),
        &acme.owner_token,
        None,
    )
    .await;
    created(
        &app,
        &acme.owner_token,
        json!({ "name": "Nightly", "grant": { "role": "admin" } }),
    )
    .await;
}

#[tokio::test]
async fn keys_of_another_organization_cannot_be_listed_or_revoked() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme-foreign").await;
    let globex = org(&app, "globex-foreign").await;
    let (globex_key_id, globex_key) = created(
        &app,
        &globex.owner_token,
        json!({ "name": "Globex", "grant": { "role": "admin" } }),
    )
    .await;
    for raw in [globex_key_id.as_str(), "not-a-uuid"] {
        let response = call(
            &app.router,
            "DELETE",
            &format!("/v1/api-keys/{raw}"),
            &acme.owner_token,
            None,
        )
        .await;
        assert_eq!(response.status, 404, "{}", response.text);
    }
    assert_eq!(
        with_key(&app, "GET", "/v1/me", &globex_key, None)
            .await
            .status,
        200
    );
    let list = call(&app.router, "GET", "/v1/api-keys", &acme.owner_token, None).await;
    assert_eq!(list.json()["api_keys"], json!([]));

    // The table holds only the secret's hash: neither the key nor its secret is stored.
    let mut tx = testing::tenant_tx(&app.pool, globex.id).await;
    assert_eq!(testing::count_rows(&mut tx, "api_keys").await, 1);
    tx.commit().await.unwrap();
    let stored: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT key_id, secret_hash FROM api_keys WHERE organization_id = $1")
            .bind(globex.id.as_uuid())
            .fetch_all(&app.pool)
            .await
            .unwrap();
    // Row-level security hides the row outside a tenant transaction: nothing leaks to a plain
    // query.
    assert!(stored.is_empty());
    let token = ats_core::auth::api_keys::ApiKeyToken::parse(&globex_key).unwrap();
    let mut tx = testing::tenant_tx(&app.pool, globex.id).await;
    let row = testing::api_keys::stored_columns(&mut tx).await;
    tx.commit().await.unwrap();
    assert_eq!(row.len(), 1);
    assert_eq!(row[0].0, token.key_id());
    assert_eq!(row[0].1, token.secret_hash().to_vec());
    assert!(!row[0].2.contains(&globex_key[21..]));
}

#[tokio::test]
async fn an_admin_key_invites_in_the_name_of_its_creator() {
    let email = std::sync::Arc::new(ats_core::email::RecordingEmailSender::new());
    let app = AuthApp::with_email(email.clone()).await;
    let acme = org(&app, "acme-invite").await;
    let (_, key) = created(
        &app,
        &acme.owner_token,
        json!({ "name": "Onboarding", "grant": { "role": "admin" } }),
    )
    .await;
    let response = with_key(
        &app,
        "POST",
        "/v1/invitations",
        &key,
        Some(json!({ "email": "new@acme-invite.example", "org_role": "member" })),
    )
    .await;
    assert_eq!(response.status, 201, "{}", response.text);
    assert_eq!(response.json()["invited_by"], acme.owner.to_string());
}

#[tokio::test]
async fn a_key_cannot_change_its_creators_password_and_can_edit_a_demoted_creator() {
    use common::team::{OWNER_EMAIL, OWNER_PASSWORD, assert_problem};

    let app = AuthApp::new().await;
    let acme = common::team::org(&app, "acme-password").await;
    let second_session = session_for(&app.pool, acme.id, acme.owner).await;
    let (_, key) = created(
        &app,
        &acme.owner_token,
        json!({"name": "Team automation", "grant": {"role": "admin"}}),
    )
    .await;
    let new_password = "a different password";
    let response = with_key(
        &app,
        "POST",
        "/v1/me/password",
        &key,
        Some(json!({"current_password": OWNER_PASSWORD, "new_password": new_password})),
    )
    .await;
    assert_problem(&response, 403, "forbidden");
    for session in [&acme.owner_token, &second_session] {
        assert_eq!(common::me(&app.router, session).await.status, 200);
    }
    assert_eq!(
        common::sign_in(&app.router, &acme.slug, OWNER_EMAIL, new_password)
            .await
            .status,
        401,
    );
    assert_eq!(
        common::sign_in(&app.router, &acme.slug, OWNER_EMAIL, OWNER_PASSWORD)
            .await
            .status,
        200,
    );

    let second_owner = testing::insert_user(
        &app.pool,
        acme.id,
        "second-owner@example.com",
        OrgRole::Owner,
        None,
    )
    .await;
    let owner_session = session_for(&app.pool, acme.id, second_owner).await;
    let uri = format!("/v1/users/{}", acme.owner);
    let demoted = call(
        &app.router,
        "PATCH",
        &uri,
        &owner_session,
        Some(json!({"org_role": "member"})),
    )
    .await;
    assert_eq!(demoted.status, 200);
    let renamed = with_key(
        &app,
        "PATCH",
        &uri,
        &key,
        Some(json!({"display_name": "Renamed member"})),
    )
    .await;
    assert_eq!(renamed.status, 200);
    assert_eq!(renamed.json()["display_name"], "Renamed member");
    assert_eq!(renamed.json()["org_role"], "member");
}

#[tokio::test]
async fn community_rejects_unsupported_key_grants_at_creation_and_authentication() {
    let app = AuthApp::new().await;
    let acme = org(&app, "unsupported-keys").await;
    testing::set_business_unit_state(&app.pool, acme.unit, false, true).await;
    for role in ["client_reviewer", "owner", "member", "unknown"] {
        let response = create(
            &app,
            &acme.owner_token,
            json!({ "name": "Unsupported", "grant": { "role": role, "business_unit_id": acme.unit } }),
        ).await;
        assert_eq!(response.status, 422, "{role}");
        common::team::assert_problem(&response, 422, "validation-failed");
    }
    assert!(testing::snapshot(&app.pool, "api_keys").await.is_empty());

    let reviewer = testing::api_keys::insert_api_key(
        &app.pool,
        acme.id,
        acme.owner,
        "Stored reviewer",
        ApiKeyGrant::BusinessUnit {
            business_unit_id: acme.unit,
            role: BusinessUnitRole::ClientReviewer,
        },
        common::start_time(),
        None,
    )
    .await;
    let (_, control) = created(
        &app,
        &acme.owner_token,
        json!({"name": "Control", "grant": {"role": "admin"}}),
    )
    .await;
    assert_eq!(
        with_key(&app, "GET", "/v1/users", &control, None)
            .await
            .status,
        200
    );
    let unknown = ats_core::auth::api_keys::ApiKeyToken::generate();
    for uri in [
        "/v1/users".to_owned(),
        "/v1/me".to_owned(),
        format!("/v1/business-units/{}/members", acme.unit),
    ] {
        let refused = with_key(&app, "GET", &uri, reviewer.token.expose(), None).await;
        let unknown = with_key(&app, "GET", &uri, unknown.expose(), None).await;
        assert_eq!(refused.status, 401);
        common::team::assert_problem(&refused, 401, "unauthenticated");
        assert_eq!(refused.json()["detail"], unknown.json()["detail"]);
    }
    for key in testing::api_keys::keys_with_inconsistent_grants(
        &app.pool,
        acme.id,
        acme.owner,
        acme.unit,
        common::start_time(),
    )
    .await
    {
        let response = with_key(&app, "GET", "/v1/users", key.token.expose(), None).await;
        common::team::assert_problem(&response, 401, "unauthenticated");
    }
    let mut tx = testing::tenant_tx(&app.pool, acme.id).await;
    assert_eq!(
        ats_core::repo::api_keys::get(&mut tx, reviewer.id)
            .await
            .unwrap()
            .unwrap()
            .last_used_at,
        None
    );
}

#[tokio::test]
async fn key_issuance_uses_the_issuer_and_unit_state_committed_under_the_lock() {
    use ats_core::repo;

    let app = AuthApp::new().await;
    let acme = org(&app, "key-issuance-state").await;
    let admin = testing::insert_user(
        &app.pool,
        acme.id,
        "admin@example.com",
        OrgRole::Admin,
        None,
    )
    .await;
    let admin_token = session_for(&app.pool, acme.id, admin).await;

    for (name, issuer, expected) in [
        ("Demoted issuer", &admin_token, 403),
        ("Archived unit", &acme.owner_token, 422),
    ] {
        let mut blocker = testing::tenant_tx(&app.pool, acme.id).await;
        repo::organizations::lock(&mut blocker).await.unwrap();
        let pid = testing::backend_pid(&mut blocker).await;
        if expected == 403 {
            repo::users::update(&mut blocker, admin, "Former admin", OrgRole::Member)
                .await
                .unwrap()
                .unwrap();
        } else {
            assert!(
                repo::business_units::archive(&mut blocker, acme.unit, common::start_time())
                    .await
                    .unwrap()
            );
        }
        let issue = create(
            &app,
            issuer,
            json!({"name": name, "grant": {"role": "recruiter", "business_unit_id": acme.unit}}),
        );
        let commit = async {
            common::team::until_organization_lock_waiter(&app.pool, pid).await;
            blocker.commit().await.unwrap();
        };
        let (response, ()) = tokio::time::timeout(Duration::from_secs(10), async {
            tokio::join!(issue, commit)
        })
        .await
        .expect("issuance waited for the organization lock");
        assert_eq!(response.status, expected, "{name}");
        let mut tx = testing::tenant_tx(&app.pool, acme.id).await;
        assert!(!repo::api_keys::name_taken(&mut tx, name).await.unwrap());
    }
}

#[tokio::test]
async fn public_routes_apply_origin_and_ignore_authorization_where_they_accept_no_key() {
    use common::team::{
        MailpitSender, OWNER_EMAIL, OWNER_PASSWORD, accept, assert_problem, invite, link_token,
        public_post,
    };

    let mail = MailpitSender::new();
    let app = AuthApp::with_email(mail.clone()).await;
    let acme = common::team::org(&app, "public-origin").await;
    let keys = origin_keys(&app, &acme.owner_token).await;
    let before = testing::snapshot(&app.pool, "api_keys").await;
    let invitation_email = "member@example.com";
    assert_eq!(
        invite(
            &app,
            &acme.owner_token,
            invitation_email,
            "member",
            json!([])
        )
        .await
        .status,
        201
    );
    let invitation = link_token(&mail.last().await.text, "/auth/accept-invitation");
    let lookup = json!({"token": invitation});
    let accept_path = "/v1/invitations/accept";
    let accept_body =
        json!({"token": invitation, "display_name": "Invitee", "password": "a long new password"});
    let reset_path = "/v1/auth/password-reset";
    let confirm_path = "/v1/auth/password-reset/confirm";
    let reset_body = json!({"organization_slug": acme.slug, "email": OWNER_EMAIL});
    let no_header = public_post(&app, "/v1/invitations/lookup", lookup.clone()).await;
    assert_eq!(no_header.status, 200);

    let authorization = [
        Some(format!("Bearer {}", keys.live)),
        Some(format!("Bearer {}", keys.live)),
        Some(format!("Bearer {}", keys.unknown)),
        Some(format!("Bearer {}", keys.revoked)),
        Some("Basic Zml4dHVyZQ==".to_owned()),
        None,
    ];
    for (index, header) in authorization.into_iter().enumerate() {
        let request = |path, body: &Value, origin: Option<&str>, header: Option<&str>| {
            let mut request = session_request("POST", path, None, Some(body));
            request.headers_mut().remove("origin");
            if let Some(origin) = origin {
                request
                    .headers_mut()
                    .insert("origin", origin.parse().unwrap());
            }
            if let Some(header) = header {
                request
                    .headers_mut()
                    .insert("authorization", header.parse().unwrap());
            }
            request
        };
        let preview = send(
            &app.router,
            request(
                "/v1/invitations/lookup",
                &lookup,
                Some(common::ORIGIN),
                header.as_deref(),
            ),
        )
        .await;
        assert_eq!(preview.status, no_header.status);
        assert_eq!(preview.json(), no_header.json());

        let deliveries = mail.sent().len();
        let reset = send(
            &app.router,
            request(
                reset_path,
                &reset_body,
                Some(common::ORIGIN),
                header.as_deref(),
            ),
        )
        .await;
        assert_eq!(reset.status, 202);
        app.background.idle().await;
        assert_eq!(mail.sent().len(), deliveries + 1);
        let reset_token = link_token(&mail.last().await.text, "/auth/reset-password");
        let new_password = format!("new owner password {index}");
        let confirm_body = json!({"token": reset_token, "new_password": new_password});

        if index == 0 {
            let digest = testing::tenant_digest(&app.pool).await;
            for origin in [None, Some("https://foreign.example")] {
                for (path, body) in [(accept_path, &accept_body), (confirm_path, &confirm_body)] {
                    let response =
                        send(&app.router, request(path, body, origin, header.as_deref())).await;
                    assert_problem(&response, 403, "csrf-rejected");
                    assert!(!response.headers.contains_key("set-cookie"));
                }
            }
            let unknown = format!("Bearer {}", keys.unknown);
            let response = send(
                &app.router,
                request(
                    accept_path,
                    &accept_body,
                    Some("https://foreign.example"),
                    Some(&unknown),
                ),
            )
            .await;
            assert_problem(&response, 403, "csrf-rejected");
            assert_eq!(testing::tenant_digest(&app.pool).await, digest);
        }

        let session = session_for(&app.pool, acme.id, acme.owner).await;
        let confirm_header = if index == 0 { None } else { header.as_deref() };
        let confirmation = send(
            &app.router,
            request(
                confirm_path,
                &confirm_body,
                Some(common::ORIGIN),
                confirm_header,
            ),
        )
        .await;
        assert_eq!(confirmation.status, 204);
        assert!(!confirmation.headers.contains_key("set-cookie"));
        assert_eq!(common::me(&app.router, &session).await.status, 401);
        assert_eq!(
            common::sign_in(&app.router, &acme.slug, OWNER_EMAIL, &new_password)
                .await
                .status,
            200
        );
        if index == 0 {
            assert_eq!(
                common::sign_in(&app.router, &acme.slug, OWNER_EMAIL, OWNER_PASSWORD)
                    .await
                    .status,
                401
            );
        }
        app.clock.advance(Duration::from_secs(3600));
    }
    assert_eq!(
        accept(&app, &invitation, "Invitee", "a long new password")
            .await
            .status,
        200
    );
    assert_eq!(testing::snapshot(&app.pool, "api_keys").await, before);
}

#[tokio::test]
async fn invitation_origin_check_accepts_only_an_authenticated_key_as_the_principal() {
    use common::team::{MailpitSender, assert_problem};

    let mail = MailpitSender::new();
    let app = AuthApp::with_email(mail.clone()).await;
    let acme = org(&app, "key-invitation-origin").await;
    let keys = origin_keys(&app, &acme.owner_token).await;
    let body = json!({"email": "invitee@example.com", "org_role": "member"});
    let before = testing::snapshot(&app.pool, "api_keys").await;
    let path = "/v1/invitations";
    for key in keys.invalid() {
        for origin in [None, Some("https://foreign.example")] {
            let mut request = key_request("POST", path, key, Some(&body), false);
            if let Some(origin) = origin {
                request
                    .headers_mut()
                    .insert("origin", origin.parse().unwrap());
            }
            assert_problem(&send(&app.router, request).await, 403, "csrf-rejected");
        }
    }
    let response = send(
        &app.router,
        key_request("POST", path, &keys.expired, Some(&body), true),
    )
    .await;
    assert_problem(&response, 401, "unauthenticated");
    for cookie in [
        format!("__Host-talvoro_session={}", acme.owner_token),
        "__Host-talvoro_portal=portal-session".to_owned(),
    ] {
        for (origin, status, problem) in [
            ("https://foreign.example", 403, "csrf-rejected"),
            (common::ORIGIN, 401, "unauthenticated"),
        ] {
            let mut request = key_request("POST", path, &keys.live, Some(&body), false);
            request
                .headers_mut()
                .insert("origin", origin.parse().unwrap());
            request
                .headers_mut()
                .insert("cookie", cookie.parse().unwrap());
            let response = send(&app.router, request).await;
            assert_problem(&response, status, problem);
            assert!(!response.headers.contains_key("set-cookie"));
        }
    }
    assert!(testing::snapshot(&app.pool, "invitations").await.is_empty());
    assert!(mail.sent().is_empty());
    assert_eq!(testing::snapshot(&app.pool, "api_keys").await, before);
    assert_eq!(
        with_key(&app, "POST", path, &keys.live, Some(body))
            .await
            .status,
        201
    );
    assert_eq!(mail.sent().len(), 1);
}
