//! Durable PostgreSQL background workers for Talvoro, on the Underway job queue.
//!
//! Workers share the API's connection pool and the `underway` schema that
//! [`ats_core::db::migrate`] creates. They wait on PostgreSQL notifications for new tasks and stop
//! when [`Workers::shutdown`] is called (REL-03). Inside Underway, each worker also re-checks the
//! queue once a minute in case it missed a notification, and a scheduler loop per queue enqueues
//! cron-scheduled tasks; Talvoro adds no polling loop of its own.

use std::sync::Arc;

use ats_core::ai::{Clock, PgUsageStore, SystemClock};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use underway::job::JobHandle;
use underway::{Job, To, ZonedSchedule};

/// Queue name of the job that does nothing. It proves the queue works end to end.
pub const NOOP_JOB: &str = "system.noop";

/// Input of [`NOOP_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noop {}

/// The [`NOOP_JOB`] job: one step that completes at once.
pub type NoopJob = Job<Noop, ()>;

/// Queue name of the job that deletes expired rows: LLM rate windows, sessions, and login
/// throttling windows (ADR 0003 §3). The name predates the session cleanup and is kept so the
/// recorded schedule stays valid.
pub const PURGE_RATE_WINDOWS_JOB: &str = "llm.purge_rate_windows";

/// When [`PURGE_RATE_WINDOWS_JOB`] runs: every ten minutes, in UTC. Expired rows are never read
/// again, so the interval only bounds how many rows wait to be deleted.
pub const PURGE_RATE_WINDOWS_SCHEDULE: &str = "0 */10 * * * *[UTC]";

/// Input of [`PURGE_RATE_WINDOWS_JOB`]. It carries no data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeRateWindows {}

/// The [`PURGE_RATE_WINDOWS_JOB`] job: runs [`purge_expired`].
pub type PurgeRateWindowsJob = Job<PurgeRateWindows, ()>;

/// The step error of [`PURGE_RATE_WINDOWS_JOB`]: which purge failed. Underway logs a step error
/// with its `Display`, so the text is fixed (never SQL or driver text) and names every purge
/// that failed. The task is retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PurgeExpiredFailed {
    #[error("purging expired LLM rate windows failed")]
    RateWindows,
    #[error("purging expired sessions and login throttling windows failed")]
    AuthExpiry,
    #[error(
        "purging expired LLM rate windows failed; \
         purging expired sessions and login throttling windows failed"
    )]
    Both,
}

/// System scope: deletes the LLM rate windows before the current UTC minute
/// ([`PgUsageStore::purge_expired_rate_windows`]), then the expired sessions and ended login
/// throttling windows ([`ats_core::auth::cleanup::purge_expired`]). `clock` decides what has
/// expired. Both purges always run: a failure in the first does not skip the second, and the
/// error names each one that failed.
pub async fn purge_expired(pool: &PgPool, clock: &dyn Clock) -> Result<(), PurgeExpiredFailed> {
    let now = clock.now();
    let rate_windows = PgUsageStore::new(pool.clone())
        .purge_expired_rate_windows(now)
        .await
        .is_ok();
    let auth = ats_core::auth::cleanup::purge_expired(pool, now)
        .await
        .is_ok();
    match (rate_windows, auth) {
        (true, true) => Ok(()),
        (false, true) => Err(PurgeExpiredFailed::RateWindows),
        (true, false) => Err(PurgeExpiredFailed::AuthExpiry),
        (false, false) => Err(PurgeExpiredFailed::Both),
    }
}

/// Builds [`PURGE_RATE_WINDOWS_JOB`] on `pool`. `clock` decides which rows have expired.
pub async fn purge_rate_windows_job(
    pool: PgPool,
    clock: Arc<dyn Clock>,
) -> Result<PurgeRateWindowsJob, WorkerError> {
    let purge_pool = pool.clone();
    Ok(Job::builder()
        .step(move |_cx, PurgeRateWindows {}| {
            let (pool, clock) = (purge_pool.clone(), clock.clone());
            async move {
                purge_expired(&pool, clock.as_ref())
                    .await
                    .map_err(|err| underway::task::Error::Retryable(err.to_string()))?;
                To::done()
            }
        })
        .name(PURGE_RATE_WINDOWS_JOB)
        .pool(pool)
        .build()
        .await?)
}

/// Job queue failures. `Display` never includes driver text; the cause stays reachable through
/// `source()` for the server log.
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    #[error("the job queue failed")]
    Queue(#[from] underway::job::Error),
    /// A job schedule in this crate does not parse.
    #[error("a job schedule is invalid")]
    Schedule,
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
    purge_rate_windows: PurgeRateWindowsJob,
    handles: Vec<JobHandle>,
}

impl std::fmt::Debug for Workers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workers")
            .field("jobs", &[NOOP_JOB, PURGE_RATE_WINDOWS_JOB])
            .field("running", &self.handles.len())
            .finish()
    }
}

impl Workers {
    /// Builds every job, records each job's schedule, and starts its worker (and, for a
    /// scheduled job, its scheduler) on `pool`. The database must be migrated.
    pub async fn start(pool: PgPool) -> Result<Self, WorkerError> {
        Self::start_with_clock(pool, Arc::new(SystemClock)).await
    }

    /// [`Self::start`] with an injectable clock, for tests.
    pub async fn start_with_clock(
        pool: PgPool,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, WorkerError> {
        let noop = noop_job(pool.clone()).await?;
        let purge_rate_windows = purge_rate_windows_job(pool, clock).await?;
        let schedule: ZonedSchedule = PURGE_RATE_WINDOWS_SCHEDULE
            .parse()
            .map_err(|_| WorkerError::Schedule)?;
        purge_rate_windows
            .schedule(&schedule, &PurgeRateWindows {})
            .await?;
        let handles = vec![noop.start(), purge_rate_windows.start()];
        Ok(Self {
            noop,
            purge_rate_windows,
            handles,
        })
    }

    /// The [`NOOP_JOB`] job, for enqueueing.
    pub fn noop(&self) -> &NoopJob {
        &self.noop
    }

    /// The [`PURGE_RATE_WINDOWS_JOB`] job, for enqueueing a run outside its schedule.
    pub fn purge_rate_windows(&self) -> &PurgeRateWindowsJob {
        &self.purge_rate_windows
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
