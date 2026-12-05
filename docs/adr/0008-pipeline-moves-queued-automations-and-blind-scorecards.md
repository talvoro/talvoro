---
status: proposed
---

# Pipeline: ordering stages, moving applications, queueing stage-entry automations, and blind scorecards

A recruiter moves an application with one gesture, and four things must then be true together: the stage changed, the history has its row, the follow-up email is queued exactly once, and nobody else's move was overwritten. The same epic adds the first rule about who may read a colleague's evaluation. A page cannot be trusted with that rule.

This ADR decides how stages are ordered and serialized (A1), how a move enqueues its automations in its own transaction (A2), the lock order of moves, bulk moves, intake and stage changes (A3), where the blind-review rule lives (A4), and how existing jobs get their default stages (A5). `docs/specs/pipeline-and-scorecards.md` owns product behaviour and follows this ADR on these contracts. ADR 0003 (`TenantTx`, `SystemTx`, `BusinessUnitScope`, the error contract), ADR 0004 (the candidate lock, append-only tables, the sweeper's tenant scope) and ADR 0005 §1 (the job lock and `jobs::accepts_applications`) apply unchanged.

## Decision

### 1. Stage order and serialization (A1)

- **Keys.** A stage key is a non-empty string over `0-9A-Za-z` that does not end in `0`, compared byte by byte. The alphabet is in ASCII order, so PostgreSQL's `COLLATE "C"` and Rust's `str` comparison agree. A key is read as a base-62 fraction in the open interval (0, 1). Because no key ends in `0`, every key has a distinct fraction, and there is always a key between two keys.
- **`key_between`.** `ats_core::pipeline::position::key_between(before, after)` returns the shortest key whose fraction lies strictly between the fractions of `before` (0 when `None`) and `after` (1 when `None`); when two candidates have the same length, it takes the one nearer the middle of the interval. With both bounds `None` it returns `"V"`. It is pure, deterministic, and fails only when `before >= after`. It uses no new dependency.
- **Stage writes are serialized on the job row.** Creating a stage, changing its name, order or automations, and archiving a stage each lock the `jobs` row `FOR NO KEY UPDATE` first (filtered on `organization_id`, `business_unit_id` and `id`). Two stage writes of one job run one after the other, so the neighbours that `key_between` reads are the neighbours that the write commits next to. The lock is `FOR NO KEY UPDATE`, not the `FOR UPDATE` of ADR 0005 §1, on purpose: every insert of an application, a transition or a run takes a `FOR KEY SHARE` on the job row through its foreign key, and `FOR UPDATE` would make a stage write wait for moves while those moves wait for it (section 3). `FOR NO KEY UPDATE` still conflicts with every other stage write, with intake's `FOR SHARE` and with the job workflow's `FOR UPDATE`, which is all the serialization needs.
- **Rebalancing** runs in the same transaction, under the same lock. When the new key is longer than 32 characters, the function rewrites the keys of every active, non-archived stage of the job as evenly spaced keys of equal length, in the same order. At most 21 rows change, and it never changes an order.
- **The database backstop** is a constraint, not a trigger: `EXCLUDE USING btree (job_id WITH =, position WITH =) WHERE (archived_at IS NULL AND category = 'active') DEFERRABLE INITIALLY DEFERRED`. It is deferred so a rebalance can rewrite keys in one statement without a transient clash, and it still refuses a duplicate key at commit. A `CHECK` accepts only the key format above on `position`. The constraint covers the stages that are ordered, the `active` ones; spec §5.1 reads "unique among stages that are not archived" for them. The `hired` and `rejected` stages hold the fixed keys `x` and `y`, which no write reorders.
- **Why not renumber integers.** A reorder would write every stage row. **Why not a floating-point or integer gap.** Both run out of room and need the same rebalancing, with a worse failure.

### 2. The transactional enqueue (A2)

- **Where the pieces live.**
  - `ats-core` defines the job's queue name `pipeline.stage_entry`, its input `StageEntryInput { organization_id, transition_id }` (IDs only), and a trait `StageEntryQueue` with one method that takes `&mut PgConnection` and the input and returns a boxed future. `ats-core` is the only crate that holds a `TenantTx`'s connection (`TenantTx::conn` is `pub(crate)`), so the move function in `ats-core` calls `queue.enqueue(tx.conn(), &input)` itself. Neither `ats-api` nor `ats-workers` ever sees the connection.
  - `ats-workers` builds the Underway `Job` (queue name, retry policy, the step) with `EmailSender`, the clock, and the public base URL as the job's state, and implements `StageEntryQueue` for it with `Job::enqueue_using`.
  - `ats-api` builds that `Job` once at start-up, hands one clone to `Workers::start` and puts another in `AppState` as `Arc<dyn StageEntryQueue>`. Both build the queue by name, which registers it once.
- **The enqueue joins the move's transaction.** `enqueue_using` writes the `underway.task` row on the move's own connection, so a rollback removes the task and a commit makes it visible to the worker. The move function writes the runs first and enqueues last, inside the one `TenantTx`.
- **Tests inspect the queue in SQL.** `ats_core::testing::queued_stage_entry_jobs(pool)` reads `underway.task` filtered on `task_queue_name = 'pipeline.stage_entry'` and returns the transition IDs in the `input` column. The atomicity tests count it after a commit, after a rollback, and after a bulk move of 100.
- **The worker's scope.** `ats-core` has one named function, `pipeline::automations::run_transition(pool, clock, sender, input)`, which mints a `TenantScope` for `input.organization_id` as the retention sweeper does (ADR 0004 §7) and runs everything below in `TenantTx`s. The job holds no other path to tenant data. A payload that names a transition of another organization finds no row under row-level security and does nothing.
- **Runs.** The function loads the transition's runs and takes them one by one, each in its own transaction: lock the run row `FOR UPDATE SKIP LOCKED`, return if it is no longer `pending`, decide a skip, or send.
- **Retry.** The run row counts attempts, and Underway retries the job. A failed send commits `attempts + 1` in its own transaction before the step returns `Retryable`. When `attempts` reaches 5, the function marks the run `failed` with `send_failed` and returns success for that run, so one failing run never blocks the others of its transition, and the job ends once no run is `pending`. The job's own `RetryPolicy` is `max_attempts` 6, with exponential backoff from 30 seconds to 15 minutes. It is a backstop for a crash, never the rule.
- **No email under a lock.** The send happens after the run row is read and the transaction that read it has committed. The result is written in a second transaction. The idempotency key is the run's ID. This is the shape of ADR 0007: guard, release, send, write.

### 3. Lock order for moves, bulk moves, intake and stage changes (A3)

One order, outermost first: **candidate row, application row, stage row, job row.** Rows of the same kind are locked in ascending ID order. No statement takes a lock that is earlier in this order after it holds a later one. The exception below is only apparent.

| Operation | Locks, in order |
| :--- | :--- |
| Move | candidate `FOR UPDATE`, application `FOR UPDATE`, target stage `FOR SHARE` |
| Bulk move (up to 100) | all candidates in ascending ID order, then all applications in ascending ID order, then the target stage `FOR SHARE` |
| Intake (create an application) | candidate `FOR UPDATE`, job `FOR SHARE` (ADR 0005 §1), first active stage `FOR SHARE` |
| Create, rename, reorder or change the automations of a stage | job `FOR NO KEY UPDATE`, then the stage row it changes |
| Archive a stage | job `FOR NO KEY UPDATE`, stage `FOR UPDATE`, then a count of its applications |

- **A move knows its candidate before it locks it.** An application's candidate and job never change (spec §7.3), so the function reads `candidate_id` from the application without a lock, locks the candidate, then locks the application and checks that nothing moved.
- **The target stage is read under its lock, not before.** A move selects the target stage `FOR SHARE` as its own statement and checks `archived_at` and the job on that read. This is the rule that closes the race the spec's wording leaves open: an archive that counted zero applications and a move that read the stage before the archive committed would both succeed, and an application would sit in an archived stage. With the lock, a move that is in flight makes the archive wait and then count it, and an archive that has committed makes the move re-read the stage after its lock and answer `409 pipeline-conflict`. Row-level locks recheck the row after a wait, so the second statement sees the new version. Intake takes the same lock on the first active stage for the same reason.
- **No cycle.** A move takes its stage lock last, so a move that holds a stage lock waits for nothing but the `FOR KEY SHARE` of its foreign keys, and that conflicts with nothing a stage writer holds (`FOR NO KEY UPDATE` on the job, `FOR UPDATE` on a stage that no move holds). Intake waits for the job row only while it holds a candidate lock and no stage lock, and a stage writer never waits for a candidate or an application. A stage writer waits for a stage row only while it holds the job row. So the only waits are: intake or a stage writer on a stage writer, a stage writer on a move's stage lock, and a move on an earlier move's candidate or application: each waits for something that is waiting for nothing it holds. A rename waits for moves in flight on that stage (it conflicts with `FOR SHARE`) for the length of their transaction.
- **A bulk move is one transaction.** Two bulk moves over overlapping applications lock candidates in ascending order, so the second waits for the first and then sees stale `from_stage_id` values: `409 stage-conflict`, nothing moved. The S1 test runs them in opposite orders.
- **A lock timeout** answers the retryable `503` of ADR 0007, not a longer wait.

### 4. The blind-review rule: one reader, in `ats-core` (A4)

- **One module reads the content.** `ats_core::scorecards` keeps two repositories. `scorecards::statuses` reads rows without content columns (`id`, `application_id`, `stage_id`, `interviewer_user_id`, `status`, timestamps); the board's counts, the panel and the scorecard list use it. `scorecards::rows` reads the content columns, and its functions and row type are `pub(super)`, visible only to `scorecards::visibility`. The row type does not implement `Serialize`.
- **One function turns a row into something a response can hold.** `scorecards::visible_for(viewer, rows) -> Vec<VisibleSubmission>` is the only constructor of `VisibleSubmission`, whose fields are private and which is the only scorecard type with a schema in the OpenAPI document. The viewer is an enum: `Viewer::Staff { user_id, holds_read_all, panel_stages }` and `Viewer::Export`. The function is pure, and the blind-review proptest runs it against the reference model of spec §7.7.
- **Route coverage test.** A test in `ats-api` walks every response schema of the OpenAPI document and follows `$ref`s. It lists each operation that can reach `VisibleSubmission`, and it compares the list to a hard-coded one: `GET …/applications/{application_id}/scorecards` and `POST …/applications/{application_id}/stages/{stage_id}/scorecard`. An operation outside the list that reaches the schema fails the test. The export is covered by its own unit test, since it is not an OpenAPI operation of its own. A fixture route in the test module that returns the schema without being listed proves that the test fails.
- **Serialized JSON is checked, not only types.** The blind-review proptest serializes the response of a locked reader and asserts that no rating, recommendation or note string appears in it.
- **No per-viewer row-level security.** The rule depends on the panel, which a recruiter changes at run time, and on `scorecards.read_all`. Row-level security stays what it is for every table: the organization, as ADR 0003 sets it.
- **A submission is one transaction.** It locks the candidate, then the panelist's row `FOR UPDATE`, checks that it is `requested`, writes the snapshot and ratings, and, before it commits, builds `ApplicationScorecards` for the submitter with `visible_for` on rows read in the same transaction. Two concurrent submissions by one panelist serialize on the row lock, and the second sees `submitted`.
- **A panel change locks the candidate first** and checks "no reading before joining" (spec §7.6) after the lock, so a submission cannot land between the check and the insert.

### 5. Default stages for jobs that exist (A5)

- **In the migration.** S1's migration inserts the six default stages for every row of `jobs` with one `INSERT … SELECT` over `jobs` and a fixed list of six rows, with `gen_random_uuid()` for the IDs. No lazy path exists, so no read ever creates a stage.
- **The keys are fixed.** The four active stages get `C`, `O`, `b` and `n`; `hired` gets `x` and `rejected` gets `y`. The create path in `ats-core` writes the same six rows in the job's transaction, from the same constant, which a test compares to the migration's output.
- **Names stay null.** Every default stage has its `default_key` and a null `name` (spec §4), so the migration writes no text.
- **A deployment with no jobs is the normal case**, and the migration is then a no-op.

## Considered options

- **Integer positions with a renumber on every reorder.** Rejected: one reorder writes every stage and every concurrent reorder conflicts with it.
- **A trigger that checks stage uniqueness.** Rejected: a second copy of a rule that a constraint states in one line.
- **A non-deferrable partial unique index for the key.** Rejected: a rebalance would clash with itself inside one statement.
- **Enqueue after the commit.** Rejected: a crash between the commit and the enqueue loses the automations of a committed move, and nothing could find them again.
- **A transactional outbox table of our own, polled by a worker.** Rejected: Underway's `enqueue_using` already is one, in the same database and the same transaction.
- **The job type and its step in `ats-core`.** Rejected: `ats-core` would need the worker's email and clock state and would pull the step into the crate that handlers use.
- **Locking the whole job row for every move.** Rejected: all moves of a job would serialize behind each other and behind every intake.
- **Locking the target stage `FOR UPDATE` in a move.** Rejected: two moves into one stage would wait for each other for nothing.
- **A pipeline-wide advisory lock.** Rejected: it needs a connection budget and a startup check, as ADR 0007 found.
- **Filtering scorecard rows by viewer in row-level security.** Rejected: see section 4.
- **A SQL view without the content columns for the board.** Rejected as the only protection: a view does not stop a handler from reading the base table. The module boundary does.
- **A trait on every response type that marks it as scorecard-free.** Rejected: it fails open when someone forgets it. The route test fails closed.

## Consequences

- A move takes up to three row locks and runs one extra single-row read of the target stage. A bulk move of 100 takes up to 201 row locks in one transaction.
- Renaming or reordering a stage waits for the moves in flight on that stage.
- A stage write blocks intake and stage writes of the same job for its length, which is milliseconds.
- `ats-api` builds the same Underway `Job` that `ats-workers` runs, so the two crates share its construction function and the queue is registered once.
- S2's worker step touches tenant data only through `run_transition`. A payload cannot choose a scope other than the organization it names, and it finds nothing for a transition that is not in that organization.
- An email can repeat once when a crash falls between the send and the commit and the provider ignores idempotency keys. Spec §7.5 states the guarantee.
- A new feature that reads scorecard content adds a function to `scorecards::visibility`, a listed operation in the route test, and a case in the proptest. A feature that only needs counts uses `scorecards::statuses`.
- The migration of S1 is a data migration over `jobs`. It runs once, inside the deployment's usual migration window.
- **Not covered:** the position of cards inside a column (spec §12, Phase 2), and any scorecard edit after submission.
