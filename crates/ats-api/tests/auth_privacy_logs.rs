//! ATS-001 S1 AC 13: the logs of every S1 path (bootstrap, sign-in success and every failure,
//! both throttling limits, `GET /v1/me`, sign-out, expiry, CSRF rejection, rehash) contain no
//! email address, slug, password, or cookie value, and carry the security events of spec §4
//! with their IDs.
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests.

mod common;

use std::time::Duration;

use ats_core::auth::password;
use ats_core::auth::{OrgRole, UserStatus};
use ats_core::testing;
use common::{AuthApp, CapturedLogs, ORIGIN, me, sign_in, sign_in_from, sign_out};

const SLUG: &str = "privacy-slug-7f3a";
const EMAIL: &str = "privacy.owner@example.org";
const PASSWORD: &str = "privacy password 9c1e";
const WRONG: &str = "wrong password 4b2d";

#[tokio::test]
async fn logs_carry_security_events_with_ids_and_no_personal_data_or_secrets() {
    let logs = CapturedLogs::default();
    let guard = logs.install();
    let app = AuthApp::new().await;
    let created = app.bootstrap(SLUG, EMAIL, PASSWORD).await;
    let weak_email = "weak.user@example.org";
    let deactivated_email = "gone.user@example.org";
    testing::insert_user(
        &app.pool,
        created.organization_id,
        weak_email,
        OrgRole::Admin,
        Some(&password::hash_with_params(PASSWORD, 4096, 1, 1)),
    )
    .await;
    let gone = testing::insert_user(
        &app.pool,
        created.organization_id,
        deactivated_email,
        OrgRole::Member,
        Some(&password::hash_with_params(PASSWORD, 4096, 1, 1)),
    )
    .await;
    testing::set_user_status(&app.pool, gone, UserStatus::Deactivated).await;

    let mut cookies = Vec::new();
    // Success, rehash, and every failure.
    let ok = sign_in(&app.router, SLUG, EMAIL, PASSWORD).await;
    assert_eq!(ok.status, 200);
    cookies.push(ok.session_cookie());
    let rehashed = sign_in(&app.router, SLUG, weak_email, PASSWORD).await;
    assert_eq!(rehashed.status, 200);
    cookies.push(rehashed.session_cookie());
    for (slug, email, password) in [
        ("no-such-slug-1d9e", EMAIL, PASSWORD),
        (SLUG, "nobody.here@example.org", PASSWORD),
        (SLUG, deactivated_email, PASSWORD),
    ] {
        assert_eq!(
            sign_in(&app.router, slug, email, password).await.status,
            401
        );
    }
    // The pair limit, then the IP limit.
    for _ in 0..6 {
        sign_in(&app.router, SLUG, EMAIL, WRONG).await;
    }
    for n in 0..51 {
        let email = format!("ip.user{n}@example.org");
        sign_in_from(&app.router, "203.0.113.99", SLUG, &email, WRONG).await;
    }
    // Me, CSRF rejection, sign-out, a request with the old cookie, and an expired session.
    assert_eq!(me(&app.router, &cookies[0]).await.status, 200);
    assert_eq!(
        sign_out(&app.router, Some(&cookies[0]), None).await.status,
        403
    );
    assert_eq!(
        sign_out(&app.router, Some(&cookies[0]), Some(ORIGIN))
            .await
            .status,
        204
    );
    assert_eq!(me(&app.router, &cookies[0]).await.status, 401);
    app.clock.advance(Duration::from_secs(13 * 3600));
    assert_eq!(me(&app.router, &cookies[1]).await.status, 401);
    drop(guard);

    let logs = logs.contents();
    let lower = logs.to_lowercase();
    for secret in [
        EMAIL,
        weak_email,
        deactivated_email,
        "nobody.here@example.org",
        PASSWORD,
        WRONG,
    ]
    .iter()
    .map(|s| s.to_lowercase())
    .chain(cookies.iter().cloned())
    .chain([SLUG.to_owned(), "no-such-slug-1d9e".to_owned()])
    {
        assert!(
            !lower.contains(&secret.to_lowercase()),
            "the logs contain {secret:?}"
        );
    }
    assert!(!logs.contains("@example.org"), "an email address is logged");
    assert!(!logs.contains("ip.user"), "an email local part is logged");

    let event = |name: &str| -> Vec<&str> {
        logs.lines()
            .filter(|line| line.contains(&format!("event=\"{name}\"")))
            .collect()
    };
    let succeeded = event("auth.sign_in.succeeded");
    assert_eq!(succeeded.len(), 2, "{logs}");
    for line in &succeeded {
        for field in [
            "organization_id=",
            "user_id=",
            "session_id=",
            "trace_id=",
            "outcome=\"success\"",
        ] {
            assert!(line.contains(field), "{field} missing: {line}");
        }
    }
    assert!(succeeded[0].contains(&created.organization_id.to_string()));
    assert!(succeeded[0].contains(&created.owner_id.to_string()));
    assert!(
        succeeded
            .iter()
            .any(|line| line.contains("password_rehashed=true"))
    );
    let failed = event("auth.sign_in.failed");
    assert!(failed.len() >= 3 + 5 + 50, "{}", failed.len());
    assert!(
        failed
            .iter()
            .all(|line| line.contains("trace_id=") && line.contains("outcome=\"failure\""))
    );
    let limited = event("auth.sign_in.rate_limited");
    assert!(
        limited
            .iter()
            .any(|line| line.contains("limit=\"account\""))
    );
    assert!(limited.iter().any(|line| line.contains("limit=\"ip\"")));
    let signed_out = event("auth.sign_out");
    assert_eq!(signed_out.len(), 1, "{logs}");
    for field in ["organization_id=", "user_id=", "session_id=", "trace_id="] {
        assert!(signed_out[0].contains(field), "{field}: {}", signed_out[0]);
    }
    // The trace ID of an event is the request ID of its response.
    let trace_id = ok.request_id();
    assert!(succeeded[0].contains(trace_id), "{}", succeeded[0]);
}
