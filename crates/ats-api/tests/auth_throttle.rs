//! Login throttling (ATS-001 S1 AC 10): per (slug, email) and per client IP, in PostgreSQL,
//! on the injectable clock.

mod common;

use std::time::Duration;

use common::{AuthApp, sign_in, sign_in_from};

const PASSWORD: &str = "correct horse battery staple";
const WRONG: &str = "not the right password";

fn retry_after(response: &common::TestResponse) -> u64 {
    response.headers["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// The 6th failed attempt for one (slug, email) in 15 minutes gets `429` with `Retry-After`
/// without verifying the password, also for an unknown slug or email. The next window allows
/// sign-in again.
#[tokio::test]
async fn the_sixth_failure_for_a_pair_is_limited_until_the_next_window() {
    let app = AuthApp::new().await;
    common::assert_rls_applies(&app.pool).await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;
    // 10:00:00 is the start of a window; move two minutes in.
    app.clock.advance(Duration::from_secs(120));

    for (slug, email) in [
        ("acme", "ana@example.com"),
        ("acme", "nobody@example.com"),
        ("no-such-org", "ana@example.com"),
    ] {
        for attempt in 1..=5 {
            let response = sign_in(&app.router, slug, email, WRONG).await;
            assert_eq!(response.status, 401, "{slug} {email} attempt {attempt}");
        }
        let verified = app.passwords.verifications();
        let response = sign_in(&app.router, slug, email, PASSWORD).await;
        response.assert_problem(
            "urn:talvoro:problem:rate-limited",
            "Rate Limited",
            429,
            "/v1/auth/sessions",
        );
        assert_eq!(retry_after(&response), 13 * 60, "until the window ends");
        assert_eq!(
            app.passwords.verifications(),
            verified,
            "{slug} {email}: the password is not verified"
        );
    }
    // The pair key ignores case and surrounding spaces, like sign-in itself.
    assert_eq!(
        sign_in(&app.router, " ACME ", "Ana@Example.com", PASSWORD)
            .await
            .status,
        429
    );

    app.clock.advance(Duration::from_secs(13 * 60));
    let response = sign_in(&app.router, "acme", "ana@example.com", PASSWORD).await;
    assert_eq!(response.status, 200, "{}", response.text);
}

/// A success clears the pair's failures.
#[tokio::test]
async fn a_success_clears_the_pairs_failures() {
    let app = AuthApp::new().await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;

    for _ in 0..4 {
        assert_eq!(
            sign_in(&app.router, "acme", "ana@example.com", WRONG)
                .await
                .status,
            401
        );
    }
    assert_eq!(
        sign_in(&app.router, "acme", "ana@example.com", PASSWORD)
            .await
            .status,
        200
    );
    for attempt in 1..=5 {
        assert_eq!(
            sign_in(&app.router, "acme", "ana@example.com", WRONG)
                .await
                .status,
            401,
            "attempt {attempt} after the success"
        );
    }
    assert_eq!(
        sign_in(&app.router, "acme", "ana@example.com", PASSWORD)
            .await
            .status,
        429
    );
}

/// The 51st failed attempt from one IP gets `429`; successful sign-ins from that IP are never
/// limited and never count.
#[tokio::test]
async fn the_51st_failure_from_one_ip_is_limited_and_successes_never_count() {
    let app = AuthApp::new().await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;
    let office = "203.0.113.20";

    // Many successful sign-ins from the office address.
    for _ in 0..60 {
        let response = sign_in_from(&app.router, office, "acme", "ana@example.com", PASSWORD).await;
        assert_eq!(response.status, 200, "{}", response.text);
    }
    // 50 failures, each for a different pair, so only the IP limit can trigger.
    for n in 0..50 {
        let email = format!("user{n}@example.com");
        let response = sign_in_from(&app.router, office, "acme", &email, WRONG).await;
        assert_eq!(response.status, 401, "failure {}", n + 1);
    }
    let verified = app.passwords.verifications();
    let response = sign_in_from(&app.router, office, "acme", "user51@example.com", WRONG).await;
    response.assert_problem(
        "urn:talvoro:problem:rate-limited",
        "Rate Limited",
        429,
        "/v1/auth/sessions",
    );
    assert!(response.headers.contains_key("retry-after"));
    assert_eq!(app.passwords.verifications(), verified);
    // Another address is not affected.
    let response = sign_in_from(
        &app.router,
        "203.0.113.21",
        "acme",
        "user51@example.com",
        WRONG,
    )
    .await;
    assert_eq!(response.status, 401);
}

/// One failed sign-in for `u<n>@example.com` from socket `peer` with `X-Forwarded-For`.
async fn forwarded_attempt(router: &axum::Router, peer: &str, forwarded: &str, n: usize) -> u16 {
    let request = common::sign_in_request("acme", &format!("u{n}@example.com"), WRONG);
    let mut request = common::from_peer(request, peer);
    request
        .headers_mut()
        .insert("x-forwarded-for", forwarded.parse().unwrap());
    common::send(router, request).await.status.as_u16()
}

/// `X-Forwarded-For` is honoured only when the socket peer is in `TRUSTED_PROXY_CIDRS`, and
/// then the rightmost address that is not a trusted proxy is the client.
#[tokio::test]
async fn forwarded_for_counts_only_behind_a_trusted_proxy() {
    let app = AuthApp::with_proxies(vec!["10.0.0.0/8".parse().unwrap()]).await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;
    let router = &app.router;

    // Behind the trusted proxy, each request names a different client: none is limited,
    // although all 60 come from one socket peer.
    for n in 0..60 {
        let forwarded = format!("192.0.2.66, 198.51.100.{n}");
        assert_eq!(
            forwarded_attempt(router, "10.0.0.5", &forwarded, n).await,
            401,
            "{n}"
        );
    }
    // A client spoofing the header from an untrusted peer is counted by its socket address.
    for n in 0..50 {
        let forwarded = format!("198.51.100.{n}");
        assert_eq!(
            forwarded_attempt(router, "192.0.2.1", &forwarded, n).await,
            401,
            "{n}"
        );
    }
    assert_eq!(
        forwarded_attempt(router, "192.0.2.1", "198.51.100.200", 99).await,
        429
    );
    // Behind the proxy, one real client is counted however the entries left of it vary.
    for n in 0..50 {
        let forwarded = format!("192.0.2.{n}, 203.0.113.50");
        assert_eq!(
            forwarded_attempt(router, "10.0.0.5", &forwarded, 100 + n).await,
            401
        );
    }
    assert_eq!(
        forwarded_attempt(router, "10.0.0.5", "192.0.2.99, 203.0.113.50", 200).await,
        429
    );
}

/// Two API instances on one database share the counters.
#[tokio::test]
async fn two_instances_share_the_counters() {
    let app = AuthApp::new().await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;
    let second = app.second_instance();

    for n in 0..5 {
        let router = if n % 2 == 0 { &app.router } else { &second };
        assert_eq!(
            sign_in(router, "acme", "ana@example.com", WRONG)
                .await
                .status,
            401
        );
    }
    assert_eq!(
        sign_in(&second, "acme", "ana@example.com", PASSWORD)
            .await
            .status,
        429
    );
    assert_eq!(
        sign_in(&app.router, "acme", "ana@example.com", PASSWORD)
            .await
            .status,
        429
    );
}

/// Concurrent attempts never pass a full counter: of 20 simultaneous failures for one pair,
/// exactly 5 are verified.
#[tokio::test]
async fn concurrent_attempts_never_exceed_the_pair_limit() {
    let app = AuthApp::new().await;
    app.bootstrap("acme", "ana@example.com", PASSWORD).await;
    let attempts: Vec<_> = (0..20)
        .map(|_| {
            let router = app.router.clone();
            tokio::spawn(async move { sign_in(&router, "acme", "ana@example.com", WRONG).await })
        })
        .collect();
    let mut statuses = Vec::new();
    for attempt in attempts {
        statuses.push(attempt.await.unwrap().status.as_u16());
    }
    assert_eq!(
        statuses.iter().filter(|s| **s == 401).count(),
        5,
        "{statuses:?}"
    );
    assert_eq!(
        statuses.iter().filter(|s| **s == 429).count(),
        15,
        "{statuses:?}"
    );
    assert_eq!(app.passwords.verifications(), 5);
}

/// No counter row contains a slug, an email, or an address in clear.
#[tokio::test]
async fn counter_rows_hold_only_hashes() {
    let app = AuthApp::new().await;
    app.bootstrap("acme-corp", "ana@example.com", PASSWORD)
        .await;
    sign_in_from(
        &app.router,
        "203.0.113.77",
        "acme-corp",
        "ana@example.com",
        WRONG,
    )
    .await;

    let rows = ats_core::testing::snapshot(&app.pool, "login_throttle_windows").await;
    assert_eq!(
        rows.len(),
        2,
        "one pair counter and one IP counter: {rows:?}"
    );
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
         WHERE table_name = 'login_throttle_windows' ORDER BY ordinal_position",
    )
    .fetch_all(&app.pool)
    .await
    .unwrap();
    assert_eq!(columns, ["key_hash", "window_start", "failures"]);
    let raw: Vec<Vec<u8>> = sqlx::query_scalar("SELECT key_hash FROM login_throttle_windows")
        .fetch_all(&app.pool)
        .await
        .unwrap();
    for key in &raw {
        assert_eq!(key.len(), 32);
    }
    for row in &rows {
        for clear in ["acme", "ana", "example", "203.0.113.77"] {
            assert!(!row.contains(clear), "{row} contains {clear}");
        }
    }
}
