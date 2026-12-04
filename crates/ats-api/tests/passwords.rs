//! ATS-001 S6, passwords, on a real PostgreSQL 17 database as a role that cannot bypass
//! row-level security:
//!
//! - AC 4: password reset (spec §7.4) through Mailpit end to end; unknown and deactivated
//!   addresses get the same `202` and nothing is sent; the per-address and per-IP limits hold on
//!   the injectable clock; confirming ends every session;
//! - AC 5: `POST /v1/me/password` ends every other session of the user and keeps the current
//!   one;
//! - AC 8: the reset request and its confirmation with a missing or foreign `Origin` are
//!   `403 csrf-rejected` and change nothing.
//!
//! The reset email is sent by a background task; tests wait for the app's background tasks to
//! finish (`BackgroundTasks::idle`), never on a timer.

mod common;

use std::sync::Arc;
use std::time::Duration;

use ats_core::auth::password::{Argon2Passwords, PasswordHasher};
use ats_core::auth::{OrgRole, UserStatus};
use ats_core::email::RecordingEmailSender;
use ats_core::testing;
use axum::body::Body;
use axum::http::Request;
use serde_json::{Value, json};

use common::team::{
    MailpitSender, OWNER_EMAIL, OWNER_PASSWORD, assert_problem, error_codes, link_token, org,
    public_post, recorded_token,
};
use common::{AuthApp, ORIGIN};

const RESET_PATH: &str = "/auth/reset-password";
const NEW_PASSWORD: &str = "a brand new password";

fn reset_body(slug: &str, email: &str) -> Value {
    json!({ "organization_slug": slug, "email": email })
}

/// `POST /v1/auth/password-reset` from `peer`, then waits for the background send.
async fn request_reset(app: &AuthApp, peer: &str, slug: &str, email: &str) -> common::TestResponse {
    let request = common::from_peer(
        common::session_request(
            "POST",
            "/v1/auth/password-reset",
            None,
            Some(&reset_body(slug, email)),
        ),
        peer,
    );
    let response = common::send(&app.router, request).await;
    app.background.idle().await;
    response
}

async fn confirm(app: &AuthApp, token: &str, password: &str) -> common::TestResponse {
    public_post(
        app,
        "/v1/auth/password-reset/confirm",
        json!({ "token": token, "new_password": password }),
    )
    .await
}

async fn recording_app() -> (AuthApp, Arc<RecordingEmailSender>) {
    let sender = Arc::new(RecordingEmailSender::new());
    (AuthApp::with_email(sender.clone()).await, sender)
}

/// AC 4 end to end through Mailpit: the link arrives, sets the password once, and ends every
/// session; the user is not signed in by it.
#[tokio::test]
async fn a_reset_link_arrives_and_sets_the_password_once() {
    let sender = MailpitSender::new();
    let app = AuthApp::with_email(sender.clone()).await;
    let acme = org(&app, "acme").await;
    let second = common::session_for(&app.pool, acme.id, acme.owner).await;

    let response = request_reset(&app, common::PEER, " ACME ", " Owner@Example.com").await;
    assert_eq!(response.status, 202, "{}", response.text);
    assert_eq!(response.text, "");
    let (message_id, to) = sender.sent().pop().expect("one message");
    assert_eq!(to, OWNER_EMAIL);
    let message = sender
        .mailpit
        .find_by_message_id(&message_id, common::team::MAIL_WAIT)
        .await;
    assert_eq!(message.subject, "Reset your Talvoro password");
    let token = link_token(&message.text, RESET_PATH);
    let rows = testing::snapshot(&app.pool, "password_reset_tokens").await;
    assert_eq!(rows.len(), 1);
    assert!(
        !rows[0].contains(&token),
        "only the hash is stored: {}",
        rows[0]
    );

    let confirmed = confirm(&app, &token, NEW_PASSWORD).await;
    assert_eq!(confirmed.status, 204, "{}", confirmed.text);
    assert!(
        confirmed.headers.get("set-cookie").is_none(),
        "not signed in"
    );
    for session in [&acme.owner_token, &second] {
        assert_problem(
            &common::me(&app.router, session).await,
            401,
            "unauthenticated",
        );
    }
    assert_problem(
        &common::sign_in(&app.router, "acme", OWNER_EMAIL, OWNER_PASSWORD).await,
        401,
        "invalid-credentials",
    );
    assert_eq!(
        common::sign_in(&app.router, "acme", OWNER_EMAIL, NEW_PASSWORD)
            .await
            .status,
        200
    );
    assert_problem(
        &confirm(&app, &token, "another new password").await,
        400,
        "invalid-token",
    );
}

/// AC 4: unknown organizations, unknown addresses, and deactivated users get the very same
/// `202`, and nothing is stored or sent.
#[tokio::test]
async fn unknown_and_deactivated_accounts_get_the_same_answer_and_nothing_is_sent() {
    let (app, sender) = recording_app().await;
    let acme = org(&app, "acme").await;
    let hash = Argon2Passwords::new().hash("their password long").unwrap();
    let gone = testing::insert_user(
        &app.pool,
        acme.id,
        "gone@example.com",
        OrgRole::Member,
        Some(&hash),
    )
    .await;
    testing::set_user_status(&app.pool, gone, UserStatus::Deactivated).await;

    let known = request_reset(&app, "192.0.2.1", "acme", OWNER_EMAIL).await;
    assert_eq!(sender.sent().len(), 1);
    for (slug, email) in [
        ("nowhere", OWNER_EMAIL),
        ("acme", "nobody@example.com"),
        ("acme", "gone@example.com"),
    ] {
        let response = request_reset(&app, "192.0.2.1", slug, email).await;
        assert_eq!(response.status, known.status);
        assert_eq!(response.text, known.text);
        let headers = |r: &common::TestResponse| {
            let mut names: Vec<_> = r
                .headers
                .keys()
                .map(|k| k.as_str().to_owned())
                .filter(|k| k != "x-request-id")
                .collect();
            names.sort();
            names
        };
        assert_eq!(headers(&response), headers(&known));
    }
    assert_eq!(sender.sent().len(), 1, "nothing more was sent");
    assert_eq!(
        testing::snapshot(&app.pool, "password_reset_tokens")
            .await
            .len(),
        1
    );

    assert_eq!(
        error_codes(&request_reset(&app, "192.0.2.1", "acme", "not an email").await),
        vec!["email.invalid"]
    );
}

/// AC 4: at most 3 links per (organization, address) per hour, still `202` beyond; at most 20
/// requests per client IP per hour, then `429` with `Retry-After`; the next hour opens both.
#[tokio::test]
async fn the_per_address_and_per_ip_limits_hold_and_reset_with_the_window() {
    let (app, sender) = recording_app().await;
    org(&app, "acme").await;
    for n in 0..4 {
        let response = request_reset(&app, &format!("198.51.100.{n}"), "acme", OWNER_EMAIL).await;
        assert_eq!(response.status, 202, "{}", response.text);
    }
    assert_eq!(sender.sent().len(), 3, "the fourth link is not sent");

    // 20 requests from one address, for any account, then `429`.
    for n in 0..20 {
        let response =
            request_reset(&app, "203.0.113.5", "acme", &format!("user{n}@example.com")).await;
        assert_eq!(response.status, 202, "request {n}: {}", response.text);
    }
    let limited = request_reset(&app, "203.0.113.5", "acme", "user@example.com").await;
    assert_problem(&limited, 429, "rate-limited");
    assert_eq!(limited.headers["retry-after"], "3600");
    assert_eq!(
        request_reset(&app, "203.0.113.6", "acme", "user@example.com")
            .await
            .status,
        202,
        "another address is not limited"
    );

    app.clock.advance(Duration::from_secs(3600));
    assert_eq!(
        request_reset(&app, "203.0.113.5", "acme", OWNER_EMAIL)
            .await
            .status,
        202
    );
    assert_eq!(sender.sent().len(), 4, "a new hour allows a new link");
}

/// §7.4: a new link revokes the previous one, and a link stops working after an hour on the
/// injectable clock.
#[tokio::test]
async fn a_newer_link_replaces_the_older_and_links_expire_after_an_hour() {
    let (app, sender) = recording_app().await;
    org(&app, "acme").await;
    request_reset(&app, common::PEER, "acme", OWNER_EMAIL).await;
    let first = recorded_token(&sender, RESET_PATH);
    request_reset(&app, common::PEER, "acme", OWNER_EMAIL).await;
    let second = recorded_token(&sender, RESET_PATH);
    assert_problem(
        &confirm(&app, &first, NEW_PASSWORD).await,
        400,
        "invalid-token",
    );

    assert_eq!(
        error_codes(&confirm(&app, &second, "short").await),
        vec!["new_password.too_short"]
    );
    assert_eq!(
        error_codes(&confirm(&app, &second, " OWNER@example.com ").await),
        vec!["new_password.equals_email"]
    );
    app.clock.advance(Duration::from_secs(3600));
    assert_problem(
        &confirm(&app, &second, NEW_PASSWORD).await,
        400,
        "invalid-token",
    );
    assert_problem(
        &confirm(&app, "garbage", NEW_PASSWORD).await,
        400,
        "invalid-token",
    );
}

/// A token whose user was deactivated after the request no longer works.
#[tokio::test]
async fn a_link_of_a_deactivated_user_is_invalid() {
    let (app, sender) = recording_app().await;
    let acme = org(&app, "acme").await;
    let hash = Argon2Passwords::new().hash("their password long").unwrap();
    let user = testing::insert_user(
        &app.pool,
        acme.id,
        "ana@example.com",
        OrgRole::Member,
        Some(&hash),
    )
    .await;
    request_reset(&app, common::PEER, "acme", "ana@example.com").await;
    let token = recorded_token(&sender, RESET_PATH);
    testing::set_user_status(&app.pool, user, UserStatus::Deactivated).await;
    assert_problem(
        &confirm(&app, &token, NEW_PASSWORD).await,
        400,
        "invalid-token",
    );
}

fn post(uri: &str, body: &Value, origin: Option<&str>) -> Request<Body> {
    let mut builder = Request::post(uri).header("content-type", "application/json");
    if let Some(origin) = origin {
        builder = builder.header("origin", origin);
    }
    common::from_peer(
        builder.body(Body::from(body.to_string())).unwrap(),
        common::PEER,
    )
}

/// AC 8: the reset request and its confirmation without the public `Origin` are rejected before
/// they run: nothing is stored or sent, and the link still works.
#[tokio::test]
async fn reset_routes_without_the_public_origin_are_csrf_rejected() {
    let (app, sender) = recording_app().await;
    org(&app, "acme").await;
    request_reset(&app, common::PEER, "acme", OWNER_EMAIL).await;
    let token = recorded_token(&sender, RESET_PATH);
    let before = testing::tenant_digest(&app.pool).await;
    let windows = testing::snapshot(&app.pool, "password_reset_windows").await;

    for origin in [None, Some("https://evil.example.com")] {
        for (uri, body) in [
            ("/v1/auth/password-reset", reset_body("acme", OWNER_EMAIL)),
            (
                "/v1/auth/password-reset/confirm",
                json!({ "token": token, "new_password": NEW_PASSWORD }),
            ),
        ] {
            let response = common::send(&app.router, post(uri, &body, origin)).await;
            app.background.idle().await;
            assert_problem(&response, 403, "csrf-rejected");
        }
    }
    assert_eq!(testing::tenant_digest(&app.pool).await, before);
    assert_eq!(
        testing::snapshot(&app.pool, "password_reset_windows").await,
        windows
    );
    assert_eq!(sender.sent().len(), 1, "nothing more was sent");
    let confirmed = common::send(
        &app.router,
        post(
            "/v1/auth/password-reset/confirm",
            &json!({ "token": token, "new_password": NEW_PASSWORD }),
            Some(ORIGIN),
        ),
    )
    .await;
    assert_eq!(
        confirmed.status, 204,
        "the link still works: {}",
        confirmed.text
    );
}

/// Without an email sender a reset request still answers `202` and stores nothing.
#[tokio::test]
async fn without_an_email_sender_a_reset_stores_nothing() {
    let app = AuthApp::new().await;
    org(&app, "acme").await;
    let response = request_reset(&app, common::PEER, "acme", OWNER_EMAIL).await;
    assert_eq!(response.status, 202);
    assert!(
        testing::snapshot(&app.pool, "password_reset_tokens")
            .await
            .is_empty()
    );
}

async fn change(app: &AuthApp, token: &str, current: &str, new: &str) -> common::TestResponse {
    common::call(
        &app.router,
        "POST",
        "/v1/me/password",
        token,
        Some(json!({ "current_password": current, "new_password": new })),
    )
    .await
}

/// AC 5: a password change ends every other session of the user and keeps the current one.
#[tokio::test]
async fn changing_the_password_keeps_this_session_and_ends_the_others() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme").await;
    let other = common::session_for(&app.pool, acme.id, acme.owner).await;
    let admin = testing::insert_user(
        &app.pool,
        acme.id,
        "admin@example.com",
        OrgRole::Admin,
        None,
    )
    .await;
    let admin_session = common::session_for(&app.pool, acme.id, admin).await;

    let changed = change(&app, &acme.owner_token, OWNER_PASSWORD, NEW_PASSWORD).await;
    assert_eq!(changed.status, 204, "{}", changed.text);
    assert_eq!(common::me(&app.router, &acme.owner_token).await.status, 200);
    assert_problem(
        &common::me(&app.router, &other).await,
        401,
        "unauthenticated",
    );
    assert_eq!(
        common::me(&app.router, &admin_session).await.status,
        200,
        "another user's session stays"
    );
    assert_eq!(
        common::sign_in(&app.router, "acme", OWNER_EMAIL, NEW_PASSWORD)
            .await
            .status,
        200
    );
    assert_problem(
        &common::sign_in(&app.router, "acme", OWNER_EMAIL, OWNER_PASSWORD).await,
        401,
        "invalid-credentials",
    );
    assert_eq!(
        error_codes(&change(&app, &acme.owner_token, NEW_PASSWORD, "short").await),
        vec!["new_password.too_short"]
    );
}

/// §7.3: a wrong current password is `401 invalid-credentials` and counts toward the sign-in
/// limit of the account: the sixth wrong attempt in a window is `429`, and so is sign-in.
#[tokio::test]
async fn a_wrong_current_password_counts_toward_the_sign_in_limit() {
    let app = AuthApp::new().await;
    let acme = org(&app, "acme").await;
    let other = common::session_for(&app.pool, acme.id, acme.owner).await;
    for _ in 0..5 {
        let response = change(&app, &acme.owner_token, "not my password", NEW_PASSWORD).await;
        assert_problem(&response, 401, "invalid-credentials");
    }
    let limited = change(&app, &acme.owner_token, OWNER_PASSWORD, NEW_PASSWORD).await;
    assert_problem(&limited, 429, "rate-limited");
    assert!(limited.headers.contains_key("retry-after"));
    assert_problem(
        &common::sign_in(&app.router, "acme", OWNER_EMAIL, OWNER_PASSWORD).await,
        429,
        "rate-limited",
    );
    assert_eq!(
        common::me(&app.router, &other).await.status,
        200,
        "nothing changed"
    );

    app.clock.advance(Duration::from_secs(15 * 60));
    assert_eq!(
        change(&app, &acme.owner_token, OWNER_PASSWORD, NEW_PASSWORD)
            .await
            .status,
        204
    );
}

#[tokio::test]
async fn both_reset_issuances_are_delivered_with_the_clock_held_fixed() {
    let mail = Arc::new(common::team::IdempotentEmailSender::default());
    let app = AuthApp::with_email(mail.clone()).await;
    let acme = org(&app, "reset-delivery").await;
    for _ in 0..2 {
        assert_eq!(
            request_reset(&app, "192.0.2.20", &acme.slug, OWNER_EMAIL)
                .await
                .status,
            202
        );
    }
    let deliveries = mail.deliveries();
    assert_eq!(deliveries.len(), 2);
    let first = link_token(deliveries[0].text_body(), RESET_PATH);
    let latest = link_token(deliveries[1].text_body(), RESET_PATH);
    assert_problem(
        &confirm(&app, &first, NEW_PASSWORD).await,
        400,
        "invalid-token",
    );
    assert_eq!(confirm(&app, &latest, NEW_PASSWORD).await.status, 204);
}
