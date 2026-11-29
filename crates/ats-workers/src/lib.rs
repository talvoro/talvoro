//! Durable PostgreSQL background workers for Talvoro, on the Underway job queue.
//!
//! Workers share the API's connection pool and the `underway` schema that
//! [`ats_core::db::migrate`] creates. They wait on PostgreSQL notifications for new tasks and stop
//! when [`Workers::shutdown`] is called (REL-03). Inside Underway, each worker also re-checks the
//! queue once a minute in case it missed a notification, and a scheduler loop per queue enqueues
//! cron-scheduled tasks; Talvoro adds no polling loop of its own.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use underway::job::JobHandle;
use underway::{Job, To};

// Linked for the shared migrations and settings; workers run on the schema `ats-core` migrates.
use ats_core as _;

/// Queue name of the job that does nothing. It proves the queue works end to end.
pub const NOOP_JOB: &str = "system.noop";

/// Input of [`NOOP_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noop {}

/// The [`NOOP_JOB`] job: one step that completes at once.
pub type NoopJob = Job<Noop, ()>;

/// Job queue failures. `Display` never includes driver text; the cause stays reachable through
/// `source()` for the server log.
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("the job queue failed")]
    Queue(#[from] underway::job::Error),
}

/// Builds [`NOOP_JOB`] on `pool`. Registers the queue in the database if it is not there yet.
pub async fn noop_job(pool: PgPool) -> Result<NoopJob, WorkerError> {
    Ok(Job::builder()
        .step(|_cx, Noop {}| async move { To::done() })
        .name(NOOP_JOB)
        .pool(pool)
        .build()
        .await?)
}

/// The running workers, one per job.
pub struct Workers {
    noop: NoopJob,
    handles: Vec<JobHandle>,
}

impl std::fmt::Debug for Workers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workers")
            .field("jobs", &[NOOP_JOB])
            .field("running", &self.handles.len())
            .finish()
    }
}

impl Workers {
    /// Builds every job and starts its worker on `pool`. The database must be migrated.
    pub async fn start(pool: PgPool) -> Result<Self, WorkerError> {
        let noop = noop_job(pool).await?;
        let handles = vec![noop.start()];
        Ok(Self { noop, handles })
    }

    /// The [`NOOP_JOB`] job, for enqueueing.
    pub fn noop(&self) -> &NoopJob {
        &self.noop
    }

    /// Stops every worker. Each one finishes the tasks it is running (up to the task timeout),
    /// then returns. Returns the first worker error, after every worker was asked to stop.
    pub async fn shutdown(self) -> Result<(), WorkerError> {
        let mut first_error = None;
        for handle in self.handles {
            if let Err(err) = handle.shutdown().await {
                first_error.get_or_insert(err);
            }
        }
        first_error.map_or(Ok(()), |err| Err(err.into()))
    }
}
