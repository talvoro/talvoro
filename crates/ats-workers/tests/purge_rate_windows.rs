//! The `llm.purge_rate_windows` job deletes expired LLM rate windows on a real PostgreSQL 17
//! queue, and `Workers::start` records its schedule.

use std::sync::Arc;

use ats_core::ai::usage::rate_window;
use ats_core::ai::{ManualClock, PgUsageStore, UsageStore};
use ats_core::db;
use ats_core::testing::TestDatabase;
use ats_workers::{
    PURGE_RATE_WINDOWS_JOB, PURGE_RATE_WINDOWS_SCHEDULE, PurgeRateWindows, PurgeRateWindowsFailed,
    Workers,
};
use jiff::Timestamp;
use sqlx::postgres::PgListener;

const DONE_CHANNEL: &str = "talvoro_test_task_done";

/// The longest the test waits for the job's completion notification. It is a bound on the
/// wait, not a delay: the notification normally arrives in milliseconds.
const DONE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Notifies `DONE_CHANNEL` when a task reaches a terminal state, so the test waits on the
/// queue's committed state instead of a timer.
const DONE_TRIGGER: &str = r#"
CREATE FUNCTION public.test_task_done() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  PERFORM pg_notify('talvoro_test_task_done', NEW.task_queue_name || ':' || NEW.state::text);
  RETURN NEW;
END $$;
CREATE TRIGGER test_task_done AFTER UPDATE OF state ON underway.task
  FOR EACH ROW WHEN (NEW.state IN ('succeeded', 'failed', 'cancelled'))
  EXECUTE FUNCTION public.test_task_done();
"#;

#[tokio::test]
async fn the_purge_job_deletes_windows_before_the_current_minute() {
    let test_db = TestDatabase::create().await;
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    db::migrate(&pool).await.expect("migrate");
    sqlx::raw_sql(DONE_TRIGGER)
        .execute(&pool)
        .await
        .expect("install the completion trigger");
    let mut done = PgListener::connect_with(&pool).await.expect("listener");
    done.listen(DONE_CHANNEL).await.expect("listen");

    let now: Timestamp = "2026-11-30T10:15:30Z".parse().unwrap();
    let store = PgUsageStore::new(pool.clone());
    let org = ats_core::testing::any_organization(&pool).await.as_uuid();
    let (current, _) = rate_window(now);
    for minute in ["2026-11-30T09:00:00Z", "2026-11-30T10:14:00Z"] {
        assert!(
            store
                .take_rate_slot(org, minute.parse().unwrap(), 5)
                .await
                .unwrap()
        );
    }
    assert!(store.take_rate_slot(org, current, 5).await.unwrap());

    let workers = Workers::start_with_clock(pool.clone(), Arc::new(ManualClock::new(now)))
        .await
        .expect("start workers");
    let scheduled: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM underway.task_schedule WHERE task_queue_name = $1",
    )
    .bind(PURGE_RATE_WINDOWS_JOB)
    .fetch_one(&pool)
    .await
    .expect("read the schedule");
    assert_eq!(scheduled, 1, "{PURGE_RATE_WINDOWS_SCHEDULE} is recorded");

    workers
        .purge_rate_windows()
        .enqueue(&PurgeRateWindows {})
        .await
        .expect("enqueue");
    let notification = tokio::time::timeout(DONE_WAIT, done.recv())
        .await
        .expect("the job finishes within the wait bound")
        .expect("task completion notification");
    assert_eq!(
        notification.payload(),
        format!("{PURGE_RATE_WINDOWS_JOB}:succeeded")
    );

    let left: Vec<f64> =
        sqlx::query_scalar("SELECT extract(epoch FROM window_start)::float8 FROM llm_rate_windows")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(left, vec![current.as_second() as f64]);

    workers
        .shutdown()
        .await
        .expect("workers stop without error");
    pool.close().await;
}

#[test]
fn the_step_error_is_fixed_text() {
    assert_eq!(
        PurgeRateWindowsFailed.to_string(),
        "purging expired LLM rate windows failed"
    );
}
