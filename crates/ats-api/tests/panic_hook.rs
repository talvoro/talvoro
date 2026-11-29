//! The process-wide panic hook keeps the panic payload out of the log (spec §5.3, REL-08).
//!
//! The hook is global to the process, so this test has its own test binary: installing it
//! next to other tests would hide their assertion messages.

mod common;

use ats_api::app::{self, LayerConfig};
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use axum::routing::get;
use common::{CapturedLogs, send};

const PAYLOAD: &str = "payload with candidate ana@example.com";

async fn boom() -> &'static str {
    panic!("{PAYLOAD}")
}

#[tokio::test]
async fn a_handler_panic_logs_its_location_and_never_its_payload() {
    ats_api::error::install_panic_hook();
    let router = app::with_layers(
        Router::new().route("/panic", get(boom)),
        LayerConfig::default(),
    );
    let logs = CapturedLogs::default();
    let guard = logs.install();
    let request = Request::get("/panic")
        .header("x-request-id", "trace-panic-check")
        .body(Body::empty())
        .unwrap();

    let response = send(&router, request).await;

    drop(guard);
    response.assert_problem(
        "urn:talvoro:problem:internal-error",
        "Internal Error",
        500,
        "/panic",
    );
    let logs = logs.contents();
    let panic_line = logs
        .lines()
        .find(|line| line.contains(" panic"))
        .unwrap_or_else(|| panic!("the hook logged nothing: {logs}"));
    assert!(panic_line.contains("tests/panic_hook.rs:"), "{panic_line}");
    let failed = logs
        .lines()
        .find(|line| line.contains("request failed"))
        .unwrap_or_else(|| panic!("no error line in: {logs}"));
    assert!(failed.contains("trace-panic-check"), "{failed}");
    assert!(
        failed.contains("cause=internal error: a request handler panicked"),
        "{failed}"
    );
    assert!(!logs.contains("ana@example.com"), "{logs}");
    assert!(!logs.contains("payload with"), "{logs}");
}
