//! Spec §6 S3, AC 6: a ZIP whose central directory claims entries totalling more than 1 GiB
//! uncompressed is classified from the central directory alone, without decompressing it and
//! without a large allocation.
//!
//! This test is alone in its binary on purpose: it installs a counting global allocator, and
//! measures the peak allocation while the archive is classified and stored.

mod storage_support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use ats_core::storage::{ContentKind, DEFAULT_MAX_OBJECT_BYTES};
use storage_support::{Backend, DOCX, LYING_DOCX};

/// Counts the bytes currently allocated and the peak since the last reset.
struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Far below the 1 GiB the archive claims, and below any test memory limit.
const BUDGET: usize = 1024 * 1024;

/// The uncompressed sizes the central directory declares, read independently of the store.
fn declared_uncompressed_total(zip: &[u8]) -> u64 {
    let mut total = 0;
    let mut at = 0;
    while let Some(found) = zip[at..].windows(4).position(|w| w == b"PK\x01\x02") {
        let header = at + found;
        total += u64::from(u32::from_le_bytes(
            zip[header + 24..header + 28].try_into().unwrap(),
        ));
        at = header + 4;
    }
    total
}

#[test]
fn a_lying_archive_is_classified_and_stored_without_decompressing_it() {
    assert!(declared_uncompressed_total(LYING_DOCX) > 1024 * 1024 * 1024);
    assert_eq!(
        LYING_DOCX.len(),
        DOCX.len(),
        "the sizes are the only change"
    );

    let baseline = CURRENT.load(Ordering::SeqCst);
    PEAK.store(baseline, Ordering::SeqCst);
    let kind = ContentKind::detect(LYING_DOCX);
    let peak = PEAK.load(Ordering::SeqCst) - baseline;

    assert_eq!(kind, Some(ContentKind::Docx));
    assert_eq!(peak, 0, "detection allocates nothing");

    // Storing and reading it back stays within a small budget too. One test function, so no
    // other test allocates while the peak is measured.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let backend = Backend::local(DEFAULT_MAX_OBJECT_BYTES);
    let key = backend.unique_key();
    let baseline = CURRENT.load(Ordering::SeqCst);
    PEAK.store(baseline, Ordering::SeqCst);
    let (stored, content) = runtime.block_on(async {
        let stored = backend
            .store()
            .put(&key, LYING_DOCX, ContentKind::Docx)
            .await
            .expect("classified as a Word document from its central directory");
        (stored, backend.store().get(&key).await.expect("get"))
    });
    let peak = PEAK.load(Ordering::SeqCst) - baseline;

    assert_eq!(stored.size_bytes, LYING_DOCX.len() as u64);
    assert_eq!(content.bytes, LYING_DOCX);
    assert!(peak < BUDGET, "peak allocation {peak} bytes");
}
