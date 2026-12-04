//! The privacy jobs on the Underway queue (consent and privacy spec §7.6, §7.8; ADR 0004 §7).
//!
//! They live in `ats-core` because erasure enqueues [`DELETE_OBJECTS_JOB`] inside its own
//! transaction; `ats-workers` starts them and schedules [`RETENTION_SWEEP_JOB`]. Every payload
//! holds IDs only, and every step error has fixed text (Underway logs it with its `Display`).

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

/// Input of [`RETENTION_SWEEP_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetentionSweep {}

pub type DeleteObjectsJob = Job<DeleteObjects, ()>;
pub type SweepOrganizationJob = Job<SweepOrganization, ()>;
pub type RetentionSweepJob = Job<RetentionSweep, ()>;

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
}

/// Deletes every object `input`'s erasure still has queued, then its row; a missing object counts
/// as deleted. Returns how many objects were deleted. Without a `store`, succeeds only when
/// nothing is queued.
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
