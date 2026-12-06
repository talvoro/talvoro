//! The privacy jobs on the Underway queue (consent and privacy spec §7.6, §7.8; ADR 0004 §7), and
//! the scheduled object deletions (offers and onboarding spec §7.17).
//!
//! They live in `ats-core` because erasure enqueues [`DELETE_OBJECTS_JOB`] inside its own
//! transaction; `ats-workers` starts them and schedules [`RETENTION_SWEEP_JOB`] and
//! [`ENQUEUE_DUE_DELETIONS_JOB`]. Every payload holds IDs only, and every step error has fixed
//! text (Underway logs it with its `Display`).

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use underway::{Job, To};
use uuid::Uuid;

use crate::ai::Clock;
use crate::db::DbError;
use crate::ids::OrganizationId;
use crate::privacy::erasure::Erasure;
use crate::privacy::sweep;
use crate::repo;
use crate::repo::object_deletions::DueClock;
use crate::storage::ObjectStore;
use crate::tenancy::{TenantScope, TenantTx};

/// Deletes the stored objects an erasure queued in `object_deletions`.
pub const DELETE_OBJECTS_JOB: &str = "privacy.delete_objects";
/// Sweeps one organization: consent expiry, scheduled erasures, retention, the outbox.
pub const SWEEP_ORGANIZATION_JOB: &str = "privacy.sweep_organization";
/// The daily job that enqueues one [`SWEEP_ORGANIZATION_JOB`] per organization with due work.
pub const RETENTION_SWEEP_JOB: &str = "privacy.retention_sweep";
/// When [`RETENTION_SWEEP_JOB`] runs unless `RETENTION_SWEEP_SCHEDULE` says otherwise: 03:00 UTC.
pub const DEFAULT_RETENTION_SWEEP_SCHEDULE: &str = "0 3 * * *";

/// Deletes one organization's due rows of `object_deletions`, whatever queued them.
pub const DELETE_DUE_OBJECTS_JOB: &str = "storage.delete_due_objects";
/// The job that enqueues one [`DELETE_DUE_OBJECTS_JOB`] per organization with a due row.
pub const ENQUEUE_DUE_DELETIONS_JOB: &str = "storage.enqueue_due_deletions";
/// When [`ENQUEUE_DUE_DELETIONS_JOB`] runs: every five minutes, in UTC.
pub const ENQUEUE_DUE_DELETIONS_SCHEDULE: &str = "0 */5 * * * *[UTC]";
/// The most due rows [`delete_due_objects`] reads at once.
pub const DUE_DELETION_BATCH: i64 = 100;

/// Input of [`DELETE_OBJECTS_JOB`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteObjects {
    pub organization_id: Uuid,
    pub erasure_request_id: Uuid,
}

/// Input of [`SWEEP_ORGANIZATION_JOB`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SweepOrganization {
    pub organization_id: Uuid,
}

/// Input of [`DELETE_DUE_OBJECTS_JOB`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteDueObjects {
    pub organization_id: Uuid,
}

/// Input of [`ENQUEUE_DUE_DELETIONS_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnqueueDueDeletions {}

/// Input of [`RETENTION_SWEEP_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionSweep {}

pub type DeleteObjectsJob = Job<DeleteObjects, ()>;
pub type SweepOrganizationJob = Job<SweepOrganization, ()>;
pub type RetentionSweepJob = Job<RetentionSweep, ()>;
pub type DeleteDueObjectsJob = Job<DeleteDueObjects, ()>;
pub type EnqueueDueDeletionsJob = Job<EnqueueDueDeletions, ()>;

/// Why a privacy job step failed. The task is retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PrivacyJobFailed {
    #[error("the database failed while deleting erased objects")]
    DeletionDatabase,
    #[error("an erased object could not be deleted from object storage")]
    ObjectStore,
    #[error("erased objects wait for deletion and object storage is not configured")]
    StorageNotConfigured,
    #[error("sweeping an organization failed")]
    Sweep,
    #[error("listing the organizations with due privacy work failed")]
    OrganizationsDue,
    #[error("enqueueing an organization sweep failed")]
    Enqueue,
    #[error("the database failed while deleting due objects")]
    DueDeletionDatabase,
    #[error("a due object could not be deleted from object storage")]
    DueObjectStore,
    #[error("due objects wait for deletion and object storage is not configured")]
    DueStorageNotConfigured,
    #[error("listing the organizations with due object deletions failed")]
    DeletionsDue,
    #[error("enqueueing an organization's due object deletions failed")]
    EnqueueDueDeletions,
}

/// Deletes every object `input`'s erasure still has queued and that is due on the database clock,
/// then its row; a missing object counts as deleted. Returns how many objects were deleted.
/// Without a `store`, succeeds only when nothing is due.
pub async fn delete_objects(
    pool: &PgPool,
    store: Option<&dyn ObjectStore>,
    input: DeleteObjects,
) -> Result<u64, PrivacyJobFailed> {
    let scope = TenantScope::new(OrganizationId::from_uuid(input.organization_id));
    let database = |_: DbError| PrivacyJobFailed::DeletionDatabase;
    let mut tx = TenantTx::begin(pool, &scope).await.map_err(database)?;
    let pending = repo::object_deletions::pending(&mut tx, input.erasure_request_id)
        .await
        .map_err(database)?;
    tx.commit().await.map_err(database)?;
    if pending.is_empty() {
        return Ok(0);
    }
    let store = store.ok_or(PrivacyJobFailed::StorageNotConfigured)?;
    let mut deleted = 0;
    for deletion in pending {
        store
            .delete_permanently(&deletion.object_key)
            .await
            .map_err(|_| PrivacyJobFailed::ObjectStore)?;
        let mut tx = TenantTx::begin(pool, &scope).await.map_err(database)?;
        repo::object_deletions::delete(&mut tx, deletion.id)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        deleted += 1;
    }
    Ok(deleted)
}

/// Builds [`DELETE_OBJECTS_JOB`] on `pool`, deleting from `store`. Erasure builds its own copy
/// without a store to enqueue with; only the workers run the job.
pub async fn delete_objects_job(
    pool: PgPool,
    store: Option<Arc<dyn ObjectStore>>,
) -> Result<DeleteObjectsJob, underway::job::Error> {
    let step_pool = pool.clone();
    Job::builder()
        .step(move |_cx, input: DeleteObjects| {
            let (pool, store) = (step_pool.clone(), store.clone());
            async move {
                delete_objects(&pool, store.as_deref(), input)
                    .await
                    .map_err(|error| underway::task::Error::Retryable(error.to_string()))?;
                To::done()
            }
        })
        .name(DELETE_OBJECTS_JOB)
        .pool(pool)
        .build()
        .await
}

/// Builds [`SWEEP_ORGANIZATION_JOB`]: [`sweep::sweep_organization`] at the clock's time.
pub async fn sweep_organization_job(
    erasure: Erasure,
    clock: Arc<dyn Clock>,
) -> Result<SweepOrganizationJob, underway::job::Error> {
    let pool = erasure.pool().clone();
    Job::builder()
        .step(move |_cx, input: SweepOrganization| {
            let (erasure, clock) = (erasure.clone(), clock.clone());
            async move {
                sweep::sweep_organization(
                    &erasure,
                    OrganizationId::from_uuid(input.organization_id),
                    clock.now(),
                )
                .await
                .map_err(|_| {
                    underway::task::Error::Retryable(PrivacyJobFailed::Sweep.to_string())
                })?;
                To::done()
            }
        })
        .name(SWEEP_ORGANIZATION_JOB)
        .pool(pool)
        .build()
        .await
}

/// Builds [`RETENTION_SWEEP_JOB`]: lists the organizations with due work at the clock's time and
/// enqueues one `sweep` per organization, so one organization's failure never blocks another.
pub async fn retention_sweep_job(
    pool: PgPool,
    sweep: SweepOrganizationJob,
    clock: Arc<dyn Clock>,
) -> Result<RetentionSweepJob, underway::job::Error> {
    let step_pool = pool.clone();
    Job::builder()
        .step(move |_cx, RetentionSweep {}| {
            let (pool, sweep, clock) = (step_pool.clone(), sweep.clone(), clock.clone());
            async move {
                enqueue_due_sweeps(&pool, &sweep, clock.as_ref())
                    .await
                    .map_err(|error| underway::task::Error::Retryable(error.to_string()))?;
                To::done()
            }
        })
        .name(RETENTION_SWEEP_JOB)
        .pool(pool)
        .build()
        .await
}

/// Enqueues one `sweep` job per organization with due work at the clock's time. Returns how many.
pub async fn enqueue_due_sweeps(
    pool: &PgPool,
    sweep: &SweepOrganizationJob,
    clock: &dyn Clock,
) -> Result<usize, PrivacyJobFailed> {
    let due = sweep::organizations_due(pool, clock.now())
        .await
        .map_err(|_| PrivacyJobFailed::OrganizationsDue)?;
    for organization in &due {
        sweep
            .enqueue(&SweepOrganization {
                organization_id: organization.as_uuid(),
            })
            .await
            .map_err(|_| PrivacyJobFailed::Enqueue)?;
    }
    Ok(due.len())
}

/// Deletes `input`'s organization's rows that are due on `clock`, oldest first (spec §7.17): every
/// version of each object ([`ObjectStore::delete_permanently`]; a missing object counts as done),
/// then its row, so a crash repeats a deletion and never loses one. A row not yet due is never
/// read. Two runs may delete one object twice, which is harmless. Returns how many objects were
/// deleted. Without a `store`, succeeds only when nothing is due.
///
/// One object that fails to delete never stops the others: its row stays, records the failed
/// attempt and waits for its next one ([`repo::object_deletions::record_failure`]), and the run
/// goes on with the later rows. The run then fails, so the job is retried.
pub async fn delete_due_objects(
    pool: &PgPool,
    store: Option<&dyn ObjectStore>,
    clock: &DueClock,
    input: DeleteDueObjects,
) -> Result<u64, PrivacyJobFailed> {
    let scope = TenantScope::new(OrganizationId::from_uuid(input.organization_id));
    let database = |_: DbError| PrivacyJobFailed::DueDeletionDatabase;
    let mut deleted = 0;
    // The rows that failed in this run. A row whose next attempt falls within the run comes back
    // in a later batch; it is not tried twice, so the run ends.
    let mut failed = HashSet::new();
    loop {
        let mut tx = TenantTx::begin(pool, &scope).await.map_err(database)?;
        let due = repo::object_deletions::due(&mut tx, clock, DUE_DELETION_BATCH)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let due: Vec<_> = due
            .into_iter()
            .filter(|deletion| !failed.contains(&deletion.id))
            .collect();
        if due.is_empty() {
            break;
        }
        let store = store.ok_or(PrivacyJobFailed::DueStorageNotConfigured)?;
        for deletion in due {
            let outcome = store.delete_permanently(&deletion.object_key).await;
            let mut tx = TenantTx::begin(pool, &scope).await.map_err(database)?;
            match outcome {
                Ok(_) => {
                    repo::object_deletions::delete(&mut tx, deletion.id)
                        .await
                        .map_err(database)?;
                    deleted += 1;
                }
                Err(error) => {
                    tracing::warn!(
                        deletion_id = %deletion.id,
                        error = error.kind(),
                        "a due object could not be deleted; its row waits for its next attempt"
                    );
                    repo::object_deletions::record_failure(&mut tx, &deletion, clock)
                        .await
                        .map_err(database)?;
                    failed.insert(deletion.id);
                }
            }
            tx.commit().await.map_err(database)?;
        }
    }
    if failed.is_empty() {
        Ok(deleted)
    } else {
        Err(PrivacyJobFailed::DueObjectStore)
    }
}

/// Builds [`DELETE_DUE_OBJECTS_JOB`] on `pool`, deleting from `store` the rows due on `clock`.
pub async fn delete_due_objects_job(
    pool: PgPool,
    store: Option<Arc<dyn ObjectStore>>,
    clock: DueClock,
) -> Result<DeleteDueObjectsJob, underway::job::Error> {
    let step_pool = pool.clone();
    Job::builder()
        .step(move |_cx, input: DeleteDueObjects| {
            let (pool, store, clock) = (step_pool.clone(), store.clone(), clock.clone());
            async move {
                delete_due_objects(&pool, store.as_deref(), &clock, input)
                    .await
                    .map_err(|error| underway::task::Error::Retryable(error.to_string()))?;
                To::done()
            }
        })
        .name(DELETE_DUE_OBJECTS_JOB)
        .pool(pool)
        .build()
        .await
}

/// Builds [`ENQUEUE_DUE_DELETIONS_JOB`]: enqueues one `deletions` job per organization with a row
/// due on `clock`, so one organization's failure never blocks another.
pub async fn enqueue_due_deletions_job(
    pool: PgPool,
    deletions: DeleteDueObjectsJob,
    clock: DueClock,
) -> Result<EnqueueDueDeletionsJob, underway::job::Error> {
    let step_pool = pool.clone();
    Job::builder()
        .step(move |_cx, EnqueueDueDeletions {}| {
            let (pool, deletions, clock) = (step_pool.clone(), deletions.clone(), clock.clone());
            async move {
                enqueue_due_deletions(&pool, &deletions, &clock)
                    .await
                    .map_err(|error| underway::task::Error::Retryable(error.to_string()))?;
                To::done()
            }
        })
        .name(ENQUEUE_DUE_DELETIONS_JOB)
        .pool(pool)
        .build()
        .await
}

/// Enqueues one `deletions` job per organization with a row due on `clock`. Returns how many.
pub async fn enqueue_due_deletions(
    pool: &PgPool,
    deletions: &DeleteDueObjectsJob,
    clock: &DueClock,
) -> Result<usize, PrivacyJobFailed> {
    let due = sweep::organizations_with_due_deletions(pool, clock)
        .await
        .map_err(|_| PrivacyJobFailed::DeletionsDue)?;
    for organization in &due {
        deletions
            .enqueue(&DeleteDueObjects {
                organization_id: organization.as_uuid(),
            })
            .await
            .map_err(|_| PrivacyJobFailed::EnqueueDueDeletions)?;
    }
    Ok(due.len())
}
