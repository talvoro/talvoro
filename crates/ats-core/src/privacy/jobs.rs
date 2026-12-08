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
use crate::repo::object_deletions::{Claimant, DueClock};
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
///
/// Each row is claimed first ([`delete_claimed`]), as the due runner claims it, so a row the
/// runner holds or already deleted is skipped: one deletion intent has one deleter.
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
        match delete_claimed(pool, &scope, store, deletion.id, Claimant::ErasureJob)
            .await
            .map_err(database)?
        {
            Attempt::Deleted => deleted += 1,
            Attempt::Skipped => {}
            Attempt::Failed => return Err(PrivacyJobFailed::ObjectStore),
        }
    }
    Ok(deleted)
}

/// What one claimed deletion came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    /// The object and its row are gone.
    Deleted,
    /// The row was not claimed: another deleter holds or finished it, or it is no longer due.
    Skipped,
    /// The object could not be deleted; the row stays.
    Failed,
}

/// Claims the row `id` ([`repo::object_deletions::claim`]), deletes its object while the claim
/// holds, then deletes the row in the same transaction, so a crash repeats the deletion and never
/// loses one. Both deletion paths delete through here, so a row has one deleter at a time, and a
/// deleter whose read went stale (the row was deleted since, and its key may hold a replacement
/// that a later intent deletes) skips it instead of deleting the key again.
///
/// When the object fails to delete, the due run records the failed attempt on the row
/// ([`repo::object_deletions::record_failure`]); an erasure's job leaves the row as it was.
async fn delete_claimed(
    pool: &PgPool,
    scope: &TenantScope,
    store: &dyn ObjectStore,
    id: Uuid,
    claimant: Claimant<'_>,
) -> Result<Attempt, DbError> {
    let mut tx = TenantTx::begin(pool, scope).await?;
    let Some(deletion) = repo::object_deletions::claim(&mut tx, id, claimant).await? else {
        return Ok(Attempt::Skipped);
    };
    match store.delete_permanently(&deletion.object_key).await {
        Ok(_) => {
            repo::object_deletions::delete(&mut tx, deletion.id).await?;
            tx.commit().await?;
            Ok(Attempt::Deleted)
        }
        Err(error) => {
            tracing::warn!(
                deletion_id = %deletion.id,
                error = error.kind(),
                "a queued object could not be deleted; its row waits for its next attempt"
            );
            if let Claimant::DueRun(clock) = claimant {
                repo::object_deletions::record_failure(&mut tx, &deletion, clock).await?;
                tx.commit().await?;
            }
            Ok(Attempt::Failed)
        }
    }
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
/// read. Returns how many objects were deleted. Without a `store`, succeeds only when nothing is
/// due.
///
/// Each row is claimed before its object is deleted ([`delete_claimed`]), as an erasure's job
/// claims it: a row another run or job holds is skipped and left to it, and a row deleted since
/// this run read it is skipped too, so a stale read never deletes a replacement written at the
/// key before the key's later intent is due.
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
    let mut failed = false;
    // The rows this run already tried or skipped. A row whose next attempt falls within the run,
    // or that another deleter still holds, comes back in a later batch; it is not tried again, so
    // the run ends.
    let mut seen = HashSet::new();
    loop {
        let mut tx = TenantTx::begin(pool, &scope).await.map_err(database)?;
        let due = repo::object_deletions::due(&mut tx, clock, DUE_DELETION_BATCH)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let due: Vec<_> = due
            .into_iter()
            .filter(|deletion| seen.insert(deletion.id))
            .collect();
        if due.is_empty() {
            break;
        }
        let store = store.ok_or(PrivacyJobFailed::DueStorageNotConfigured)?;
        for deletion in due {
            match delete_claimed(pool, &scope, store, deletion.id, Claimant::DueRun(clock))
                .await
                .map_err(database)?
            {
                Attempt::Deleted => deleted += 1,
                Attempt::Skipped => {}
                Attempt::Failed => failed = true,
            }
        }
    }
    if failed {
        Err(PrivacyJobFailed::DueObjectStore)
    } else {
        Ok(deleted)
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
