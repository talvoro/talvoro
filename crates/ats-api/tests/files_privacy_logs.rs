//! The request log of `GET /v1/files/{token}` carries the route template, never the token
//! (spec §5.5: signed URLs are never logged in full).
//!
//! Alone in its binary: `tracing` caches each callsite's interest process-wide, so a capturing
//! subscriber must not race other tests.

mod common;

use std::sync::Arc;
use std::time::Duration;

use ats_api::app::{self, LayerConfig};
use ats_core::ai::SystemClock;
use ats_core::secret::Secret;
use ats_core::storage::{
    ConfiguredStore, ContentKind, DEFAULT_MAX_OBJECT_BYTES, LocalFsObjectStore, ObjectKey,
    ObjectStore,
};
use common::{CapturedLogs, get};

const PNG: &[u8] = include_bytes!("../../ats-core/tests/fixtures/storage/sample.png");

#[tokio::test]
async fn the_request_log_never_carries_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(LocalFsObjectStore::new(
        dir.path().to_path_buf(),
        Secret::new(b"api-test-signing-key-0123456789abcdef".to_vec()),
        DEFAULT_MAX_OBJECT_BYTES,
        Arc::new(SystemClock),
    ));
    let key = ObjectKey::for_organization(uuid::Uuid::new_v4(), "resumes", "a").unwrap();
    store.put(&key, PNG, ContentKind::Png).await.unwrap();
    let url = store
        .signed_download_url(&key, Duration::from_secs(60))
        .await
        .unwrap()
        .url;
    let token = url.strip_prefix("/v1/files/").unwrap().to_owned();
    let router = app::router(
        common::state(common::unreachable_pool()).with_storage(ConfiguredStore::Local(store)),
        LayerConfig::default(),
    );

    let logs = CapturedLogs::default();
    {
        let _guard = logs.install();
        let ok = tower::ServiceExt::oneshot(
            router.clone(),
            axum::http::Request::get(&url)
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(ok.status(), 200);
        assert_eq!(get(&router, &format!("{url}x")).await.status, 404);
    }

    let logs = logs.contents();
    assert!(logs.contains("route=\"/v1/files/{token}\""), "{logs}");
    assert!(logs.contains("status=200"), "{logs}");
    assert!(logs.contains("status=404"), "{logs}");
    for leak in [
        token.as_str(),
        &token[token.len() - 16..],
        &dir.path().to_string_lossy(),
    ] {
        assert!(!logs.contains(leak), "logs leak {leak:?}: {logs}");
    }
}
