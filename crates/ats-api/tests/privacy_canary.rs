//! ATS-002 S3 AC 8 (decision B2): no personal data in the append-only tables.
//!
//! The test runs portal sign-in, a consent grant and withdrawal, and candidate create and update
//! with a unique canary in the candidate's name, email, and phone, in `User-Agent`, and as the
//! client IP (`X-Forwarded-For` from a peer in `TRUSTED_PROXY_CIDRS`). It then reads every row of
//! `privacy_consents` and `audit_logs` in system scope, every column as text, and finds neither
//! canary, nor the client IP, nor the proxy's address. (The schema test that pins both tables'
//! columns to the reviewed list of spec §5.3 and §5.5 is in `ats-core/tests/privacy_tables.rs`.)

mod common;

use std::sync::Arc;

use ats_core::email::RecordingEmailSender;
use axum::body::Body;
use axum::http::Request;
use common::AuthApp;
use common::portal::{open_path, portal_request};
use common::team::{org, recorded_token};
use serde_json::{Value, json};

/// The trusted proxy the requests arrive from.
const PROXY: &str = "10.20.30.40";

/// Sends `request` through the trusted proxy for `client_ip`, with `user_agent`.
async fn through_proxy(
    app: &AuthApp,
    mut request: Request<Body>,
    client_ip: &str,
    user_agent: &str,
) -> common::TestResponse {
    let headers = request.headers_mut();
    headers.insert("user-agent", user_agent.parse().unwrap());
    headers.insert("x-forwarded-for", client_ip.parse().unwrap());
    let response = common::send(&app.router, common::from_peer(request, PROXY)).await;
    app.background.idle().await;
    response
}

#[tokio::test]
async fn no_canary_and_no_client_ip_reaches_the_ledger_or_the_trail() {
    let sender = Arc::new(RecordingEmailSender::new());
    let app =
        AuthApp::with_proxies_and_email(vec!["10.0.0.0/8".parse().unwrap()], sender.clone()).await;
    let acme = org(&app, "acme").await;

    let random = || uuid::Uuid::new_v4().as_u128();
    let canary = format!("cnry{:032x}", random());
    let phone_digits = format!("9{:08}", random() % 100_000_000);
    let new_phone_digits = format!("9{:08}", random() % 100_000_000);
    let bytes = random().to_be_bytes();
    let client_ip = format!("198.18.{}.{}", 1 + bytes[0] % 254, 1 + bytes[1] % 254);
    let user_agent = format!("Mozilla/5.0 ({canary}) Canary/1.0");
    let email = format!("{canary}@example.com");

    // Candidate create and update, by staff.
    let created = through_proxy(
        &app,
        common::session_request(
            "POST",
            &format!("/v1/business-units/{}/candidates", acme.unit),
            Some(&acme.owner_token),
            Some(&json!({
                "full_name": format!("Ana {canary}"),
                "email": email,
                "phone": format!("+5511{phone_digits}"),
            })),
        ),
        &client_ip,
        &user_agent,
    )
    .await;
    assert_eq!(created.status, 201, "{}", created.text);
    let id = created.json()["id"].as_str().unwrap().to_owned();
    let updated = through_proxy(
        &app,
        common::session_request(
            "PATCH",
            &format!("/v1/business-units/{}/candidates/{id}", acme.unit),
            Some(&acme.owner_token),
            Some(&json!({
                "full_name": format!("Ana {canary} Lima"),
                "phone": format!("+5511{new_phone_digits}"),
            })),
        ),
        &client_ip,
        &user_agent,
    )
    .await;
    assert_eq!(updated.status, 200, "{}", updated.text);

    // Portal sign-in, by the candidate.
    let body = json!({ "organization_slug": acme.slug, "email": email });
    let link = through_proxy(
        &app,
        portal_request("POST", "/v1/portal/links", None, Some(&body), PROXY),
        &client_ip,
        &user_agent,
    )
    .await;
    assert_eq!(link.status, 202, "{}", link.text);
    let token = recorded_token(&sender, &open_path(&acme.slug));
    let opened = through_proxy(
        &app,
        portal_request(
            "POST",
            "/v1/portal/sessions",
            None,
            Some(&json!({ "token": token })),
            PROXY,
        ),
        &client_ip,
        &user_agent,
    )
    .await;
    assert_eq!(opened.status, 200, "{}", opened.text);
    let cookie = opened.portal_cookie();
    let notice: Value = opened.json()["notices"]["ai_scoring"].clone();

    // A consent grant and withdrawal.
    for action in ["grant", "withdraw"] {
        let decided = through_proxy(
            &app,
            portal_request(
                "PUT",
                "/v1/portal/consents/ai_scoring",
                Some(&cookie),
                Some(&json!({
                    "action": action,
                    "notice_version": notice["version"],
                    "notice_sha256": notice["sha256"],
                })),
                PROXY,
            ),
            &client_ip,
            &user_agent,
        )
        .await;
        assert_eq!(decided.status, 200, "{}", decided.text);
    }

    let ledger = ats_core::testing::snapshot(&app.pool, "privacy_consents").await;
    let trail = ats_core::testing::snapshot(&app.pool, "audit_logs").await;
    assert_eq!(ledger.len(), 2, "{ledger:?}");
    // created, updated, two `portal.link_sent`, signed in, granted, withdrawn.
    assert_eq!(trail.len(), 7, "{trail:?}");
    for row in ledger.iter().chain(&trail) {
        for needle in [
            canary.as_str(),
            phone_digits.as_str(),
            new_phone_digits.as_str(),
            client_ip.as_str(),
            PROXY,
            "Mozilla",
        ] {
            assert!(!row.contains(needle), "{needle} in {row}");
        }
    }
    // The rows name the candidate by ID, so the search above read the right rows.
    assert!(ledger.iter().chain(&trail).all(|row| row.contains(&id)));
}
