//! ATS-002 S5 AC 6 on a real PostgreSQL 17 queue: an AI job that the consent guard refuses makes
//! no gateway call, writes `ai.skipped_no_consent`, and completes without a retry.
//!
//! The job is the test AI feature run as an Underway step, the way later epics' AI jobs will run:
//! its payload carries IDs only, it calls the guard before anything else (REL-03), and it ends
//! with `To::done()` when the guard refuses. The test waits on the queue's committed state
//! change, never on a timer.

use std::sync::Arc;

use ats_core::ai::{FakeProvider, ManualClock};
use ats_core::auth::OrgRole;
use ats_core::db;
use ats_core::ids::{BusinessUnitId, CandidateId, OrganizationId};
use ats_core::privacy::audit::Actor;
use ats_core::testing::ai_feature::{ScoreOutcome, ScoringFeature, fake_gateway};
use ats_core::testing::{self, TestDatabase};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgListener;
use underway::{Job, To};

const QUEUE: &str = "test.ai_score";
const DONE_CHANNEL: &str = "talvoro_test_task_done";

/// A bound on the wait for the completion notification, not a delay.
const DONE_WAIT: std::time::Duration = std::time::Duration::from_secs(60);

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

/// The job's payload: IDs only.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScoreCandidate {
    organization_id: OrganizationId,
    business_unit_id: BusinessUnitId,
    candidate_id: CandidateId,
}

#[tokio::test]
async fn a_job_without_consent_skips_the_call_and_completes_without_a_retry() {
    let test_db = TestDatabase::create().await;
    let pool = db::connect(&test_db.settings()).await.expect("connect");
    db::migrate(&pool).await.expect("migrate");
    sqlx::raw_sql(DONE_TRIGGER)
        .execute(&pool)
        .await
        .expect("install the completion trigger");
    let mut done = PgListener::connect_with(&pool).await.expect("listener");
    done.listen(DONE_CHANNEL).await.expect("listen");

    let now: Timestamp = "2026-12-07T09:00:00Z".parse().unwrap();
    let (org, unit) = testing::create_organization(&pool, "acme").await;
    let owner = testing::insert_user(&pool, org, "owner@acme.test", OrgRole::Owner, None).await;
    // A candidate who never consented to AI scoring.
    let candidate =
        testing::insert_candidate(&pool, org, unit, owner, "Ana Souza", "ana@acme.test", now).await;

    let clock = Arc::new(ManualClock::new(now));
    let fake = Arc::new(FakeProvider::new());
    let feature = ScoringFeature::new(
        pool.clone(),
        fake_gateway(fake.clone(), clock.clone()),
        clock,
    );
    let job: Job<ScoreCandidate, ()> = Job::builder()
        .step(move |_cx, input: ScoreCandidate| {
            let feature = feature.clone();
            async move {
                let outcome = feature
                    .score(
                        input.organization_id,
                        input.business_unit_id,
                        input.candidate_id,
                        Actor::System,
                    )
                    .await
                    .map_err(|err| underway::task::Error::Retryable(err.to_string()))?;
                // Stored, discarded, or skipped: the job is done either way.
                let _: ScoreOutcome = outcome;
                To::done()
            }
        })
        .name(QUEUE)
        .pool(pool.clone())
        .build()
        .await
        .expect("build the job");
    let worker = job.start();
    job.enqueue(&ScoreCandidate {
        organization_id: org,
        business_unit_id: unit,
        candidate_id: candidate,
    })
    .await
    .expect("enqueue");

    let notification = tokio::time::timeout(DONE_WAIT, done.recv())
        .await
        .expect("the job finishes within the wait bound")
        .expect("task completion notification");
    assert_eq!(notification.payload(), format!("{QUEUE}:succeeded"));

    assert!(fake.requests().is_empty(), "no gateway call");
    let attempts: i64 =
        sqlx::query_scalar("SELECT count(*) FROM underway.task_attempt WHERE task_queue_name = $1")
            .bind(QUEUE)
            .fetch_one(&pool)
            .await
            .expect("count attempts");
    assert_eq!(attempts, 1, "completed on its first attempt, never retried");
    let skips: Vec<String> = testing::snapshot(&pool, "audit_logs")
        .await
        .into_iter()
        .filter(|row| row.contains("ai.skipped_no_consent"))
        .collect();
    assert_eq!(skips.len(), 1, "{skips:?}");
    assert!(skips[0].contains(&candidate.to_string()));
    assert!(skips[0].contains("\"kind\": \"system\"") || skips[0].contains("\"kind\":\"system\""));
    assert!(
        testing::snapshot(&pool, "ai_scoring_audit_logs")
            .await
            .is_empty()
    );

    worker.shutdown().await.expect("the worker stops");
    pool.close().await;
}
