//! The object store contract on [`LocalFsObjectStore`] (spec §6 S3).

mod storage_support;

use std::sync::Arc;
use std::time::Duration;

use ats_core::ai::ManualClock;
use ats_core::storage::{
    ContentKind, DEFAULT_MAX_OBJECT_BYTES, LocalFsObjectStore, ObjectStore, StorageError,
};
use jiff::Timestamp;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use storage_support::*;

const CASES: u32 = 256;

#[tokio::test]
async fn ac1_accepts_each_sample() {
    accepts_each_sample(&Backend::local(DEFAULT_MAX_OBJECT_BYTES)).await;
}

#[test]
fn ac2_content_without_a_supported_signature_is_unsupported_and_nothing_is_stored() {
    let runtime = runtime();
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let strategy = (prop::collection::vec(any::<u8>(), 1..2048), kind())
        .prop_filter("starts with a supported signature", |(bytes, _)| {
            !SIGNATURES.iter().any(|s| bytes.starts_with(s))
        });
    TestRunner::new(Config::with_cases(CASES))
        .run(&strategy, |(bytes, declared)| {
            runtime.block_on(unsupported_content_is_rejected(&backend, bytes, declared))
        })
        .unwrap();
}

#[test]
fn ac3_changing_a_signature_byte_is_rejected_and_nothing_is_stored() {
    let runtime = runtime();
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let strategy = (
        prop::sample::select(SAMPLES.to_vec()),
        any::<prop::sample::Index>(),
        any::<u8>(),
    );
    TestRunner::new(Config::with_cases(CASES))
        .run(&strategy, |((kind, sample), index, replacement)| {
            let index = index.index(signature_len(kind));
            runtime.block_on(a_changed_signature_byte_is_rejected(
                &backend,
                kind,
                sample,
                index,
                replacement,
            ))
        })
        .unwrap();
}

#[test]
fn ac4_a_sample_of_another_kind_is_a_mismatch_and_nothing_is_stored() {
    let runtime = runtime();
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    TestRunner::new(Config::with_cases(CASES))
        .run(&(kind(), kind()), |(declared, actual)| {
            runtime.block_on(a_declared_kind_that_differs_is_a_mismatch(
                &backend, declared, actual,
            ))
        })
        .unwrap();
}

#[tokio::test]
async fn ac5_xlsx_docm_zip_empty_and_oversized_files_are_rejected() {
    other_files_are_rejected(&Backend::local(AC5_LIMIT)).await;
}

#[tokio::test]
async fn ac7_an_existing_key_is_never_overwritten() {
    an_existing_key_is_never_overwritten(&Backend::local(DEFAULT_MAX_OBJECT_BYTES)).await;
}

#[tokio::test]
async fn missing_objects_and_out_of_range_ttls() {
    missing_objects_and_bad_ttls(&Backend::local(DEFAULT_MAX_OBJECT_BYTES)).await;
}

fn token_of(url: &str) -> &str {
    url.strip_prefix("/v1/files/").expect("a /v1/files/ URL")
}

#[tokio::test]
async fn ac10_a_token_works_until_it_expires_and_never_after() {
    let start = Timestamp::from_second(1_800_000_000).unwrap();
    let clock = Arc::new(ManualClock::new(start));
    let backend = Backend::local_with_clock(DEFAULT_MAX_OBJECT_BYTES, clock.clone());
    let Backend::Local { store, .. } = &backend else {
        unreachable!()
    };
    let key = backend.unique_key();
    store.put(&key, OGG, ContentKind::Ogg).await.expect("put");

    let signed = store
        .signed_download_url(&key, Duration::from_secs(3600))
        .await
        .expect("signed url");
    assert_eq!(
        signed.expires_at,
        Timestamp::from_second(1_800_003_600).unwrap()
    );
    let token = token_of(&signed.url);
    let content = store.open_download(token).await.expect("valid token");
    assert_eq!(content.bytes, OGG);
    assert_eq!(content.object.content_kind, ContentKind::Ogg);

    clock.advance(Duration::from_secs(3599));
    assert!(store.open_download(token).await.is_ok(), "one second left");
    clock.advance(Duration::from_secs(1));
    assert_eq!(
        store.open_download(token).await.map(|c| c.object),
        Err(StorageError::NotFound),
        "expired"
    );
}

#[tokio::test]
async fn ac10_a_url_signed_two_hours_ago_for_one_hour_is_refused() {
    let past = Timestamp::now() - jiff::SignedDuration::from_hours(2);
    let backend =
        Backend::local_with_clock(DEFAULT_MAX_OBJECT_BYTES, Arc::new(ManualClock::new(past)));
    let Backend::Local { store, dir, .. } = &backend else {
        unreachable!()
    };
    let key = backend.unique_key();
    store.put(&key, PDF, ContentKind::Pdf).await.expect("put");
    let signed = store
        .signed_download_url(&key, Duration::from_secs(3600))
        .await
        .expect("signed url");
    // A store on the real clock, with the same root and signing key, refuses it.
    let now = LocalFsObjectStore::new(
        dir.path().to_path_buf(),
        ats_core::secret::Secret::new(SIGNING_KEY.to_vec()),
        DEFAULT_MAX_OBJECT_BYTES,
        Arc::new(ats_core::ai::SystemClock),
    );
    assert_eq!(
        now.open_download(token_of(&signed.url))
            .await
            .map(|c| c.object),
        Err(StorageError::NotFound)
    );
}

#[tokio::test]
async fn ac10_tampered_and_unknown_tokens_are_not_found() {
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let Backend::Local { store, .. } = &backend else {
        unreachable!()
    };
    let key = backend.unique_key();
    store.put(&key, PNG, ContentKind::Png).await.expect("put");
    let signed = store
        .signed_download_url(&key, Duration::from_secs(60))
        .await
        .expect("signed url");
    let token = token_of(&signed.url).to_owned();
    let mut flipped = token.clone().into_bytes();
    let last = flipped.len() - 1;
    flipped[last] = if flipped[last] == b'A' { b'B' } else { b'A' };
    for bad in [
        String::from_utf8(flipped).unwrap(),
        token.replacen("v1.", "v1.x", 1),
        "unknown".to_owned(),
        String::new(),
    ] {
        assert_eq!(
            store.open_download(&bad).await.map(|c| c.object),
            Err(StorageError::NotFound),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn ac11_delete_permanently_removes_the_file_from_disk() {
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let Backend::Local { store, .. } = &backend else {
        unreachable!()
    };
    let key = backend.unique_key();
    store.put(&key, DOCX, ContentKind::Docx).await.expect("put");
    let path = store.path_of(&key);
    assert!(path.is_file());

    let (deleted, url) = delete_permanently_erases_the_object(&backend).await;
    assert!(
        !store.path_of(&deleted).exists(),
        "the file is gone from disk"
    );
    assert_eq!(
        store.open_download(token_of(&url)).await.map(|c| c.object),
        Err(StorageError::NotFound),
        "a URL signed before the delete no longer works"
    );
    store.delete_permanently(&key).await.expect("delete");
    assert!(!path.exists(), "the file is gone from disk");
    assert!(
        files_under(path.parent().unwrap().parent().unwrap()).is_empty(),
        "no file is left"
    );
}

#[tokio::test]
async fn ac12_a_missing_or_unusable_root_is_not_ready() {
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    backend.store().check_ready().await.expect("ready");

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    for root in [dir.path().join("missing"), file] {
        let store = LocalFsObjectStore::new(
            root,
            ats_core::secret::Secret::new(SIGNING_KEY.to_vec()),
            DEFAULT_MAX_OBJECT_BYTES,
            Arc::new(ats_core::ai::SystemClock),
        );
        let result = store.check_ready().await;
        assert!(
            matches!(result, Err(StorageError::Backend(_))),
            "{result:?}"
        );
        assert_eq!(
            result.unwrap_err().to_string(),
            "the storage backend failed"
        );
    }
}
