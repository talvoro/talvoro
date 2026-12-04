//! ATS-002 S7 AC 3, the property "erasure is idempotent", on a real PostgreSQL 17 database
//! (consent and privacy spec §7.6, §7.8; ADR 0004 §1, §7).
//!
//! Each case is an arbitrary sequence of portal erasures, staff erasures, sweeper runs, and clock
//! moves on one candidate of an EU unit (erased at once) or a US unit (scheduled until the end of
//! a one-year hold), some of them two at a time on separate connections. The case ends with a
//! sweeper run after the hold. The property: one anonymization (its time never changes once
//! set), one erasure request, every receipt naming that request, one `erasure.scheduled` for a
//! US candidate whose first request came before the hold ended and none otherwise, and one
//! `erasure.completed`.

mod erasure_support;

use std::sync::Arc;

use ats_core::db;
use ats_core::privacy::erasure::{ErasureReceipt, Requester};
use ats_core::privacy::registry::CandidateRef;
use ats_core::privacy::sweep;
use ats_core::repo;
use ats_core::testing::{self, TestDatabase};
use erasure_support::{Seeded, World, audit_count, system_execute};
use jiff::{SignedDuration, Timestamp};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use sqlx::PgPool;

/// The US Country Pack's legal hold. It runs from the candidate's last activity, which is the
/// moment the case seeds the candidate.
const US_LEGAL_HOLD_DAYS: i64 = 365;

#[derive(Debug, Clone, Copy)]
enum Op {
    Portal,
    Staff,
    Sweep,
    /// Moves the clock forward by this many days.
    Advance(u16),
}

#[derive(Debug, Clone, Copy)]
enum Step {
    One(Op),
    /// Two operations at the same moment, each in its own transaction.
    Both(Op, Op),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::Portal),
        Just(Op::Staff),
        Just(Op::Sweep),
        (1u16..400).prop_map(Op::Advance),
    ]
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = prop_oneof![
        op().prop_map(Step::One),
        (op(), op()).prop_map(|(a, b)| Step::Both(a, b)),
    ];
    prop::collection::vec(step, 1..8)
}

/// Runs `op` at `now`. Returns the receipt of an erasure.
async fn run(world: &World, candidate: &Seeded, op: Op, now: Timestamp) -> Option<ErasureReceipt> {
    let requester = match op {
        Op::Portal => Requester::Candidate {
            session_id: candidate.session,
            evidence_message_id: "sign-in@ats.talvoro.test".to_owned(),
        },
        Op::Staff => Requester::Staff(world.owner),
        Op::Sweep => {
            sweep::sweep_organization(&world.erasure, world.org, now)
                .await
                .unwrap();
            return None;
        }
        Op::Advance(_) => return None,
    };
    let mut tx = testing::tenant_tx(&world.pool, world.org).await;
    let receipt = world
        .erasure
        .erase(
            &mut tx,
            &CandidateRef {
                business_unit_id: candidate.unit,
                candidate_id: candidate.id,
                at: now,
            },
            requester,
            None,
        )
        .await
        .unwrap();
    tx.commit().await.unwrap();
    Some(receipt)
}

async fn run_case(
    pool: &PgPool,
    root: Arc<tempfile::TempDir>,
    us: bool,
    steps: Vec<Step>,
    case: usize,
) {
    let start: Timestamp = "2026-12-01T10:00:00Z".parse().unwrap();
    let world = World::new(pool, &format!("idempotent-{case}"), root).await;
    let unit = if us { world.us } else { world.eu };
    let candidate = world
        .seed(
            unit,
            &format!("idem{case}"),
            3_000_000_000 + case as u64,
            start,
        )
        .await;
    // Retention never ends here, so every anonymization comes from an erasure request.
    system_execute(
        pool,
        "UPDATE candidates SET retention_until = now() + interval '100 years'
         WHERE organization_id = $1",
        world.org.as_uuid(),
    )
    .await;

    let mut now = start;
    let mut receipts = Vec::new();
    let mut anonymized_at = None;
    let mut first_request_at = None;
    let steps = steps
        .into_iter()
        .chain([Step::One(Op::Advance(400)), Step::One(Op::Sweep)]);
    for step in steps {
        if let Step::One(Op::Portal | Op::Staff)
        | Step::Both(Op::Portal | Op::Staff, _)
        | Step::Both(_, Op::Portal | Op::Staff) = step
        {
            first_request_at.get_or_insert(now);
        }
        match step {
            Step::One(Op::Advance(days)) => now += SignedDuration::from_hours(i64::from(days) * 24),
            Step::One(op) => receipts.extend(run(&world, &candidate, op, now).await),
            Step::Both(a, b) => {
                let (a, b) = tokio::join!(
                    run(&world, &candidate, a, now),
                    run(&world, &candidate, b, now)
                );
                receipts.extend(a);
                receipts.extend(b);
            }
        }
        let mut tx = testing::tenant_tx(pool, world.org).await;
        let row = repo::candidates::get(&mut tx, unit, candidate.id)
            .await
            .unwrap()
            .unwrap();
        tx.commit().await.unwrap();
        if anonymized_at.is_some() {
            assert_eq!(row.anonymized_at, anonymized_at, "anonymized twice");
        }
        anonymized_at = row.anonymized_at;
    }

    let requests: Vec<String> = testing::snapshot(pool, "privacy_requests")
        .await
        .into_iter()
        .filter(|row| {
            row.contains(&candidate.id.to_string()) && row.contains("\"kind\":\"erasure\"")
        })
        .collect();
    if receipts.is_empty() {
        assert!(requests.is_empty());
        assert!(anonymized_at.is_none());
        return;
    }
    assert_eq!(requests.len(), 1, "one erasure request");
    let request_id = receipts[0].request_id;
    assert!(
        receipts
            .iter()
            .all(|receipt| receipt.request_id == request_id)
    );
    assert!(requests[0].contains(&request_id.to_string()));
    assert!(
        anonymized_at.is_some(),
        "the final sweep ran the scheduled erasure"
    );
    assert_eq!(
        audit_count(pool, "erasure.completed", candidate.id).await,
        1
    );
    assert_eq!(
        audit_count(pool, "retention.anonymized", candidate.id).await,
        0
    );
    let hold_end = start + SignedDuration::from_hours(US_LEGAL_HOLD_DAYS * 24);
    let scheduled = us && first_request_at.is_some_and(|at| at < hold_end);
    assert_eq!(
        audit_count(pool, "erasure.scheduled", candidate.id).await,
        usize::from(scheduled),
        "a US erasure waits only while the hold runs"
    );
}

#[test]
fn any_mix_of_erasures_and_sweeps_erases_once() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let test_db = runtime.block_on(TestDatabase::create());
    let pool = runtime.block_on(async {
        let pool = db::connect(&test_db.settings()).await.unwrap();
        db::migrate(&pool).await.unwrap();
        pool
    });
    let root = Arc::new(tempfile::tempdir().unwrap());
    let mut runner = TestRunner::new(Config {
        cases: 24,
        failure_persistence: None,
        ..Config::default()
    });
    let case = std::sync::atomic::AtomicUsize::new(0);
    runner
        .run(&(any::<bool>(), steps()), |(us, steps)| {
            let case = case.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            runtime.block_on(run_case(&pool, root.clone(), us, steps, case));
            Ok(())
        })
        .unwrap();
}

/// The boundary proptest found: a US request on the day the hold ends erases at once, and a
/// request the day before is scheduled.
#[test]
fn a_us_request_on_the_last_hold_day_is_scheduled_and_the_next_day_erases_at_once() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let test_db = runtime.block_on(TestDatabase::create());
    runtime.block_on(async {
        let pool = db::connect(&test_db.settings()).await.unwrap();
        db::migrate(&pool).await.unwrap();
        let root = Arc::new(tempfile::tempdir().unwrap());
        for (case, days) in [(0, 364), (1, 365)] {
            let steps = vec![
                Step::One(Op::Advance(days)),
                Step::Both(Op::Portal, Op::Portal),
            ];
            run_case(&pool, root.clone(), true, steps, case).await;
        }
    });
}
