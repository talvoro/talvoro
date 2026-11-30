//! No log line from either object store carries a signed URL, a download token, a credential,
//! the endpoint, the bucket, the root directory, or file content (spec §4, §5.5, REL-08).
//! Logs carry object keys, kinds, sizes, and outcomes.
//!
//! This test is alone in its binary on purpose: `tracing` caches each callsite's interest
//! process-wide, so a capturing subscriber must be the global one from the start.

mod storage_support;

use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ats_core::storage::{ContentKind, DEFAULT_MAX_OBJECT_BYTES};
use storage_support::{Backend, PNG};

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

/// Puts, rejects, signs, and erases an object. Returns the signed URL.
async fn exercise(backend: &Backend) -> String {
    let store = backend.store();
    let key = backend.unique_key();
    store.put(&key, PNG, ContentKind::Png).await.unwrap();
    let _ = store.put(&key, PNG, ContentKind::Png).await;
    let _ = store
        .put(
            &backend.unique_key(),
            b"CONTENT-MARK-71d2",
            ContentKind::Png,
        )
        .await;
    let signed = store
        .signed_download_url(&key, Duration::from_secs(60))
        .await
        .unwrap();
    if let Backend::Local { store, .. } = backend {
        let token = signed.url.strip_prefix("/v1/files/").unwrap();
        store.open_download(token).await.unwrap();
        let _ = store.open_download(&format!("{token}x")).await;
    }
    store.delete_permanently(&key).await.unwrap();
    signed.url
}

#[tokio::test]
async fn logs_carry_keys_and_outcomes_but_no_url_token_credential_or_location() {
    let logs = CapturedLogs::default();
    let writer = logs.clone();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_writer(writer)
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .finish(),
    )
    .expect("the only subscriber in this binary");

    let s3 = Backend::s3(DEFAULT_MAX_OBJECT_BYTES);
    let local = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let s3_url = exercise(&s3).await;
    let local_url = exercise(&local).await;

    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    for expected in [
        "object stored",
        "object rejected",
        "object erased",
        "download token",
    ] {
        assert!(logs.contains(expected), "no {expected:?} in {logs}");
    }
    let Backend::S3 { prefix, .. } = &s3 else {
        unreachable!()
    };
    let Backend::Local { dir, .. } = &local else {
        unreachable!()
    };
    let settings = prefix.settings();
    let local_token = local_url.strip_prefix("/v1/files/").unwrap();
    let root = dir.path().to_string_lossy().into_owned();
    for leak in [
        "X-Amz-Signature",
        "X-Amz-Credential",
        s3_url.as_str(),
        local_token,
        &local_token[local_token.len() - 20..],
        settings.bucket.as_str(),
        settings.endpoint.as_str(),
        settings.access_key_id.expose().as_str(),
        settings.secret_access_key.expose().as_str(),
        root.as_str(),
        "CONTENT-MARK-71d2",
    ] {
        assert!(!logs.contains(leak), "logs leak {leak:?}: {logs}");
    }
}
