//! AC 3: the API key never appears in a log line, an error, or a committed snapshot or fixture,
//! and no provider error message reaches an error.
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a test on
//! another thread could hide the lines this test captures (see `llm_privacy_logs.rs`).

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex};

use ats_core::ai::{EmbedRequest, Label, UntrustedInput};
use common::*;
use uuid::Uuid;

#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<u8>>>);

impl Write for CapturedLogs {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLogs {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn the_key_never_reaches_logs_errors_or_committed_files() {
    let logs = CapturedLogs::default();
    // Every level of every crate. Installed globally (this binary has one test) so that the
    // `log` records of the HTTP client are bridged and captured too.
    tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .try_init()
        .expect("the only subscriber in this binary");

    let mut shown = Vec::new();
    for case in CASES {
        for fixture in [
            "structured_success",
            "auth_failure",
            "rate_limited",
            "server_error",
            "malformed_output",
        ] {
            let h = Harness::new(&case, vec![Fixture::load(&case, fixture)]).await;
            let result = h
                .gateway
                .complete::<Skills>(&ctx(Uuid::new_v4()), structured_request())
                .await;
            shown.push(format!("{result:?}"));
            if let Err(err) = &result {
                shown.push(format!("{err:?} {err:#?} {err}"));
            }
            shown.push(format!("{:?}", h.store.records()));
            shown.push(format!("{:?}", h.gateway));
            if case.key_header.is_some() {
                assert!(
                    h.mock
                        .requests()
                        .iter()
                        .all(|r| r.everything().contains(TEST_KEY)),
                    "{}: the key was sent, so its absence below means something",
                    case.dir
                );
            }
        }
        let h = Harness::new(
            &case,
            case.embeddings_path
                .map(|_| vec![Fixture::load(&case, "embeddings_success")])
                .unwrap_or_default(),
        )
        .await;
        let embedded = h
            .gateway
            .embed(
                &ctx(Uuid::new_v4()),
                EmbedRequest {
                    inputs: vec![UntrustedInput::new(Label::new("resume").unwrap(), RESUME)],
                },
            )
            .await;
        shown.push(format!("{embedded:?}"));
    }

    let logged = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(
        logged.contains("llm call finished"),
        "the capture works: {logged}"
    );
    assert!(
        logged.contains("llm provider answered with an error status"),
        "{logged}"
    );
    assert!(
        logged.contains("reqwest::"),
        "the HTTP client's own log lines are captured: {logged}"
    );
    let everything = format!("{logged}\n{}", shown.join("\n"));
    for mark in [TEST_KEY, "test-key-not-real", "PROVIDER-MESSAGE", RESUME] {
        assert!(!everything.contains(mark), "{mark} leaked:\n{everything}");
    }

    // No committed fixture or snapshot holds the key.
    for case in CASES {
        let dir = fixtures_dir().join(case.dir);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains(TEST_KEY), "{}", path.display());
        }
    }
}
