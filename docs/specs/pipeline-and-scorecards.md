# Kanban Pipeline, Stage-Entry Automations, and Blind Scorecards

- **Status:** Draft (revision 7: the Board added three owner requirements to v1, the board at volume (§7.9), the live board (§7.10), and search and filter inside the pipeline (§7.11), with slices S6 to S8; a move of a held application enqueues nothing (§7.4); the `StaffPrincipal` rules follow ADR 0008 as frozen at `062834248faf4fe0d7503b34f4a88c04f896b6b0`). Slices S1 to S8 are ready to file once this spec is merged. S1 builds on ATS-003 S3 (open jobs and `jobs::accepts_applications`) and on the guarded `TenantTx` of ADR 0007 §1 (ATS-001 S8a1), neither on `main` yet (§11.4). S1, S2, and S3 build on the architecture decisions A1 to A5 (§11.2), answered by ADR 0008 (`docs/adr/0008-pipeline-moves-queued-automations-and-blind-scorecards.md`, pull request #67), which must be on `main` before each slice's own code starts.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-004. Depends on ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004), ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003), and ATS-000 (`docs/specs/shared-core-infrastructure.md`).

## 1. Why

Once a job is open, the hiring team's daily work is moving people through it: who is new, who is waiting for an interview, who needs an answer. A recruiter needs to see the whole pipeline at a glance and move a candidate with one gesture, from a mouse or a keyboard, without waiting for the server. Each move must be recorded, so the history of every application is reliable, and the follow-up that a stage calls for (an email to the candidate, a note to the hiring manager) must happen once and only if the move really happened.

Interview feedback has a second, quieter problem: anchoring. An interviewer who reads a colleague's "strong no" before writing their own evaluation tends to agree with it, and the panel stops being independent. Talvoro makes the evaluation blind by rule, not by convention: an interviewer cannot read the other evaluations of a stage until they have submitted their own, and the API, not the page, enforces it.

This epic delivers:

- a per-job **pipeline** of ordered **stages**, customizable by the hiring team, with stable ordering by fractional index;
- **applications** that link a candidate to a job, and **stage moves**, single and bulk, that record their history and enqueue the stage's automations in one database transaction;
- **stage-entry automations** that email the candidate or notify team members, run by the worker once per move, never twice for one run, and never when the move rolled back;
- **blind scorecards**: per-stage templates, a panel of interviewers per application and stage, and a visibility rule that hides peer evaluations until the reader has submitted their own;
- a keyboard-accessible **Kanban board** with optimistic moves, and a **scorecard drawer**;
- a board that stays fast with **more than 100,000 applications on one job**, proven by a measured volume run;
- a **live board**: everyone looking at the same job's board sees the others' changes within a second, without a reload;
- **search and filter** inside the board, which never reveal a value the viewer sees masked.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Pipeline stages (CE).** `pipeline_stages`, one ordered set per job, created with the job; adding, renaming, reordering, and archiving stages; the fractional index that orders them.
2. **Applications (CE).** A minimal `applications` table: a candidate in a job, its current stage, and how it got there. Staff add an existing or a new candidate to an `open` job. ATS-005 extends this record with the public application form; it does not create another one.
3. **Stage moves (CE).** `POST …/applications/{application_id}/move-stage` and a bulk move, which in one transaction change the stage, append `stage_transitions`, and enqueue the stage-entry automations.
4. **Stage-entry automations (CE).** `entry_automations_json` on each stage, two automation types (`send_candidate_email`, `notify_users`), an Underway job per move, and a run record per automation.
5. **Blind scorecards (CE).** `scorecard_templates` per stage, `scorecard_submissions` per interviewer, the panel, and the blind-review visibility rule, enforced in `ats-core`.
6. **Frontend (CE).** The Kanban board (`@dnd-kit` with keyboard support, TanStack Query optimistic updates, virtualized columns with infinite scroll), the stage settings with the automation editor, the application drawer with its history, the scorecard drawer (`shadcn/ui` `Sheet`), and the interviewer's scorecard list, in `en-US` and `pt-BR`, Light and Dark.
7. **Board at volume (CE, Board requirement R1).** The read-path rules, the reference dataset, and the p95 budgets of §7.9, proven by deterministic tests in the pull request gate and by a scheduled volume run whose green result is a release criterion.
8. **Live board (CE, Board requirement R2).** IDs-only events of committed changes, streamed to every open board of the job, with authorization that lasts and a resync instead of a stale board (§7.10).
9. **Search and filter (CE, Board requirement R3).** Search by candidate name and email, filters by time in stage and scorecard status, filtered counts, and the privacy invariant that search is never an oracle (§7.11).

## 3. Out of scope

- **The public application form, resumes, knockout answers, and deduplication (ATS-005).** This epic adds applications made by staff only. ATS-005 adds its own `source` values and intake path on the same table and follows the same `accepts_applications` contract (§7.3).
- **Interview scheduling and calendars (ATS-012).** A panel here is a list of people asked for a scorecard; it has no time slot.
- **AI scoring, matching, and explainability (ATS-006+018+019).** Nothing in this epic calls the LLM gateway or reads candidate data for AI.
- **Automatic rejection of any kind.** No automation moves an application, and no automation type exists that could; a stage move is always a person's or an API client's explicit request (positioning: integrity signals never auto-reject, ATS-021).
- **Filling openings from the pipeline.** Moving an application into the `hired` stage does not fill a job opening; a person fills it as in ATS-003 §7.5, and ATS-015 fills it when an offer is accepted.
- **Offers (ATS-015), dashboards and funnel reports (ATS-016).** `stage_transitions` is the history they will read.
- **Bulk moves of more than 100 applications** (Board, 2026-12-05).
- **Presence** (who is viewing a board or dragging a card) (Board, 2026-12-05).
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, and the job requisitions spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext`, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `PipelineStageId`, `ApplicationId`, `StageTransitionId`, `StageAutomationRunId`, `ScorecardTemplateId`, and `ScorecardSubmissionId` are distinct newtypes over UUID.
- **Business-unit-owned.** Stages, applications, and scorecards belong to the job's business unit and live under `/v1/business-units/{business_unit_id}/…`. The epics pack writes the move route as `/api/v1/applications/{id}/move-stage`; Talvoro's convention (multi-tenant spec §7, job requisitions spec §4) puts it at `/v1/business-units/{bu}/applications/{application_id}/move-stage`. Repository functions take `(&mut TenantTx, BusinessUnitId, …)` and filter on both columns (REL-01).
- **One lock order.** Explicit locks are taken in one order, outermost first: **candidate row, application row, job row, stage row, scorecard row** (ADR 0008 §3), rows of one kind in ascending ID order. Nothing locks a candidate or an application while it holds the job row. A move or a submission never locks the job row explicitly; it holds only the implicit `FOR KEY SHARE` its inserts take through their foreign keys. Every operation that reads or writes a candidate's application data locks the candidate row first (ADR 0004 §1), and a **scorecard read** (`visible_for`, and the staff export through it) takes the candidate `FOR SHARE` before it reads the panel, so a panel change cannot commit between the two reads. The lock table of ADR 0008 §3 is the reference for every operation of this epic; the sections below name each operation's locks only to state its rules. Every check that depends on a locked row (`anonymized_at`, the current stage, a stage's `archived_at`, a panelist's status, `panel.already_readable`) runs after the lock is held, never before.
- **Guarded transactions.** Every write of this epic (moves, bulk moves, intake, stage writes, panel changes, submissions, and each transaction of the stage-entry worker) runs in the guarded `TenantTx` of ADR 0007 §1: `READ COMMITTED`, and a `lock_timeout` that answers the retryable `503` of ADR 0007 §1. No slice adds a second constructor.
- **Erasure is ordered by the candidate lock.** Erasure (ADR 0004 §1) takes the candidate row `FOR UPDATE` before it reaches this epic's providers. Every write of this epic that touches a candidate's data locks the same row first and checks `anonymized_at` under it, so a write either commits before erasure reads its rows or sees the candidate anonymized and writes nothing.
- **Composite foreign keys bind every reference to one job.** A row that names a stage or an application of a job carries the job and references it with a composite key `(organization_id, business_unit_id, job_id, …)` (§5), so the database refuses a reference to another job's stage or application.
- **Hiring events are candidate activity.** Creating an application, moving it, and submitting a scorecard set the candidate's `last_activity_at` to the operation's time and recompute `retention_until` (consent and privacy spec §5.1, §6.4), so a candidate in an active process is not anonymized by the retention sweeper mid-process. An anonymized candidate's activity is not changed.
- **Staff free text** (email templates, notification messages, scorecard notes) never appears in logs, metric labels, Problem Details, `audit_logs` details, or job payloads.
- **Default stage names are not stored as text.** A stage created by default has a `default_key` and a null `name`; the frontend shows the translated label of its key, and a person who renames it sets `name`. So no Portuguese text is written by `ats-core` (`CLAUDE.md` §1). Server-side text that must name a stage (the internal notification email, the candidate export) uses `name`, else the `en-US` label of its key.
- **JSON columns** (`entry_automations_json`, `attributes`, `ratings`, `automation_json`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `pipeline-not-ready` | 409 | Intake or the board on a job that has no active stage (a job created by an older binary during a deploy, ADR 0008 §5). Nothing is written. |
| `stage-conflict` | 409 | A move's `from_stage_id` is not the application's current stage (another person moved it first). `detail` names nothing but the conflict; the body carries `current_stage_id` for each conflicting application. |
| `pipeline-conflict` | 409 | A stage change breaks a pipeline rule: archiving a stage that holds applications, archiving the `hired` or `rejected` stage, the 21st active stage, a move to an archived stage. `detail` names the rule. |
| `application-exists` | 409 | The candidate already has an application to this job. The body carries the existing `application_id`. |
| `not-a-panelist` | 403 | Submitting a scorecard for an application and stage where the caller is not on the panel. |
| `scorecard-already-submitted` | 409 | A second submission by the same panelist for the same application and stage. |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `job-state-conflict` (adding an application to a job that is not `open`), `candidate-anonymized` (adding, paneling, or scoring an anonymized candidate), `csrf-rejected`.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `pipeline_stages` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id` | uuid | Foreign keys; row-level security. |
| `job_id` | uuid | Composite foreign key `(organization_id, business_unit_id, job_id)` to `jobs`. |
| `category` | text | `active`, `hired`, or `rejected`. |
| `default_key` | text, nullable | `applied`, `screening`, `interview`, `offer`, `hired`, or `rejected` for a stage created by default; null for a stage a person added. |
| `name` | text, nullable | 1 to 60 characters after trimming. Null only while `default_key` is set (a `CHECK`). |
| `position` | `text COLLATE "C" NOT NULL` | The fractional index key (§6). The column carries the collation, because the database default (for example `en_US.utf8`) sorts `b, C, n, O` and would show the default stages out of order; no query repeats it. Unique per job among active stages that are not archived (a deferred exclusion constraint, ADR 0008 §1). Ordered only within the `active` category; `hired` and `rejected` hold the fixed keys `x` and `y`. |
| `entry_automations_json` | jsonb | `[ Automation ]`, 0 to 5 (§7.4). Default `[]`. |
| `archived_at` | timestamptz, nullable | An archived stage receives no move and is hidden from the board; its history stays. |
| `created_at`, `updated_at` | timestamptz | |

**Default pipeline.** Every job gets six stages in the transaction that creates it: `applied`, `screening`, `interview`, `offer` (category `active`, in that order), `hired` (category `hired`), and `rejected` (category `rejected`). S1's migration adds the same six stages to every job that exists when it runs.

**Rules.** A job has 1 to 20 stages of category `active` that are not archived, exactly one `hired` stage, and exactly one `rejected` stage. The `hired` and `rejected` stages can be renamed and given automations, but never archived or reordered; the board always shows them after the active stages, `hired` first. A stage that holds an application cannot be archived (`409 pipeline-conflict`). Stage changes are allowed in every job status except `closed` and `filled`, where they get `409 job-state-conflict`.

### 5.2 `applications` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id` | uuid | Foreign keys; row-level security. |
| `job_id` | uuid | Composite foreign key to `jobs`. |
| `candidate_id` | uuid | Composite foreign key `(organization_id, business_unit_id, candidate_id)` to `candidates`: a candidate applies only to jobs of their own unit. Never cascades a delete (consent and privacy spec §5.8). |
| `current_stage_id` | uuid | Composite foreign key `(organization_id, business_unit_id, job_id, current_stage_id)` to `pipeline_stages`. |
| `stage_entered_at` | timestamptz | When the application entered its current stage. |
| `source` | text | `staff` in this epic. ATS-005 adds its values. |
| `created_by` | jsonb | The principal, `{ kind: "user" \| "api_key", id }`, as in `jobs.created_by`. |
| `automations_held` | boolean | `NOT NULL DEFAULT false`. True while a held intake (§7.3) waits for its release; staff intake never sets it. While it is true, no move of the application writes a run or queues a job (§7.4). |
| `created_at`, `updated_at` | timestamptz | |

One application per (job, candidate): a unique index; a second one gets `409 application-exists`. The index `(current_stage_id, stage_entered_at, id)` serves every column read and count of the board (§7.9).

### 5.3 `stage_transitions` (CE, S1, append-only)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id` | uuid | Foreign keys; row-level security. `(organization_id, business_unit_id, job_id, application_id)` is a composite foreign key to `applications`. |
| `from_stage_id` | uuid, nullable | Null for the transition that creates the application. Composite foreign key `(organization_id, business_unit_id, job_id, from_stage_id)` to `pipeline_stages`. |
| `to_stage_id` | uuid | Composite foreign key `(organization_id, business_unit_id, job_id, to_stage_id)` to `pipeline_stages`. |
| `moved_by` | jsonb | The principal, `{ kind, id }`. |
| `bulk_move_id` | uuid, nullable | Shared by every transition of one bulk move. |
| `moved_at` | timestamptz | |

Append-only like `audit_logs` (consent and privacy spec §5.5, ADR 0004 §3): the existing `talvoro_append_only()` triggers refuse `UPDATE`, `DELETE`, and `TRUNCATE` with SQLSTATE `55000`, and the migration revokes those privileges. It holds no PII, so erasure keeps it whole. `pipeline_stages` and `applications` each gain the unique key `(organization_id, business_unit_id, job_id, id)` that these references need, in the same migration (ADR 0008 §1).

### 5.4 `stage_automation_runs` (CE, S2)

One row per email a transition will send, written in the move's transaction: a `send_candidate_email` automation writes one run, and a `notify_users` automation writes one run per listed recipient (at most 20). So a run is exactly one message, its `id` is that message's idempotency key, and a failure for one recipient never repeats the email to another (ADR 0008 §2).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. Also the idempotency key of the run's one email (§7.5). |
| `organization_id`, `business_unit_id`, `application_id`, `transition_id` | uuid | Foreign keys; row-level security. |
| `automation_id` | uuid | The automation's `id` in `entry_automations_json`. |
| `recipient_user_id` | uuid, nullable | The one recipient of a `notify_users` run; null for a `send_candidate_email` run (a `CHECK` on the type in `automation_json`). |
| `automation_json` | jsonb | A copy of the automation as it was at the move, so a later edit never changes a queued run. |
| `status` | text | `pending`, `sending`, `sent`, `skipped`, or `failed`. `sending` means a delivery has claimed the run (§7.5). |
| `claimed_until` | timestamptz, nullable | The end of the current claim, from the database clock. Set exactly when `status` is `sending` (a `CHECK`). |
| `claim_token` | uuid, nullable | A new token for each claim; the result write is fenced on it (§7.5). Set exactly when `status` is `sending` (a `CHECK`). |
| `outcome_code` | text, nullable | Why a run was skipped or failed: `stage_left`, `candidate_erased`, `no_email`, `no_recipient` (the recipient can no longer read the application or no longer holds `candidates.pii.read`), `send_failed`. Never a provider's error text. |
| `attempts` | integer | Claims so far, 0 to 5. An attempt is counted when the run is claimed, not when a send fails (§7.5). |
| `created_at` | timestamptz | |
| `completed_at` | timestamptz, nullable | Set when `status` becomes `sent`, `skipped`, or `failed`. |

A run is **deliverable** when it is `pending`, or `sending` with `claimed_until` in the past (a crash or a timeout left it).

### 5.5 `scorecard_templates` (CE, S3)

At most one per stage. A stage without one collects no scorecards.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Foreign keys; row-level security. |
| `stage_id` | uuid | Unique. Composite foreign key to `pipeline_stages` of the same job. |
| `attributes` | jsonb | `[ { id, name, description, criterion_id } ]`, 1 to 20, with the limits of the job's `scorecard_template` (job requisitions spec §5.1). `criterion_id` is null or a criterion of the job. |
| `created_at`, `updated_at` | timestamptz | |

The editor offers "Copy from the job's scorecard template", which fills `attributes` from `jobs.scorecard_template`; the API copies nothing by itself.

### 5.6 `scorecard_submissions` (CE, S3)

One row per panelist per application and stage. The row exists from the moment the person is put on the panel (`requested`), so the panel and the submissions are one table.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id`, `stage_id` | uuid | Foreign keys; row-level security. Composite foreign keys `(organization_id, business_unit_id, job_id, stage_id)` to `pipeline_stages` and `(organization_id, business_unit_id, job_id, application_id)` to `applications`, so a scorecard row's stage and application belong to the same job. |
| `interviewer_user_id` | uuid | Composite foreign key to `users`. Unique per (application, stage). |
| `status` | text | `requested` or `submitted`. |
| `template_snapshot` | jsonb, nullable | The template's attributes at submission, so a later template edit never changes what an evaluation meant. |
| `ratings` | jsonb, nullable | `[ { attribute_id, rating, note } ]`: one entry per snapshot attribute; `rating` is `strong_no`, `no`, `yes`, `strong_yes`, or null (not assessed); `note` at most 1,000 characters. |
| `recommendation` | text, nullable | `strong_no`, `no`, `yes`, or `strong_yes`. Required to submit. |
| `notes` | text, nullable | At most 10,000 characters. Staff free text (§4). |
| `requested_by` | jsonb | The principal that put this person on the panel. |
| `requested_at` | timestamptz | |
| `submitted_at` | timestamptz, nullable | Set exactly when `status` is `submitted` (a `CHECK`), together with `template_snapshot`, `ratings`, and `recommendation`. |

**Final once submitted (P4).** No operation changes a `submitted` row, and a panel change never removes one.

## 6. Fractional indexing (CE, S1)

Stages are ordered by a string key, so a reorder writes one row, never a renumbering of every stage.

- **Keys.** Non-empty strings over the 62 characters `0-9A-Za-z`, compared byte by byte (PostgreSQL `COLLATE "C"`), that do not end in `0`. A key that ends in `0` is never produced, so there is always a key between any two keys.
- **`ats_core::pipeline::position::key_between(before: Option<&Key>, after: Option<&Key>) -> Result<Key, PositionError>`** is pure. With both bounds, it returns a key strictly between them; with one, a key strictly before or after it; with none, a fixed first key. It fails only when `before >= after`.
- **Placement in the API.** A client never sends a key. It sends `after_stage_id` (null for the first place), and the server computes the key between that stage and the next active stage in the same transaction, with the job's stage writes serialized (A1).
- **Rebalancing.** When a new key would be longer than 32 characters, the server instead rewrites the keys of every active stage of the job, evenly spaced and in the same order, in the same transaction. The order never changes; only keys do.
- **Properties** (the S1 proptest):
  - for every pair of valid keys `a < b`, `key_between(a, b)` is valid and `a < k < b`; `key_between(None, b) < b`; `key_between(a, None) > a`;
  - for every sequence of up to 200 stage operations (insert after any stage or first, move any stage after any stage or first, archive any stage), the order by key equals the order of a reference list, keys of active stages are unique, and every key is valid and at most 32 characters long;
  - 1,000 inserts at the same place keep the order and the 32-character limit (rebalancing happens and is invisible in the order);
  - the result is deterministic.

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `applications.read` | unit | **new:** owner, admin, recruiter, hiring_manager, client_reviewer (masked, §8). Reads the board, applications, and their history. |
| `applications.manage` | unit | **new:** owner, admin, recruiter, hiring_manager. Adds candidates to jobs, moves applications, and sets panels. |
| `scorecards.read_all` | unit | **new:** owner, admin, recruiter, hiring_manager; users only, never an API key. Reads every submitted scorecard of the unit, except where the blind rule locks the reader as a panelist (§7.7). |
| `jobs.manage` | unit | unchanged grants. Now also edits a job's stages, automations, and scorecard templates. |
| `interviews.feedback.write` | unit | unchanged grants. A user with it may be put on a panel and submit their own scorecard; it never reads anyone else's. Users only: an API key never submits a scorecard. |

S1 adds `applications.read` and `applications.manage`; S3 adds `scorecards.read_all`. Each slice updates the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot. An organization-wide `admin` API key gets `applications.read` and `applications.manage`, never `scorecards.read_all` (the permission-matrix property test asserts it).

### 7.2 Pipeline stages (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/jobs/{job_id}/stages` | `jobs.read` | `?include_archived=true` | `200 { items }` in board order | `404` |
| `POST …/jobs/{job_id}/stages` | `jobs.manage` | `{ name, after_stage_id? }` | `201` stage (category `active`) | `409 pipeline-conflict` (21st active stage), `409 job-state-conflict`, `422` |
| `PATCH …/jobs/{job_id}/stages/{stage_id}` | `jobs.manage` | `{ name?, after_stage_id?, entry_automations? }` | `200` stage | `409 pipeline-conflict` (reordering `hired` or `rejected`), `409 job-state-conflict`, `422` |
| `POST …/jobs/{job_id}/stages/{stage_id}/archive` | `jobs.manage` | — | `200` stage | `409 pipeline-conflict` (holds applications; `hired` or `rejected`; last active stage) |

- **Stage writes are serialized on the job.** Creating, renaming, reordering, archiving a stage, and changing its automations lock the job row `FOR NO KEY UPDATE` first (ADR 0008 §1). Archiving then locks the stage `FOR UPDATE` and only then checks whether any application is in it (an `EXISTS` on the index of §5.2, never a count, §7.9), so it waits for a move in flight into that stage and sees it.

- `…` is `/v1/business-units/{business_unit_id}`.
- The stage response is `{ id, job_id, category, default_key, name, position, entry_automations, has_scorecard_template, archived_at, created_at, updated_at }`. `entry_automations` is validated per §7.4 from S1, so the stage settings page can be built against S1; S2 makes them run.
- Setting `name` to null on a default stage restores its translated label; on a stage without `default_key` it gets `422`.
- `audit_logs`: `pipeline.stage_created`, `pipeline.stage_updated` (with the names of the changed fields, never their values), `pipeline.stage_archived`, with `subject: { kind: "job", id }` and the stage ID.

### 7.3 Applications and the board (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/jobs/{job_id}/applications` | `applications.manage` | `{ candidate_id }` | `201` application, in the first active stage | `409 application-exists`, `409 job-state-conflict` (job not `open`), `410 candidate-anonymized`, `404` (candidate of another unit) |
| `GET …/jobs/{job_id}/pipeline` | `applications.read` | `?limit_per_stage` (max 100, default 50), and from S7 the search and filter parameters of §7.11 | `200 { job: { id, title, status }, stages: [ { stage, application_count, items, next_cursor } ] }`; S7 adds `matching_count` to each stage | `404`, `422` |
| `GET …/jobs/{job_id}/applications` | `applications.read` | `?stage_id&cursor&limit` (max 100, default 50), and from S7 the parameters of §7.11 | `200 { items, next_cursor }` | `404`, `422` (`cursor.invalid`) |
| `GET …/applications/{application_id}` | `applications.read` | — | `200` application with `history` | `404` |
| `GET …/candidates/{candidate_id}/applications` | `applications.read` | — | `200 { items }` | `404` |

- Intake and the board answer `409 pipeline-not-ready` for a job that has no active stage.

- **Intake contract (ADR 0005 §1).** Creating an application locks the candidate row `FOR UPDATE` and checks `anonymized_at` (`410`), then locks the job row `FOR SHARE`, reads the status under that lock, and calls `jobs::accepts_applications` (a job that is not `open` gets `409 job-state-conflict`), then locks the first active stage `FOR SHARE` (ADR 0008 §3). The creation writes a `stage_transitions` row with a null `from_stage_id` and enqueues the first stage's automations like any move (S2).
- **Held automations (for ATS-005).** The `ats-core` intake function takes a dispatch parameter: `Enqueue` (staff intake through `POST …/jobs/{job_id}/applications`, unchanged) or `Hold`. A held intake writes the application and its creation transition with `automations_held = true`, and writes no automation run and queues no job. ATS-005's public application uses `Hold`, so no email reaches a candidate before they confirm. A second `ats-core` function, called by the ATS-005 confirmation, releases the hold in one guarded transaction: it locks the candidate `FOR SHARE` and then the application `FOR UPDATE` (the order of §4), returns when `automations_held` is already false, sets it false, and, only when the creation transition is still the application's latest (the application has not left its first stage) and the candidate is not anonymized, writes the first stage's runs and enqueues `pipeline.stage_entry` for that transition, as a move does (§7.4). So the release enqueues each run once, however often it is called, and enqueues nothing for an application that has moved on. Neither function has an HTTP operation of its own in this epic. **The release acts only on the creation transition:** it never replays the automations of a stage the application entered while held, and moves made while held write no run (§7.4).
- **Cards** (`items`) are `{ id, job_id, candidate: { id, full_name, email, anonymized }, stage_id, stage_entered_at, created_at, scorecards: { requested, submitted } }`, ordered by `(stage_entered_at, id)`, oldest first, and paged by the keyset cursor of §7.9. **Every candidate field of every response of this epic passes through `PiiMasker` (§8):** the cards, the application response, `GET …/candidates/{candidate_id}/applications`, `ApplicationScorecards.candidate`, and the `GET …/scorecard-requests` items. `scorecards` holds counts only, never a rating or a recommendation (§7.7). An anonymized candidate's card shows `anonymized: true` and null PII.
- **The application response** adds `history: [ { id, from_stage_id, to_stage_id, moved_by, moved_at, bulk_move_id } ]`, newest first, and, from S2, `automation_runs: [ { id, transition_id, automation_id, type, status, outcome_code, completed_at } ]`.
- An application's job and candidate never change. There is no `DELETE`: an application leaves the process by moving to the `rejected` stage.
- `audit_logs`: `application.created` with `subject: { kind: "candidate", id }` and the application and job IDs.

### 7.4 Stage moves (CE, S1; automations S2)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/applications/{application_id}/move-stage` | `applications.manage` | `{ from_stage_id, to_stage_id }` | `200` application | `409 stage-conflict`, `409 pipeline-conflict` (archived target), `422` (target of another job; `from_stage_id = to_stage_id`) |
| `POST …/jobs/{job_id}/applications/move-stage` | `applications.manage` | `{ to_stage_id, items: [ { application_id, from_stage_id } ] }`, 1 to 100 items | `200 { bulk_move_id, items }` | the same, plus `422` (an application of another job, a duplicate item) |

- **One transaction (the epic's core rule).** A move locks the candidate, then the application, then the target stage `FOR SHARE` (ADR 0008 §3), checks under those locks that `current_stage_id` equals `from_stage_id` and that the target stage belongs to the job and is not archived, sets `current_stage_id` and `stage_entered_at`, appends one `stage_transitions` row, updates the candidate's activity (§4), writes one `stage_automation_runs` row per email of the target stage's automations (§5.4), and enqueues the Underway job `pipeline.stage_entry` for the transition with `enqueue_using` on the same transaction (A2). It commits all of these or none: a move that fails or rolls back leaves no transition, no run, and no queued job, and a committed move always has its job queued.
- **A held application's moves enqueue nothing.** A move or a bulk move of an application whose `automations_held` is true writes the stage change, the transition, the activity update, and the audit row like any move, and **writes no automation run and queues no `pipeline.stage_entry` job, whatever the target stage's automations** (a candidate email or a team notification). The flag stays as it is: only the release clears it, and the release sends at most the first stage's automations, only while the creation transition is still the latest (§7.3). So an address nobody has proven gets no mail from a move, and an application moved while held never receives the automations of the stages it entered while held. A move after the release behaves like any move. In a bulk move, the held items get no runs and the other items get theirs, in the same transaction. The career site spec (ATS-005, §7.6 of `docs/specs/career-site-and-fast-apply.md`, pull request #68) relies on this rule for its unconfirmed applications.
- **Optimistic concurrency.** `from_stage_id` is the stage the client saw. If another person moved the application first, the move gets `409 stage-conflict` with the application's `current_stage_id`, and nothing changes. Of two concurrent moves of one application from the same stage, exactly one succeeds (test).
- **Bulk moves are all or nothing.** Every item must belong to the job in the path. The server locks the candidates and then the applications in ascending ID order (A3), checks every `from_stage_id`, and either moves them all, with one `bulk_move_id`, or moves none and answers `409 stage-conflict` listing every stale item with its `current_stage_id`. Items already in `to_stage_id` are stale like any other. The target stage is locked `FOR SHARE` after the applications.
- Moves are allowed in every job status, so a team can still reject the remaining candidates of a `filled` or `closed` job. A move to an archived stage gets `409 pipeline-conflict`. **A move and an archive of its target stage never both commit:** the archive locks the stage `FOR UPDATE` before it checks for applications, so it either waits for the move and then refuses with `409 pipeline-conflict` (the stage holds an application), or commits first, and the move, which reads the stage under its own lock, gets `409 pipeline-conflict`.
- `audit_logs`: `application.stage_moved` per application, with `subject: { kind: "candidate", id }` and the application, job, stage, and bulk move IDs.

### 7.5 Stage-entry automations (CE, S2)

An `Automation` is one of:

| `type` | Members | Effect |
| :--- | :--- | :--- |
| `send_candidate_email` | `id`, `subject` (1 to 200 characters), `body` (1 to 5,000 characters, plain text) | One email to the candidate's address. |
| `notify_users` | `id`, `user_ids` (1 to 20), `message` (optional, at most 1,000 characters) | One email per listed user who can read the application and its candidate's PII, naming the candidate, the job, and the stage, with a link to the application in the app. One run per recipient (§5.4). |

- `id` is a UUID the server assigns when it is missing. A stage has 0 to 5 automations. Unknown types and members get `422 validation-failed`.
- **Placeholders.** `subject` and `body` may use `{{candidate_name}}`, `{{job_title}}`, and `{{company_name}}` (the unit's `branding_config.display_name`, else the organization's name, as on public job pages). Any other `{{…}}` gets `422` (`automation.unknown_placeholder`). Values are inserted as plain text; the email is `text/plain` through the shared `EmailSender` (shared core §5.7), whose types refuse header injection.
- **`notify_users` recipients** must, when the stage is saved, be active users of the organization who hold both `applications.read` and `candidates.pii.read` in the job's unit (`422 automation.recipient_without_access` otherwise). The internal email names the candidate and no masker runs on a rendered email, so a role that sees candidates masked (`client_reviewer`, §8) is never a recipient. The worker checks both permissions again at send time and skips a recipient who lost either (`no_recipient`). The internal email is in `en-US` (P7).
- **The worker job `pipeline.stage_entry`.** Payload `{ organization_id, transition_id }`: IDs only, no PII. It gets its `TenantScope` from an `ats-core` function that mints it for the organization in the payload (as the retention sweeper does, ADR 0004 §7), and on each attempt goes through **every** deliverable run of the transition (§5.4), one by one (ADR 0008 §2). Each run is delivered in three steps: **guard and claim, send, write the result.**
  1. **Guard and claim** (one guarded transaction). Lock the candidate row `FOR SHARE`, then the run row `FOR UPDATE SKIP LOCKED`. Return if the run is not deliverable. Check `anonymized_at` and decide a skip under those locks (below), and read what the send needs. Then claim the run and count the attempt in one statement: when `attempts` is already 5, end the run `failed` with `send_failed` and send nothing; otherwise set `status = 'sending'`, `attempts = attempts + 1`, a new `claim_token`, and `claimed_until` to the database clock plus the claim length, and commit. The claim length exceeds the send deadline by a margin that S2 sets and a test pins.
  2. **Send**, after that commit and never under a lock, with the run's `id` as the email's idempotency key. Before the call, the delivery measures the time since its commit on a monotonic clock and sends nothing when that time plus the send deadline would pass the claim's end; it leaves the run `sending`, and a later delivery takes it when the claim expires.
  3. **Write the result**, fenced on the claim: `WHERE id = … AND status = 'sending' AND claim_token = …`. After a successful send, the delivery first inserts the `automation.email_sent` audit row (below) in its own guarded transaction, retrying that insert alone while the claim has time left when it hits a lock timeout, and then updates the run in a second guarded transaction; a failure of the run update never stops the audit row. A success sets `sent`. A failure puts the run back to `pending`, or ends it `failed` with `send_failed` when `attempts` is 5. A write that matches no row (another delivery took over, or erasure skipped the run) changes nothing about the run and is not an error.
  - **The claim stops a second delivery.** A delivery that finds the run `sending` with a live claim leaves it alone and counts it as unfinished, as it does a run that `SKIP LOCKED` skipped. So two deliveries of one transition, whatever started them (a retried task, a task from the sweep), send one email.
  - **skipped `stage_left`** when the transition is no longer the application's latest (the person moved it on before the job ran, for example an accidental move undone at once);
  - **skipped `candidate_erased`** or **`no_email`** for a candidate email that cannot be sent; **skipped `no_recipient`** when the run's recipient can no longer read the application or no longer holds `candidates.pii.read`.
  - **Retries.** An attempt is counted at the claim, so a send that crashes, times out, or whose result write fails still uses one of the 5, and no run sends more than 5 times. A failing run never stops the worker from trying the transition's other runs: the job reports a retryable failure once, at the end, when any run is still deliverable or was left unfinished, and Underway retries it with exponential backoff. A run that is `sent`, `skipped`, or `failed` is never sent again.
  - **Lost jobs.** A sweep, scoped to one organization at a time like the retention sweeper, enqueues the job again for a transition that has a deliverable run (`pending`, or `sending` with an expired claim) older than 15 minutes and no live `pipeline.stage_entry` task (ADR 0008 §2). Two overlapping sweeps may enqueue two tasks; the claim makes the second a no-op.
  - **Erasure.** The worker's candidate lock orders each claim against erasure (§4). Erasure marks the candidate's `pending` and `sending` runs `skipped` with `candidate_erased`, so a delivery that starts after it sends nothing. **The window that remains is the send itself:** a run claimed before erasure committed can still reach the provider, up to the send deadline, because no lock is held across a send and an email handed to the provider cannot be recalled. This epic does not promise more. Its result write then matches no row, and the send is still recorded in `audit_logs` (below). **Erasure also writes evidence:** in the transaction in which it marks a `sending` run `skipped`, it writes `automation.email_sent` with the outcome `possibly_sent_after_erasure` (IDs only), because the claim shows a send may be in flight and the delivery's own row could be lost to a lock timeout or a crash. A delivery that then completes adds its `sent_after_erasure` row; `audit_logs` is append-only, so the evidence is never lost, with one row too many at worst (ADR 0008 §3).
  - **Delivery guarantee.** At least once per run, and at most 5 sends per run. Two live deliveries send one email. An email can repeat only when a claim expires without its result written (a crash, or a delivery that stalls past the claim's margin after its pre-send check); each repeat uses one of the 5 attempts, and the run's `id` as idempotency key lets a provider that honours it (Resend) drop the repeat. With SMTP, a repeat reaches the recipient. S2 states this in `docs/deployment`.
- Edits to a stage's automations change future moves only; a queued run uses its `automation_json`.
- `audit_logs`: `automation.email_sent` after **every** successful send, candidate email or team notification, written by step 3 before its fenced run update, so even when that update matches no row or fails (subject: the candidate; details: the run, transition, and automation IDs and the outcome `sent`, `sent_after_erasure` (erasure skipped the run during the send), `sent_superseded` (another delivery owns the run), or `possibly_sent_after_erasure` (written by erasure, not by step 3, when it skips a `sending` run)), never the subject, body, or recipient address. So the evidence that an email left is never lost.

### 7.6 Scorecard templates and panels (CE, S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/jobs/{job_id}/stages/{stage_id}/scorecard-template` | `jobs.read` | — | `200` template | `404` (none) |
| `PUT …/jobs/{job_id}/stages/{stage_id}/scorecard-template` | `jobs.manage` | `{ attributes }` | `200` template | `409 job-state-conflict` (job `closed` or `filled`), `422` |
| `PUT …/applications/{application_id}/stages/{stage_id}/panel` | `applications.manage` | `{ user_ids }` (0 to 10) | `200 { panel }` | `409 pipeline-conflict` (stage has no template), `410 candidate-anonymized`, `422` |

- **Setting a panel** adds a `requested` row for each new user and removes the `requested` rows of users no longer listed; a `submitted` row always stays, listed or not. Each listed user must be an active user who holds `interviews.feedback.write` in the job's unit (`422 panel.user_without_access` otherwise). The stage may be any stage of the application's job, including one it has left (late feedback is normal).
- **No reading before joining.** A user who holds `scorecards.read_all` in the unit can read a stage's submitted scorecards while not on its panel, so such a user can be added to the panel of an application and stage only while that stage has no submitted scorecard for that application (`409 pipeline-conflict`, `panel.already_readable`). Without this rule, a hiring manager could read the panel's scorecards, join the panel, and submit an anchored evaluation.
- **Panel changes and submissions serialize on the candidate.** A panel change locks the candidate `FOR UPDATE`, checks `anonymized_at` (`410`), locks the application `FOR SHARE`, and then checks `panel.already_readable` and writes the rows, all under those locks; a submission takes the same candidate lock first (§7.7, ADR 0008 §3). So a submission can never commit between a panel change's `panel.already_readable` check and its insert.
- **API keys never read or write scorecard content.** A key is on no panel and never acts as its creator (multi-tenant spec §7.3), so the blind rule has no value for it. The reading and submitting functions take a `StaffPrincipal`, a type of `ats-core` with private fields and no public constructor. Three credential checks of `ats-core` mint one, and each ends in a cookie session: the session lookup (`auth::sessions::authenticate`), sign-in (`auth::sign_in`), and invitation acceptance (`auth::invitations`). Each creates an `Option<StaffPrincipal>` (`Some` for a cookie session) in the same function that creates the `SessionPrincipal`, through a constructor visible only inside `ats_core::auth` (`pub(in crate::auth)`), and hands both to the authenticated context (`AuthContext`) in `ats-api`, which exposes the option as `AuthContext::staff_principal()`. `AuthContext::for_session` builds nothing: it stores the pair it is given. S3 also makes the fields of `SessionPrincipal` private, with read-only getters, so no handler can forge one with a struct update. These three checks are the minting functions by design; the guard is a public-API test that lists them (S3 criterion 3), not a claim that no other function could ever return one. The authenticated context of an API key holds `None` and no session principal with its creator's identity (ADR 0008 §4). The scorecard submission (§7.7) and `GET …/applications/{application_id}/scorecards` answer `403` to an API-key principal, whatever role the key holds; the template and panel operations above keep their permissions, because they carry no submitted content. `scorecards.read_all` is a user permission only (§7.1).
- `panel` is `[ { user: { id, name }, status, requested_at, submitted_at } ]`.
- Template edits change future submissions only; each submission keeps its `template_snapshot`.
- `audit_logs`: `scorecard.panel_changed` with the user IDs added and removed.

### 7.7 Blind scorecards (CE, S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/applications/{application_id}/scorecards` | see below | — | `200 ApplicationScorecards` | `404` |
| `POST …/applications/{application_id}/stages/{stage_id}/scorecard` | `interviews.feedback.write`, and a `requested` row for the caller | `{ ratings, recommendation, notes? }` | `201 ApplicationScorecards` for that stage | `403 not-a-panelist`, `403` (API key, §7.6), `409 scorecard-already-submitted`, `410 candidate-anonymized`, `422` |
| `GET …/scorecard-requests` | `interviews.feedback.write` | `?status=requested\|submitted&cursor&limit` | `200 { items }`: the caller's own panel rows, with candidate `{ id, full_name }`, job `{ id, title }`, and stage | |

- **Who may call `GET …/scorecards`.** A user who holds `scorecards.read_all` in the unit, or a user who is on a panel of that application. A user who holds `applications.read` but neither (`client_reviewer`, §8) gets `403`. Anyone else, including an interviewer of the unit who is on no panel of it, gets `404`. An API-key principal gets `403` on this operation and on the submission, whatever role the key holds (§7.6); a key never sees the view of a staff member with no panel. Scorecard statuses and counts on the board stay open to keys, because they carry no content.
- **`ApplicationScorecards`** = `{ application_id, candidate: { id, full_name }, job: { id, title }, stages: [ { stage_id, template, panel, locked, submissions } ] }`, one entry per stage that has a template or a panel row.
- **The blind rule.** For each (application, stage) and each reader, `submissions` holds the full submitted rows the reader may see, and `locked` says whether the rule withheld any:
  1. a reader on that stage's panel whose own row is `requested` sees no submission's content, not even a count of recommendations; `locked` is `true`;
  2. a reader on that stage's panel who has submitted sees every submitted row of that stage, their own included;
  3. a reader not on that stage's panel sees every submitted row of that stage if they hold `scorecards.read_all`, and none otherwise.
  Every reader allowed to call the operation sees `panel` (names and statuses, never content). Rule 1 overrides `scorecards.read_all`: an admin or a hiring manager on a panel is locked like any interviewer until they submit.
- **Enforced in `ats-core`, not in the page.** One function, `scorecards::visible_for(tx, principal, application_id) -> Vec<VisibleSubmission>`, is the only path from scorecard content (ratings, recommendation, notes) to any response or export. In the transaction that reads the rows, it first locks the candidate `FOR SHARE` (§4), then reads the principal's `scorecards.read_all` and the application's panel rows and builds the viewer itself; no caller can choose a viewer (ADR 0008 §4). The board, the application, both candidate exports (§7.8), and every later read of scorecards go through the visibility module; counts and statuses come from a repository that reads no content column.
- **Source test.** A test scans every file under `crates/` (any extension, `target/` excepted) and every migration, matching names without regard to case and after joining the string literals of a `concat!`. It reads source text: `ats-core` uses runtime queries and has no `.sqlx` cache. It fails on: a reference to a scorecard content table (`scorecard_submissions` and the table of its rating rows, if S3's migration adds one) outside the visibility module and the status repository; in the status repository, a content column, `*`, or a whole-row form (`row_to_json`, `to_jsonb`, `t.*`) on those tables; a column list for them built with `format!` or concatenation; a view, materialized view, rule, function, or trigger over them in any migration other than the one that creates them, unless on a short reviewed list; and a `RENAME` of those tables or their columns. A fixture per rule proves that the test fails (ADR 0008 §4).
- **Route coverage.** A test walks the OpenAPI document, following `$ref`s, and fails when an operation that can return `VisibleSubmission` or `ExportedSubmission` (§7.8) is not on its list. The list is exactly: `GET …/applications/{application_id}/scorecards`, `POST …/applications/{application_id}/stages/{stage_id}/scorecard`, the staff candidate export, and the candidate's portal export (§7.8). Every operation whose response is not `application/json` (a file export) must be on that list or on a reviewed list of operations free of scorecard content. Because the exports assemble their document from provider sections whose schema does not bound what a provider writes, the exports are also checked on their serialized output (§7.8).
- **Instant unlock.** A successful submission answers with that stage's `ApplicationScorecards` for the submitter, computed in the same transaction after the insert, so the peers' scorecards appear without another request.
- **Submission** locks the candidate `FOR UPDATE` and checks `anonymized_at` (`410`), locks the application `FOR SHARE` and the caller's own row `FOR UPDATE`, checks that it is `requested`, then validates `ratings` against the template at that moment (one entry per attribute, no unknown attribute), stores the snapshot, sets `submitted_at`, updates the candidate's activity (§4), and writes `audit_logs` `scorecard.submitted` with IDs only. Two concurrent submissions by the same panelist give one `201` and one `409` (test).

### 7.8 Candidate data (CE, S1 and S3)

- **Providers.** S1 registers a `CandidateDataProvider` (consent and privacy spec §7.6, ADR 0004 §7) claiming `applications`, `stage_transitions`, and, from S2, `stage_automation_runs`; S3 adds `scorecard_submissions`. The schema test of unclaimed `candidate_id` tables passes.
- **Export.** An `applications` section: for each application, the job title, the stage history with stage labels and times, and, from S3, a `scorecards` section. **The export carries its audience** (ADR 0008 §4): S3 changes `CandidateDataProvider::export` and `registry::export` (ADR 0004 §7) to take an `ExportAudience`, either the candidate's portal principal (built only by the portal export route) or the staff principal (built only by the staff export route). Every other provider takes it and ignores it. The scorecard provider hands it to the visibility module, which builds the viewer from it:
  - **the candidate's own export** (the candidate portal, consent and privacy spec §7.5) contains every submitted scorecard as `ExportedSubmission`: stage, `submitted_at`, ratings, recommendation, and notes, and **no interviewer ID or name** (P5). It is a separate type from `VisibleSubmission`, built only inside the visibility module, and only this audience reaches it;
  - **the staff export** (`privacy.manage`, consent and privacy spec §7.5) applies the caller's own blind rule (§7.7) and contains `VisibleSubmission` items only for the stages the caller may read. For each stage it leaves out because the caller's own panel row is `requested`, it lists `{ stage_id, reason: "blind_review_pending" }`, so a privacy officer on a panel sees that the export is incomplete before handing it to a candidate. It never answers `409` for it. A caller without `scorecards.read_all` and on no panel of a stage gets none of that stage's content.
- **Serialized check.** A seeded submission carries a marker string in its notes; the marker is absent from the serialized staff export of an admin who is on that stage's panel and has not submitted, and present, with no interviewer ID, in the serialized portal export of the candidate.
- **Erasure.** Applications, transitions, and automation runs keep their rows (they hold no PII, and funnel counts depend on them, consent and privacy spec §5.8). Scorecard submissions keep their row, `status`, ratings, and recommendation, and lose `notes` and every rating `note`. Requested rows of an anonymized candidate are deleted. Erasure marks the candidate's `pending` and `sending` automation runs `skipped` with `candidate_erased` (§7.5). Erasure holds the candidate lock (§4) while it does this, so a submission, a panel change, or a worker claim in flight either commits first and is erased, or sees the candidate anonymized and writes or claims nothing. The one window left is a send already in progress (§7.5).

### 7.9 Board at volume (CE, S1 and S8; Board requirement R1)

The board stays fast for a job with more than 100,000 applications. This section is the product contract of the read path; ADR 0008's read-path section (A7, §11.2) records the mechanics. The budgets are the Board's starting numbers: the CTO may propose other numbers with a measurement on the reference dataset, not without one.

**Reference dataset.** The S8 harness seeds it from a fixed seed, so every run is the same:

- one organization and one business unit; one job (the **large job**) with the six default stages and **120,000 applications**: 100,000 in `screening` and 20,000 spread evenly over `applied`, `interview`, `offer`, `hired`, and `rejected` (4,000 each);
- **50 other jobs** in the same unit with **1,000 applications** each, spread over their stages;
- ties on purpose: one application in ten shares its `stage_entered_at` with at least 99 others, as a bulk move leaves them;
- **panel rows on 10% of the cards**, half `requested` and half `submitted`;
- one candidate per application, with generated names that include accented letters and generated emails; no real person's data.

**Load profile.** 50 concurrent sessions, each a closed loop with no think time and no `sleep`, choosing operations from the seeded random generator: 90% reads (board loads and column pages at random depths, in equal parts; one read in ten on one of the 50 other jobs) and 10% moves (single moves, one in ten of them a bulk move of 100). Each session moves only the applications of its own partition (application ID modulo 50), so no two sessions race on one card. The run executes a fixed number of operations, not a fixed time. **Zero errors:** every response is the expected `2xx`; any other status, a timeout, or a connection error fails the run.

**Server-side p95 budgets** on that dataset and load, measured as the time the API spends from receiving the request to writing the last byte of its response (recorded by the API with the route template and status only, never a path value or PII), per operation:

| Operation | p95 |
| :--- | :--- |
| Board load: `GET …/jobs/{job_id}/pipeline`, the first page of every stage with counts | 150 ms |
| A column page at any depth: `GET …/jobs/{job_id}/applications?stage_id&cursor` | 50 ms |
| A single move | 75 ms |
| A bulk move of 100 | 500 ms |
| A searched or filtered column page (§7.11, S7) | 200 ms |
| A searched or filtered board load (§7.11, S7) | 300 ms |
| A live event, from the move's response to its receipt by every other subscriber of the job (§7.10, S6) | 1 s |

**Read-path rules (S1).**

1. **Keyset cursor.** A column is ordered by `(stage_entered_at, id)`, oldest first. `id` breaks ties, because a bulk move gives up to 100 applications one timestamp. `next_cursor` is an opaque string that carries the last row's `(stage_entered_at, id)`, the stage, and, from S7, a digest of the search and filter parameters; the next page reads the rows after that pair. **No read of this epic uses `OFFSET`.** A cursor used with another stage or other parameters gets `422 validation-failed` (`cursor.invalid`). A page holds at most 100 cards.
2. **One index serves the column.** `applications (current_stage_id, stage_entered_at, id)` serves the column page, the per-stage count, and the archive check. A column page is a range read of that index that stops after `limit + 1` rows, whatever its depth. The ADR may add `INCLUDE` columns.
3. **The board read is one statement.** `GET …/pipeline` reads the stages, the first page of every stage, and every stage's count in one SQL statement (one lateral page per stage), never one query per stage. The cards' scorecard counts come from one more statement of the scorecard status repository for every card of the response at once (`application_id = ANY(…)`), never one query per card; that read stays inside the status repository because the source test of §7.7 keeps the scorecard tables there. So a board load runs two statements and a column page two, besides the authorization reads every request makes, whatever the number of stages or cards.
4. **Counts at read time, no counter row.** `application_count` is a count per stage at read time, served by the index of rule 2. No counter sits on a stage or job row: every move of the job would update it and so serialize behind it. If the volume run shows the count above its budget, the ADR may replace it, with that measurement, by a store that every move appends to and the read sums, never by one row that every move updates.
5. **Archive checks existence.** Archiving a stage asks whether any application is in it (`EXISTS`), never how many (§7.2).
6. **A move writes a constant number of rows.** A single move writes the application row, one transition, the candidate's activity, one audit row, the runs of the target stage's automations (at most 5 automations and 100 runs, §7.5), and one queued job: nothing that grows with the number of applications in the job or the stage, no renumbering and no counter. A bulk move of n writes n times that.

**Tests in the pull request gate (deterministic only).**

- **Query plans.** On a seeded dataset of 20,000 applications in one stage plus other jobs, after `ANALYZE`, the `EXPLAIN (FORMAT JSON)` plans of the column page at the first page and at a deep cursor, the board read, the count, and the archive check use the index of rule 2 on `applications` (an index scan or an index-only scan), with no sequential scan and no sort of `applications` rows. S7 adds its searched and filtered reads to these plans.
- **Ties.** After a bulk move of 100 applications (one `stage_entered_at`), paging the column with a limit of 7 returns every application exactly once, in order. A proptest over arbitrary timestamps with ties and arbitrary page sizes asserts the same.
- **Constant statements.** A statement counter shows that the board read and a column page run the statements of rule 3 for 1 card and for 100 cards, and for 1 stage and for 20.
- **No `OFFSET`.** A source test over the pipeline repository fails on `OFFSET`.

**The volume run (S8).** It is its own GitHub Actions workflow, run on a schedule (nightly) and on demand (`workflow_dispatch`), never in the pull request gate and never an `#[ignore]` test. It starts PostgreSQL 17 and the API as CI does, seeds the reference dataset, runs the load profile, compares every p95 with its budget, and fails on a missed budget or on any error. It uploads a report per operation (count, p50, p95, p99, errors) and names the runner type it measured on. The seed and the load generator are in-repo Rust or a permissively licensed tool; `deny.toml` applies to every new crate. **A green volume run on the release commit is a release criterion**, written in the repository's release documentation by S8. S6 and S7 add their scenarios (live latency; searched and filtered reads) to it. The CTO decides whether the harness lives in this epic or as shared infrastructure for later epics (§11.2, A7); until then it is ATS-004 S8.

### 7.10 Live board (CE, S6; Board requirement R2)

Everyone who looks at the same job's board sees the others' changes as on a shared Kanban board. ADR 0009 "Live pipeline events" (A6, §11.2) decides the transport (server-sent events or WebSocket), how a committed change reaches every API instance (PostgreSQL `NOTIFY` in the writing transaction, or an outbox table), the listener connection and the connection pooler rule, catch-up, limits and back-pressure, and what a reverse proxy must allow. This section states what that design must deliver.

- **What produces an event.** A committed application creation (staff intake, the ATS-005 public intake through the same function), a single move, a bulk move (one event for its items), a stage created, renamed, reordered, or archived, a change to a stage's automations or scorecard template, a panel change, and a scorecard submission. **Within 1 second at p95** (§7.9) the change appears on every other open board of that job, without a reload.
- **The subscription** (`…/jobs/{job_id}/pipeline/events`; its exact form is ADR 0009's) is authorized like `GET …/jobs/{job_id}/pipeline`: `applications.read` in the job's unit, `404` for a job of another organization or of a unit the caller cannot read, `403` inside the caller's organization without the permission.
- **Events carry IDs only (privacy invariant).** An event is `{ id, job_id, kind, application_ids, stage_ids }`, `kind` one of `application_created`, `applications_moved`, `stages_changed`, `panel_changed`, `scorecard_submitted`, `resync`; its fields are UUIDs and that closed set only. It never carries a name, an email, any other candidate field, a stage name, an automation's text, a rating, a recommendation, a note, or who made the change. **The client never renders an event:** it refetches the board queries the event touches through the normal API, so `PiiMasker` and the blind rule (§7.7) decide what each viewer sees, exactly as on a reload.
- **Only committed changes.** The event is written by the transaction of the change (ADR 0009), so a change that rolls back produces no event and a committed change always produces one.
- **Authorization lasts.** The stream re-checks the subscriber's session or key, membership, and `applications.read` at least every 30 seconds, and ends **within 30 seconds** of a sign-out, a session expiry or revocation, a key revocation, a membership removal, or a role change that removes the permission. A stream never extends the session's idle timeout: a board left open with no user activity ends like any idle page, and the client's next request answers `401`.
- **Never silently stale.** After any disconnect the client reconnects and refetches every board query it shows, unless the server confirms gap-free catch-up from the client's last event `id` (ADR 0009 decides whether and how long it offers that). A slow consumer that passes its buffer bound gets `resync` or its stream closed, and then refetches; an event is never dropped without one of the two.
- **More than one API instance, no new service.** Events reach subscribers on every API instance through PostgreSQL alone.
- **Conflicts are unchanged.** A move from a stale board still gets `409 stage-conflict` (§7.4); live events make conflicts rarer and never replace the check.
- **Search and filter.** While a search or a filter is active (§7.11), an event makes the client refetch what it shows with the same parameters, so a card that no longer matches leaves and one that now matches appears.
- **Limits** (streams per user and per instance, buffer bound, heartbeat) are ADR 0009's; S6 writes them and the reverse proxy settings in `docs/deployment`.
- Presence (who is viewing or dragging) is out of scope (§3).

### 7.11 Search and filter (CE, S7; Board requirement R3)

A recruiter finds a candidate, or narrows a column, on a board with 100,000 cards. The same parameters apply to the board read (`GET …/jobs/{job_id}/pipeline`, every column) and to the column page (`GET …/jobs/{job_id}/applications?stage_id`, one column), and they combine with each other:

| Parameter | Values | Meaning |
| :--- | :--- | :--- |
| `q` | 2 to 100 characters after trimming | A partial match on the candidate's name or email, case-insensitive and accent-insensitive (`jose` finds `José`, `JOSÉ` finds `jose`), over the fields the viewer may search (below). |
| `entered_after`, `entered_before` | RFC 3339 timestamps | Time in the current stage: `stage_entered_at` at or after, and before. `entered_after` later than `entered_before` gets `422`. |
| `scorecards` | `pending`, `complete`, `none` | `pending`: at least one panel row of the application is `requested`. `complete`: at least one panel row, and every row `submitted`. `none`: no panel row. Statuses only, never content (§7.7). |

- **No other filter in v1.** The Board allowed at most two more filters on data that exists; this spec proposes none, so S7 stays inside its budget. Other filters are in §12.
- **Counts follow the filter.** With any parameter, each stage of the board response carries `matching_count` next to `application_count` (the unfiltered total); without one, the two are equal. The board shows both ("12 of 100,000").
- **Paging under a filter.** The keyset cursor of §7.9 binds the parameters; paging a searched or filtered column returns every match exactly once, and a cursor reused with other parameters gets `422` (`cursor.invalid`).
- **Search is never an oracle (privacy invariant).** `q` matches only the fields the viewer sees unmasked in the job's unit. S7 adds a value-free question to `PiiMasker` ("does this viewer see this field in this unit?"), implemented in both editions, and the search leaves out every field the viewer sees masked or shortened (a `client_reviewer` sees `FullName` shortened, so it counts as masked). When no field is searchable for the viewer, `q` gets `422 validation-failed` (`search.not_available`) whatever its value, so the answer never depends on a hidden value, and the board hides the search field; the filters stay. Erased values of an anonymized candidate never match. So no response, count, or cursor tells a viewer that a value they cannot see matched.
- **Index.** ADR 0008's read-path section (A7) decides it, for example trigram matching (`pg_trgm`) over an accent-folded form (`unaccent`), both contrib extensions of a stock PostgreSQL 17. Any copy of a candidate field it adds outside `candidates` is claimed by the candidate data provider and cleared by erasure. The searched and filtered reads are in the query-plan tests of §7.9 and in the volume run.
- **Budgets** (§7.9): a searched or filtered column page 200 ms at p95, a searched or filtered board load 300 ms.
- **Live board** (§7.10): an event refetches with the active parameters.

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Pipelines, applications, moves, automations, scorecards, and every page of this epic | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/` |

No requirement needs the Enterprise Edition. `client_reviewer` (EE) gets `applications.read` and sees the board with candidate fields masked by the Enterprise `PiiMasker` (multi-tenant spec §9); it holds neither `scorecards.read_all` nor `interviews.feedback.write`, so it gets `403` on `GET …/scorecards` and cannot be put on a panel; it lacks `candidates.pii.read`, so it is never a `notify_users` recipient (§7.5). Every candidate field it reads in this epic's responses is masked (§7.3), and it cannot search by a field it sees masked (§7.11). The `PiiMasker` question S7 adds has an implementation in both editions. The edition parity transcript gains an application created and moved (S1).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → (S2, S3, S4) → S8 after S1 and S3 → S5 after S2, S3, and S4 → (S6, S7) after S1, S3, S4, and S8**. Backend engineers take S1, S2, S3, and S8; the frontend engineer takes S4 as soon as S1 is merged and S5 after S2, S3, and S4. S6 and S7 each cut through the API and the page. S6 and S7 hold none of S1 to S5.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1 Pipeline stages, applications, and transactional moves (the API contract) | ATS-003 S3 (open jobs, `accepts_applications`); ATS-001 S8a1 (the guarded `TenantTx` of ADR 0007 §1) | ADR 0008 on `main` (A1, A3, A5), with its read-path section (A7) |
| S2 Stage-entry automations | S1 | ADR 0008 on `main` (A2) |
| S3 Blind scorecards | S1 | ADR 0008 on `main` (A3, A4) |
| S4 Kanban board and stage settings | S1 | — |
| S5 Scorecard drawer, scorecard list, and automation results | S2, S3, S4 | — |
| S6 Live board | S1, S3 (panel and submission events), S4, S8 (latency scenario) | ADR 0009 on `main` (A6) |
| S7 Board search and filter | S1, S3 (the scorecard filter), S4, S8 (searched scenarios) | ADR 0008's read-path section on `main` (A7) |
| S8 Board volume harness | S1, S3 (panel rows in the dataset) | ADR 0008's read-path section on `main` (A7) |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-002 S7, S8, S10 and ATS-003 S2b, S3, S4, S6, S7 |
| :--- | :--- |
| S1 | Tables: `jobs` (stage rows added on create; S1 changes the ATS-003 create path), `candidates` (activity update), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`, ATS-003 S3 adds `jobs.approve`), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the provider list (`crates/ats-core/src/privacy/registry.rs`, ATS-002 S7), the job create path in `crates/ats-core/src/jobs/`, the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`, `tenant_isolation.rs`), the route coverage test (`auth_coverage.rs`), the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Files: `crates/ats-workers/src/lib.rs` (ATS-002 S7 adds the sweeper jobs there), the `AuditEvent` enum, the provider list, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, `docs/deployment/`, a new file in `migrations/`. |
| S3 | Files: the role matrix and its snapshot, the `AuditEvent` enum, the provider list and the `CandidateDataProvider` trait with every existing provider (`crates/ats-core/src/privacy/`, the `ExportAudience` argument), the portal and staff export routes, the cross-tenant proptest harness, the route coverage test, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S4 | Files: `frontend/package.json` and `frontend/pnpm-lock.yaml` (adds `@dnd-kit`), the router tree (`frontend/src/routes/_app/jobs/`, `pipeline.tsx`; ATS-003 S6 and S7 change `jobs/$jobId.tsx`), `frontend/src/locales/en-US.json` and `pt-BR.json`, the candidate page (`frontend/src/routes/_app/candidates/$candidateId.tsx`, ATS-002 S8). |
| S5 | Files: `frontend/src/routes/_app/interviews.tsx`, the locale bundles, the S4 board and drawer. |
| S6 | Files: the API router and startup in `crates/ats-api/` (the stream route and its listener), the write paths of S1 and S3 in `crates/ats-core/src/pipeline/` and `scorecards/` (an event per change), the route coverage test, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, the S4 board, the locale bundles, `docs/deployment/`, the volume run, and a new file in `migrations/` if ADR 0009 chooses an outbox. |
| S7 | Files: the `PiiMasker` trait (`crates/ats-core/`) and its Enterprise implementation (`crates/ats-ee/`), the pipeline repository, a new file in `migrations/` (the search index and its contrib extensions), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, the S4 board, the locale bundles, the volume run. |
| S8 | Files: a new workflow in `.github/workflows/` (a `CODEOWNERS` path), the workspace `Cargo.toml` and `Cargo.lock` if the harness is a new crate, `deny.toml` only if the CTO accepts a new license, and the release documentation. |

### S1. Pipeline stages, applications, and transactional moves (backend; full gate)

Depends on: ATS-003 S3 (`open` jobs and `jobs::accepts_applications`, §11.4) and ATS-001 S8a1 (the guarded `TenantTx` constructor and `DbError::LockTimeout` of ADR 0007 §1, §11.4); S1 uses that constructor and adds no copy of it. Waits for: ADR 0008 on `main` (A1, A3, A5, and the read-path section A7 for criterion 14). Its pull request carries no spec change; this spec's PR added the `FEATURE_MAP.md` rows and the `GLOSSARY.md` entries.

1. Migration adds `pipeline_stages`, `applications`, and `stage_transitions` (§5.1 to §5.3) with forced row-level security, the `tenant_isolation` policy, the composite foreign keys of §5.2 and §5.3 bound to one job (test: a transition that names another job's stage or application is refused by the database), `CHECK` constraints on every closed set, and the append-only triggers and revoked privileges on `stage_transitions`; the schema test passes. It adds the six default stages to every existing job with one `INSERT … SELECT`, after `SELECT set_config('talvoro.system_access', 'on', true)` so the backfill sees `jobs` under forced row-level security as the `NOBYPASSRLS` migration owner (A5). **Test:** jobs seeded in two organizations at the previous schema each have the six stages after the migration is applied as the non-bypass owner role, and the create path's constant matches the migration's output on that database.
2. Every job created from now on gets the six default stages in its creation transaction (test through `POST …/jobs`). **Held intake (§7.3, for ATS-005):** a held intake sets `automations_held` and writes the creation transition; a move of a held application leaves the flag set; the release clears it once, and a second release changes nothing; staff intake never sets it (tests at the `ats-core` level; the runs these produce, and the runs a held move does not produce, are tested in S2).
3. **Proptest, fractional indexing:** the properties of §6, over `key_between` and over a reference model of stage operations through the API's `ats-core` functions. **Collation (tests in SQL):** `information_schema.columns.collation_name` of `pipeline_stages.position` is `C`; the six default keys (`C`, `O`, `b`, `n`, `x`, `y`) and a set of generated keys ordered by `ORDER BY position` in SQL come out in the same order as in Rust, and the board shows `applied`, `screening`, `interview`, `offer`, `hired`, `rejected` in that order.
4. The stage operations of §7.2 with their rules: 1 to 20 active stages, one `hired`, one `rejected`, archiving refused while a stage holds applications, `hired` and `rejected` never reordered or archived, `409 job-state-conflict` on a `closed` or `filled` job; `entry_automations` validated per §7.5 (types, members, limits, placeholders, recipients) and stored.
5. The application operations of §7.3: the intake contract with `FOR SHARE` and `accepts_applications` (a job in each status other than `open` gets `409 job-state-conflict`; a test races a `close` against an application and gets one of the two orders, never an application on a closed job); `409 application-exists` with the existing ID; `410` for an anonymized candidate; `404` for a candidate of another unit; the board with counts, per-stage pages ordered by `(stage_entered_at, id)` and paged by the keyset cursor (a cursor of another stage gets `422 cursor.invalid`), and scorecard counts at zero; intake and the board answer `409 pipeline-not-ready` and write nothing for a job whose stages were removed in the test setup.
6. The move operations of §7.4: one transaction with the transition and the activity update; `409 stage-conflict` with `current_stage_id`; two concurrent moves of one application give one success and one `409` (test); a bulk move of 100 applications is all or nothing, and a bulk move with one stale item moves nothing and lists that item; two bulk moves over overlapping applications in opposite orders finish without a deadlock (test); **a move and an archive of its target stage race** (test, both orders forced with two connections): either the move commits and the archive answers `409 pipeline-conflict`, or the archive commits and the move answers `409 pipeline-conflict`, and no application is ever left in an archived stage.
7. **Rollback leaves nothing.** A test hook that fails a move after its writes leaves no transition, no change to the application, and no change to the candidate's `last_activity_at`.
8. `applications.read` and `applications.manage` join the role matrix per §7.1 (snapshot, `GET /v1/roles`, the multi-tenant spec table); an interviewer gets `403` on the board and every write; an organization-wide admin key and a recruiter's unit key can move; a unit key works only in its unit.
9. Creating and moving an application set the candidate's `last_activity_at` and recompute `retention_until` (test with the injectable clock).
10. The candidate data provider of §7.8 claims the new tables; the export has the `applications` section; erasure through the provider keeps every row (test calling the provider's `erase`).
11. `audit_logs` rows of §7.2 to §7.4 with IDs only (a canary test: a stage name and a candidate name never appear in `audit_logs`).
12. `client_reviewer` (EE) sees masked candidate fields in the cards, the application response, and `GET …/candidates/{candidate_id}/applications` (test over each response); the edition parity transcript gains an application created and moved.
13. **Proptest, zero cross-tenant access:** the harness covers the three new tables and every new operation, with foreign organization, unit, job, stage, application, and candidate IDs in the path and the body.
14. **The read path of §7.9 (rules 1 to 6)**, with the index of §5.2 in the migration and the deterministic gate tests of §7.9: the query plans on a seeded dataset of 20,000 applications, paging through equal timestamps (the bulk-move case and the proptest), the constant statement count for the board read and a column page, the archive check by existence, and the source test against `OFFSET`. A single move writes the constant set of rows of rule 6 (test: the rows written by a move into a stage of 1 application and of 1,000 are the same in kind and number).

### S2. Stage-entry automations (backend; full gate)

Depends on: S1. Waits for: ADR 0008 on `main` (A2).

1. Migration adds `stage_automation_runs` (§5.4) with the statuses `pending`, `sending`, `sent`, `skipped`, `failed`, the `claimed_until` and `claim_token` columns and their `CHECK`s, under forced row-level security; the provider of §7.8 claims it.
2. Every move and every application creation writes one `pending` run per email of the target stage's automations (one per `send_candidate_email`, one per recipient of each `notify_users`, §5.4), with its `automation_json`, and enqueues `pipeline.stage_entry` with `enqueue_using` in the same transaction (A2). **Atomicity (test):** a move committed has exactly one queued job for its transition; a move rolled back by the S1 test hook leaves no run and no queued job; a bulk move of 100 queues 100 jobs or none. **Held intake (§7.3):** a held intake writes no run and queues no job; the release writes the first stage's runs and queues one job, and a second release writes and queues nothing; a release after the application has left its first stage, or after the candidate was anonymized, writes and queues nothing (tests). **Held moves (§7.4):** a single move and a bulk move of a held application into a stage with a `send_candidate_email` and a `notify_users` automation write the transition and no run, queue no job, and, after the worker and the sweep have run, no email exists (the recording sender is empty); a bulk move of one held and one released application writes runs for the released one only; a release after such a move writes and queues nothing; a move after the release writes its runs as any move (tests).
3. The worker job of §7.5: `send_candidate_email` sends one email with the placeholders filled, to the candidate's address, through `EmailSender` (Mailpit integration test: subject and body as configured, `text/plain`, no header injection from a candidate name with a line break); `notify_users` sends one email per recipient who can still read the application.
4. Skips: a move undone before the job runs gives `skipped stage_left` and no email; an anonymized candidate gives `candidate_erased`; a candidate without an email gives `no_email`; a recipient who lost `applications.read` or `candidates.pii.read` gets `no_recipient` and the other recipients still get theirs (tests). Saving a `notify_users` automation with a recipient who lacks `candidates.pii.read` gets `422 automation.recipient_without_access` (test).
5. **Reliability (tests with a failing `RecordingEmailSender`):** a failure retries with backoff and succeeds on a later attempt with one email; 5 attempts end the run `failed send_failed`; running the job twice for the same transition sends nothing more; the idempotency key passed to `EmailSender` is the run's ID, and each email has its own key.
   - **Two recipients, the second fails:** a `notify_users` automation with two recipients and a sender that fails only for the second; after the retries, the first recipient received exactly one email and the second's run is `failed send_failed`.
   - **No starvation:** a transition with two automations whose first always fails; the second is sent on the first attempt, and the first ends `failed` after 5 attempts.
   - **Concurrent delivery:** two deliveries of the same transition run at once, with the first delivery's send held by the fake sender; the second finds a live claim and leaves the run alone; **exactly one email** is sent (the fake sender counts them).
   - **Attempt counted at the claim:** a sender that accepts every message while the result write fails every time gives at most 5 emails and then a `failed` run.
   - **Fencing:** a delivery whose claim expires before its send sends nothing; a later delivery claims the run with a new token, and the first delivery's late result write does not overwrite it.
   - **Lost job:** a job that ends before a pending run reaches 5 attempts leaves a run that the sweep re-enqueues after 15 minutes of the injectable clock; a `sending` run with an expired claim is re-enqueued the same way.
6. The application response carries `automation_runs` (§7.3); `audit_logs` gets `automation.email_sent` after every successful send, with IDs only and the outcome `sent`, `sent_after_erasure`, `sent_superseded`, or `possibly_sent_after_erasure` (canary test over the subject and body); the audit row is inserted before the run update, and a run update that fails after a successful send still leaves the row (test).
7. The worker job reads with the minted organization scope only: a job whose payload names another organization's transition finds nothing and sends nothing (test).
8. **Erasure race (tests with a canary):** erasure of the candidate runs while a delivery's guard transaction holds the candidate lock, and in the other order; erasure marks the candidate's `pending` and `sending` runs `skipped candidate_erased`, and no delivery that claims after erasure committed sends (the canary, the candidate's name and email, appears in no such email). A forced order claim, erasure, send, result write sends that one email and writes `automation.email_sent` with `sent_after_erasure`; the run stays `skipped`. Erasure of a candidate whose run is `sending` writes `automation.email_sent` with `possibly_sent_after_erasure` in its own transaction. With erasure held uncommitted while a delivery's result write runs, so that the write hits the lock timeout, `possibly_sent_after_erasure` exists after erasure commits and no email was sent without an audit row. The test does not claim to stop a send already in progress (§7.5).
9. `docs/deployment` states the delivery guarantee of §7.5.

### S3. Blind scorecards (backend; full gate)

Depends on: S1. Waits for: ADR 0008 on `main` (A3, A4).

1. Migration adds `scorecard_templates` and `scorecard_submissions` (§5.5, §5.6) under forced row-level security with their unique indexes and `CHECK` constraints; the provider of §7.8 claims `scorecard_submissions`.
2. The template and panel operations of §7.6, with the access rule for panelists and `requested` rows kept or removed as specified; `submitted` rows never removed (test); a hiring manager cannot join a panel once a scorecard of that stage is submitted, and can before (test); **a submission commits while a panel add of a `scorecards.read_all` user is open** (test, both orders forced with two connections): either the submission commits first and the panel add answers `409 pipeline-conflict` (`panel.already_readable`), or the panel add commits first and the submission follows; never a panel add that passed its check before a submission it then can read.
3. The operations of §7.7. `scorecards.read_all` joins the role matrix (snapshot, `GET /v1/roles`, the multi-tenant spec table); no API key grant carries it, the permission-matrix property test asserts it, and an organization-wide admin key gets `403` on `GET …/scorecards` and on the submission; **a panelist's own key:** an admin who sits on a panel with a `requested` row creates an organization-wide `admin` key, and before the admin submits that key gets `403` on both and sees no peer's content (test); **no path from a key to a `StaffPrincipal`:** no public method of an API-key `AuthContext` yields a `StaffPrincipal` (unit test of the API-key `AuthContext`); compile-fail tests show that outside `ats-core` neither a `StaffPrincipal` nor a `SessionPrincipal` can be built or changed (struct literal, struct update, field assignment); **a public-API test** lists every `pub` item of `ats-core` whose return type contains a `StaffPrincipal` or a `SessionPrincipal` anywhere (bare, in a `Result`, an `Option`, a tuple, or a reference, or in a `pub` field of a returned `ats-core` struct, followed through the types of those fields) and compares the list with the three credential checks (session lookup, sign-in, invitation acceptance) and the outcome types they return (`SignedIn` and `Accepted` today), so a new minting function cannot land without that list changing in review; the constructor is `pub(in crate::auth)` (ADR 0008 §4); **the credential checks:** sign-in and invitation acceptance each hand `AuthContext` the `StaffPrincipal` of the user who has just authenticated (test); a `client_reviewer` (EE) gets `403` on it, and its `ApplicationScorecards.candidate.full_name` is never reached unmasked (test).
4. **Proptest, the blind rule:** for arbitrary panels (1 to 5 users of any role), arbitrary subsets that have submitted, and every reader (each panelist, a non-panelist with and without `scorecards.read_all`, an interviewer on no panel, and the staff export (§7.8) called by each of them), the scorecards response equals the reference model of §7.7 rules 1 to 3; a locked reader's response contains no rating, recommendation, note, or count of recommendations for that stage, checked over the serialized JSON, not only the typed value; and the board's card for that application carries counts only.
5. **API tests, two users:** interviewer A submits; interviewer B, on the same panel and not yet submitted, reads `locked: true` and no content; B submits and the `201` body already contains A's scorecard; an admin on the panel who has not submitted is locked too; a hiring manager on no panel reads both.
6. Submissions are final: there is no update route, and a second submission gets `409 scorecard-already-submitted`; two concurrent submissions by one panelist give one `201` and one `409`.
7. A non-panelist interviewer gets `404` on the application's scorecards and `403 not-a-panelist` on a submission; an interviewer's `GET …/scorecard-requests` lists only their own rows.
8. The route coverage test of §7.7 lists exactly `GET …/scorecards`, `POST …/scorecard`, the staff export, and the portal export, and fails when an operation reaches `VisibleSubmission` or `ExportedSubmission` without being listed (test with a deliberately unlisted fixture route in the test module); every non-JSON operation is on a reviewed list. The source test of §7.7 fails on each of its rules, proved by one fixture per rule (a `SELECT *`, a `row_to_json` query, a built column list, a migration that adds a view, a `.sql` file outside `src/`, an upper-case table name, a name split across a `concat!`, a rename, a `CREATE RULE`).
   - **Export audience:** S3's pull request adds the `ExportAudience` argument to `CandidateDataProvider::export` and `registry::export` (ADR 0004 §7), passed by the portal and staff export routes; every existing provider takes and ignores it.
   - **Staff export:** an admin on a panel who has not submitted exports the candidate and finds no peer's rating, recommendation, or note for that stage, and the export lists `{ stage_id, reason: "blind_review_pending" }` for it; after submitting, the same export contains them. Only the portal export can build the candidate viewer (a compile-fail test on its constructor).
   - **Portal export:** the candidate's own export contains every submitted scorecard as `ExportedSubmission`, with no interviewer ID or name.
   - **Serialized check (§7.8):** a marker in a submission's notes is absent from the serialized staff export of the locked admin and present, with no interviewer ID, in the serialized portal export.
9. Erasure through the provider removes `notes` and rating notes, keeps ratings and recommendation, and deletes `requested` rows (test); the export lists submitted scorecards without the interviewer's identity.
   - **Erasure race (test with a canary note):** erasure runs while a submission and while a panel change hold the candidate lock, and in the other order; the submission either commits first and its canary note is then cleared, or answers `410` and writes nothing; the panel change either commits first and its `requested` rows are deleted, or answers `410`. The canary never remains after erasure commits.
10. `audit_logs` gets `scorecard.panel_changed` and `scorecard.submitted` with IDs only (canary over notes).
11. **Proptest, zero cross-tenant access** covers the two new tables and every new operation.

### S4. Kanban board and stage settings (frontend)

Depends on: S1. It adds `@dnd-kit` and a windowing library (new dependencies, MIT licensed, so a Class B pull request).

1. `/jobs/{job_id}/pipeline` shows the job's board: one column per active stage in order, then `hired` and `rejected`; default stages labelled from the locale bundle by `default_key`, custom names as written; per-column counts; cards with the candidate's name and time in stage.
   - **Virtualized columns with infinite scroll (§7.9):** each column renders only the cards near its viewport (a windowing library with a permissive license, for example `@tanstack/react-virtual`, MIT), and fetches its next page with the keyset cursor when the user scrolls or moves keyboard focus near its end; there is no "Load more" button. **Test:** with a column of 1,000 applications seeded in setup, scrolling to its end loads every page and the number of card nodes in the DOM for that column never exceeds a fixed bound (S4 sets it, at most 60); keyboard focus moved past the last rendered card reaches the next card; a card dragged from a scrolled column lands in another.
2. **Drag and drop** with `@dnd-kit` moves a card to another column. **Keyboard:** a focused card is picked up with Space or Enter, moved between columns with the arrow keys, and dropped with Space or Enter, with screen reader announcements; every card also has a "Move to…" menu.
3. **Optimistic moves** with TanStack Query: the card moves at once; on `409 stage-conflict` it returns to the server's current stage with a translated message, and the board refetches; any other error rolls back with a message.
4. **Bulk move:** checkboxes on cards, a "Move selected to…" action, all or nothing, with the stale items named on a `409`.
5. "Add candidate" on the board adds an existing candidate by picking from the unit's candidate list, or creates a new candidate and adds them; `409 application-exists` links to the existing application; the candidate page (`/candidates/{candidate_id}`) gains "Add to job" with the unit's `open` jobs and lists the candidate's applications.
6. The application drawer (a `shadcn/ui` `Sheet`) opens from a card and shows the candidate, the current stage, and the stage history.
7. Stage settings (`jobs.manage` only): add, rename, reorder, and archive stages, with server rules shown as translated messages; the automation editor for each stage (type, subject and body with the placeholder list, recipients from the unit's member directory).
8. `/pipeline` lists the active unit's jobs that are `open`, `closed`, or `filled`, with application counts, each linking to its board. The `/jobs/{job_id}` page links to the board.
9. Users without `applications.read` see no board link and get the translated `403` page on the route; users without `applications.manage` see no drag handle, no "Move to…", and no bulk action.
10. Every interactive element has a deterministic `data-testid` (REL-07); semantic tokens only.
11. Playwright E2E (`frontend/e2e/pipeline-board.spec.ts`): a recruiter adds two candidates to an open job, drags one from Applied to Screening, moves the other with the keyboard alone, reloads, and sees both in place with their history in the drawer; adds a stage "Technical test" after Screening and renames it; bulk-moves both to Rejected; with two browser contexts, a second recruiter's stale move of the same card shows the conflict message and the card in its real stage; an interviewer has no board. The virtualization test of criterion 1 is part of this spec file. In `en-US` and `pt-BR`, Light and Dark.

### S5. Scorecard drawer, scorecard list, and automation results (frontend)

Depends on: S2, S3, S4.

1. The scorecard drawer (a `shadcn/ui` `Sheet`) per application and stage: the template's attributes with a rating per attribute (strong no, no, yes, strong yes, not assessed) and an optional note, the overall recommendation (required), and notes; "Submit" asks for confirmation that a submitted scorecard is final.
2. **Blind lock:** while the reader's own scorecard is `requested`, the drawer shows the panel's names and statuses and a translated notice that the others' scorecards unlock after submission, and no content; after the submission it shows every scorecard of the stage at once from the `201` body, without a reload.
3. Stage settings gain the scorecard template editor with "Copy from the job's scorecard template"; the application drawer gains the panel editor per stage (users with `interviews.feedback.write` from the member directory) and the scorecards of each stage per §7.7.
4. `/interviews` becomes the interviewer's scorecard list (`GET …/scorecard-requests`): requested first, then submitted, each opening the drawer.
5. The application drawer shows each automation run with its status (`pending`, `sending`, `sent`, `skipped`, `failed`) and outcome, translated.
6. Playwright E2E (`frontend/e2e/blind-scorecards.spec.ts`), **with two simultaneous browser contexts:** a recruiter puts interviewers A and B on the Interview panel; A, in context 1, submits; B, in context 2, opens the drawer and sees the lock and A's status as submitted, and the page contains none of A's ratings or notes (asserted on the DOM and on the network responses B received); B submits and sees A's scorecard immediately, without a reload; A reloads and sees B's. In `en-US` and `pt-BR`, Light and Dark.
7. Playwright E2E (`frontend/e2e/stage-automations.spec.ts`): a recruiter configures a `send_candidate_email` automation on Screening, moves a card there, the email reaches Mailpit with the placeholders filled, and the drawer shows the run as sent; moving a card into Screening and straight back shows the run as skipped and no second email. In `en-US` and `pt-BR`, Light and Dark.

### S6. Live board (backend and frontend; full gate)

Depends on: S1, S3, S4, S8. Waits for: ADR 0009 on `main` (A6). Holds none of S1 to S5.

1. Every change listed in §7.10 writes its event in the transaction of the change, through one `ats-core` function that S6 adds and that the S1 and S3 write paths call; **a change rolled back by the S1 test hook produces no event** and a committed change produces exactly one (tests per change kind; a bulk move gives one event for its items).
2. The subscription of §7.10, authorized like the board read: `404` for another organization's job and for a unit the caller cannot read, `403` without `applications.read` (tests). **A subscriber of another organization receives nothing** from this organization's changes (test with two organizations).
3. **Privacy invariant (tests):** the event type is closed and its JSON Schema has only UUIDs and the closed `kind` set; during a scenario that writes a candidate name, an email, a stage name, an automation text, and a scorecard note each carrying a canary marker, the raw bytes received by every subscriber contain none of the markers and no user ID of the author.
4. **Authorization lasts (tests with the injectable clock, no `sleep`):** the stream ends within 30 seconds of a sign-out, a session revocation, a key revocation, a membership removal, and a role change that removes `applications.read`; an open stream with no other request does not extend the session's idle timeout.
5. **Never stale (tests):** a consumer that stops reading passes its buffer bound and gets `resync` or a closed stream; a client that reconnects refetches (or receives gap-free catch-up, if ADR 0009 offers it).
6. **Two API instances (test):** two API processes on one database; a move through one reaches a subscriber connected to the other.
7. **Client:** the board subscribes while it is open, refetches the queries an event touches (with the active search and filter, §7.11, once S7 is on `main`), keeps `409 stage-conflict` handling, and reconnects with backoff.
8. The volume run gains the live scenario: subscribers on the large job, and the 1-second p95 from a move's response to its receipt by every other subscriber (§7.9).
9. `docs/deployment` states the stream limits of ADR 0009 and the reverse proxy settings it needs.
10. Playwright E2E (`frontend/e2e/pipeline-live.spec.ts`), **with two browser contexts and no `sleep`:** recruiter 1 moves a card; recruiter 2's board shows the card in its new column and both column counts changed, without a reload; a bulk move and a new application appear the same way; a viewer without `applications.read` has no board and receives nothing. In `en-US` and `pt-BR`, Light and Dark.

### S7. Board search and filter (backend and frontend; full gate)

Depends on: S1, S3, S4, S8. Waits for: ADR 0008's read-path section on `main` (A7).

1. Migration adds the search index of A7 (and the contrib extensions it needs, trusted on PostgreSQL 17); any copy of a candidate field it adds is claimed by the candidate data provider and cleared by erasure (test).
2. The parameters of §7.11 on `GET …/pipeline` and `GET …/applications?stage_id`: partial, case-insensitive, and accent-insensitive matches on name and email (tests with `José`, `JOSE`, `jose`, a part of an email); time-in-stage bounds; the three scorecard statuses; any combination; `422` for a bad value or bound.
3. `matching_count` next to `application_count` for every stage, with and without parameters (tests).
4. **Paging under a filter:** a proptest over arbitrary data with ties and arbitrary parameters and page sizes returns every match exactly once; a cursor reused with other parameters gets `422 cursor.invalid`.
5. **Not an oracle (tests per masked role):** in the Enterprise build, a `client_reviewer` of an external-client unit gets `422 search.not_available` for any `q`, the same answer for a value it cannot see as for a value that exists nowhere, while its filters work; a property test over the masker shows that, for every viewer and every field the masker hides, changing that field's stored value never changes the response or the counts for any parameters; in the Community build, name and email are both searchable; an anonymized candidate's erased values never match.
6. **Query plans:** the searched and filtered column page and board read use the A7 index on the seeded dataset of §7.9 (no sequential scan of `applications` or `candidates`).
7. The volume run gains the searched and filtered scenarios and their budgets (§7.9).
8. **Frontend:** a search field and filter controls on the board (time in stage before or after a date, scorecard status), applied to the whole board or to one column; the state kept in the URL, so a filtered board can be shared and reloaded; keyboard reachable; one "Clear all" action; filtered and total counts per column; an empty state per column with no match; the search field hidden when the viewer cannot search.
9. Playwright E2E (`frontend/e2e/pipeline-search.spec.ts`): a recruiter searches an accented name typed without accents and finds the card; narrows a column by time in stage and by scorecard status and sees the filtered and total counts; reloads the URL and gets the same view; clears all in one action; a column with no match shows its empty state. In `en-US` and `pt-BR`, Light and Dark.

### S8. Board volume harness (backend; full gate)

Depends on: S1, S3. Waits for: ADR 0008's read-path section on `main` (A7). The CTO may place it as shared infrastructure for later epics; this spec's row then moves with it.

1. A deterministic seed of the reference dataset of §7.9 from a fixed seed (the same rows on every run), through `ats-core` functions or SQL the migrations own, with no real person's data.
2. A load generator that runs the load profile of §7.9 with 50 concurrent sessions, a fixed number of operations, and no `sleep`; per-session partitions so every response is expected to be `2xx`.
3. Server-side timing per operation (route template and status only) collected by the run; a report per operation with count, p50, p95, p99, and errors; the run fails on a missed budget of §7.9 or any error.
4. A GitHub Actions workflow on a schedule and on `workflow_dispatch`, not in the pull request gate; no `#[ignore]` test; the release documentation lists a green run on the release commit as a release criterion.
5. In-repo Rust or a permissively licensed tool; `cargo deny check licenses bans sources` passes.
6. One green run on the reference runner is linked from the pull request, or the CTO's proposal of other budgets with its measurement.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. S4 adds `@dnd-kit` and a windowing library (MIT); any other new dependency goes to the CTO before it lands. The volume run of §7.9 (S8) is not part of the pull request gate: it is a scheduled and on-demand workflow, and a green run on the release commit is a release criterion.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- `proptest`: fractional indexing (S1); paging through ties (S1); zero cross-tenant access (S1, S3); the blind-review visibility filter (S3); paging under search and filters, and search that is never an oracle (S7).
- Query-plan tests on a seeded dataset (S1, S7) and a constant statement count (S1).
- Integration tests: the move transaction and its rollback (S1), the transactional enqueue and the worker's reliability with Mailpit (S2).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: the board with drag, keyboard, bulk, conflict, and virtualized columns (S4); the live board with two browser contexts (S6); search and filter (S7); the blind-review lock before submission and its instant unlock after, with two simultaneous browser contexts, and the stage-entry email (S5).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-004 S1 | Pipeline stages with fractional indexing and the default pipeline, staff-created applications under the `accepts_applications` contract, transactional single and bulk stage moves with `stage_transitions` history and optimistic concurrency, the board read path at volume (keyset cursor, one-statement board read, counts without a counter row), `applications.read` and `applications.manage` | `cargo test -p ats-core -p ats-api` (fractional indexing proptest, move transaction and rollback, bulk all-or-nothing, query plans and paging through ties, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-004 S2 | Stage-entry automations: candidate email and team notification, run records written and the `pipeline.stage_entry` job enqueued in the move's transaction, skips, retries, and idempotent sends | `cargo test -p ats-core -p ats-api -p ats-workers` (transactional enqueue, worker reliability, Mailpit integration) | Full (existing E2E suite) |
| ATS-004 S3 | Blind scorecards: per-stage templates, panels, final submissions, and the blind-review visibility rule enforced in `ats-core`, `scorecards.read_all` | `cargo test -p ats-core -p ats-api` (blind-review visibility proptest, two-user API tests, route coverage, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-004 S4 | Kanban board with drag and drop, keyboard moves, optimistic updates, bulk moves, virtualized columns with infinite scroll, stage settings, and the automation editor | `frontend/e2e/pipeline-board.spec.ts` | Full (UI) |
| ATS-004 S5 | Scorecard drawer with the blind-review lock and instant unlock, the interviewer's scorecard list, and automation results | `frontend/e2e/blind-scorecards.spec.ts`, `frontend/e2e/stage-automations.spec.ts` | Full (UI) |
| ATS-004 S6 | Live board: IDs-only events of committed pipeline changes, a stream authorized like the board read that ends on revocation, resync instead of a stale board, delivery across API instances | `frontend/e2e/pipeline-live.spec.ts`; `cargo test -p ats-core -p ats-api` (event privacy, committed-only events, revocation, two instances) | Full (UI) |
| ATS-004 S7 | Board search and filter: partial, accent-insensitive name and email search that is never an oracle for masked fields, time-in-stage and scorecard-status filters, filtered counts, keyset paging under filters, state in the URL | `frontend/e2e/pipeline-search.spec.ts`; `cargo test -p ats-core -p ats-api` (search privacy, paging under filters, query plans) | Full (UI) |
| ATS-004 S8 | Board volume harness: the seeded 120,000-application dataset, a sleep-free load run compared with the p95 budgets, scheduled and on-demand workflow, release criterion | The volume workflow in `.github/workflows/` (scheduled and `workflow_dispatch`) | Full (existing E2E suite) |

## 11. Decisions

### 11.1 Board questions

None open. On 2026-12-05 the Board added three owner requirements to the epic's v1 acceptance criteria: the board at volume (R1, §7.9), the live board (R2, §7.10), and search and filter inside the pipeline (R3, §7.11). They are in scope, with slices S6, S7, and S8; bulk moves of more than 100 and presence stay out (§3). Every product choice below stays inside the acceptance criteria.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The fractional index: the key alphabet and encoding, how `key_between` picks a key, the rebalancing threshold, and how stage writes of one job are serialized (a lock on the job row, or on its stages). | **ADR 0008 §1:** base-62 keys compared with `COLLATE "C"`, no trailing `0`, rebalancing above 32 characters, the job row locked `FOR NO KEY UPDATE` by every stage write, a deferred exclusion constraint as backstop; no new dependency. | S1 |
| A2 | The transactional enqueue from `ats-api`: where the `pipeline.stage_entry` job type is defined so both `ats-api` (enqueue) and `ats-workers` (run) use it, how `enqueue_using` joins a `TenantTx`, how the worker mints its organization scope, the retry policy, and how the integration test inspects the queue. | **ADR 0008 §2:** `ats-core` defines the queue name, input, and a `StageEntryQueue` trait that `ats-core`'s move function calls on the `TenantTx`'s connection; `ats-workers` builds the job; the worker mints scope as the retention sweeper does (ADR 0004 §7); one run per email; a run is claimed (`sending`, `claimed_until`, `claim_token`) in its guard transaction, sent after the commit, and its result written fenced on the token; the attempt is counted at the claim, at most 5 per run; every deliverable run tried on each attempt; a sweep for lost jobs and expired claims; `automation.email_sent` after every send, inserted before the run update, with `sent`, `sent_after_erasure`, or `sent_superseded`, and by erasure with `possibly_sent_after_erasure` when it skips a `sending` run. | S2 |
| A3 | The lock order of a move with the candidate rule of ADR 0004 §1: candidate, application, stage, job; how a bulk move of up to 100 applications locks them without deadlocks; how the intake's `FOR SHARE` on the job fits in. | **ADR 0008 §3:** candidate, application, job, stage, scorecard, each kind in ascending ID order, and nothing locks a candidate or an application while holding the job row; a move locks its target stage `FOR SHARE` and an archive locks the stage `FOR UPDATE` before it checks for applications (`EXISTS`, §7.9); intake locks the job `FOR SHARE` and the first active stage `FOR SHARE`; panel changes, submissions, worker claims, and scorecard reads lock the candidate first (`FOR SHARE` for a read or a claim). | S1, S2, S3 |
| A4 | Where the blind rule is enforced: a module boundary in `ats-core` that is the only reader of `scorecard_submissions` content (`scorecards::visible_for`), and how the route coverage test proves that no other path returns it. Whether row-level security should also filter by viewer. | **ADR 0008 §4 (frozen at `0628342`):** a private visibility module in `ats-core` is the only reader of content columns, a source test enforces it, `visible_for` builds its own viewer in the reading transaction, the export carries an `ExportAudience` (ADR 0004 §7's trait changes in S3), the candidate's own export returns `ExportedSubmission` without the interviewer's identity, the staff export lists stages withheld as `blind_review_pending`, a route coverage test over the OpenAPI document lists both exports, and a serialized check covers what the schema cannot; no per-viewer row-level security. `visible_for`, the submission, and the staff export audience take a `StaffPrincipal`. Three credential checks of `ats-core` mint it, each ending in a cookie session (session lookup, sign-in, invitation acceptance), next to the `SessionPrincipal` in the same function (`Option<StaffPrincipal>`, `Some` for a cookie session), through a constructor `pub(in crate::auth)`; `SessionPrincipal`'s fields become private; `AuthContext::for_session` builds nothing and takes the pair it is given. A public-API test lists every `pub` item of `ats-core` that returns either principal and compares the list with those three checks. It has no public constructor; an API-key `AuthContext` holds `None`, and ATS-001 S8a gives a key no `SessionPrincipal` with its creator's identity. So an API key never reads scorecard content (`403`). | S3 |
| A6 | **ADR 0009 "Live pipeline events"** (Board, 2026-12-05): the transport (server-sent events or WebSocket); how a committed change reaches every API instance (PostgreSQL `NOTIFY` in the writing transaction, or an outbox table); the listener connection and the connection pooler rule; the authorization re-check; the IDs-only payload rule; catch-up; limits and back-pressure; what a reverse proxy must allow. | §7.10: an event exists only if its change committed; IDs only; the stream ends within 30 seconds of a revocation and never extends the idle timeout; a reconnect or a slow consumer leads to a resync; more than one API instance and no new external service. | S6 |
| A7 | **The board read path** (Board, 2026-12-05), in ADR 0008's read-path section: the index that serves the column read, the keyset cursor and its encoding, the count strategy, the one-statement board read, and the search index of §7.11 on a stock PostgreSQL 17 with contrib extensions only; and where the volume harness lives (this epic or shared infrastructure). | §7.9 rules 1 to 6 and §7.11: `(current_stage_id, stage_entered_at, id)`, counts at read time with no counter row, `EXISTS` for the archive check, trigram matching over an accent-folded form for search. Other budgets only with a measurement. | S1, S7, S8 |
| A5 | Adding default stages to jobs that already exist: in the migration (a data migration over `jobs`) or lazily on first read. | **ADR 0008 §5:** in the migration, after setting `talvoro.system_access` for its transaction so the backfill sees `jobs` under forced row-level security, with the same six rows and fixed keys the create path writes; intake and the board fail closed with `409 pipeline-not-ready`. | S1 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | Pipelines are per job, created from a fixed default of six stages; a later epic may add unit-level templates (§12). |
| P2 | Applications in this epic are created by staff only, for `open` jobs only, through the ATS-003 intake contract; ATS-005 adds the public path to the same table. |
| P3 | No automation moves an application or decides anything about a candidate: the two automation types only send email. Moving to `rejected` is always an explicit request. |
| P4 | A submitted scorecard is final. Allowing edits after the peers unlock would let a reader revise their evaluation toward the panel, which is the anchoring the blind rule prevents. |
| P5 | The candidate export includes submitted scorecards (ratings, recommendation, notes), because an evaluation of a person is their personal data (GDPR art. 15; CJEU C-434/16 *Nowak*), without the interviewer's identity, which is another person's data. |
| P6 | The blind rule binds every panelist, whatever their role; `scorecards.read_all` reads only stages where the reader is not on the panel. Panel status (who has submitted) is never hidden; content is. |
| P7 | Internal notification emails are in `en-US`; candidate emails are written by staff in the language they choose. Localized system emails come with user locale preferences (§12). |
| P8 | Bulk moves are all or nothing, so a person never has to work out which half of a selection moved. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `jobs.status = 'open'` reachable through approval, `jobs::accepts_applications`, and the `FOR SHARE` intake contract of ADR 0005 §1 in code | ATS-003 S3 | S1 criterion 5; S4 and S5 E2E (an open job, approved through the API in setup) |
| `jobs.approve` in the role matrix and its snapshot (S1 and S3 edit the same matrix after it) | ATS-003 S3 | S1 criterion 8, S3 criterion 3 |
| The guarded `TenantTx` constructor (`READ COMMITTED`, `lock_timeout`) and `DbError::LockTimeout` mapped to the retryable `503` (ADR 0007 §1, on `main` as a decision, not yet in code) | ATS-001 S8a1 | every write of S1, S2, and S3 (§4) |
| ADR 0008 (A1 to A5), pull request #67, attested at `062834248faf4fe0d7503b34f4a88c04f896b6b0`, not yet merged | the CTO | S1, S2, S3 |
| ADR 0008's read-path section (A7): the board index, cursor, count strategy, and search index | the CTO | S1 criterion 14, S7, S8 |
| ADR 0009 "Live pipeline events" (A6), not yet written | the CTO | S6 |

Already on `main`: `jobs` and `job_openings` with `scorecard_template` and the job create path (ATS-003 S1); the jobs pages (ATS-003 S5); `candidates`, `PiiMasker` for candidates, `audit_logs`, the candidate data provider registry and its schema test, the candidate export (ATS-002 S2, S3, S6); the member directory (ATS-001 S6); the role matrix, `BusinessUnitScope`, API keys, and the cross-tenant proptest harness (ATS-001); the Underway worker, `EmailSender` with `RecordingEmailSender` and the Mailpit harness (ATS-000). The erasure function and the retention sweeper (ATS-002 S7) call the providers this epic registers; S1 and S3 test their providers directly and do not wait for it.

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- Unit-level pipeline templates and copying a pipeline between jobs.
- Manual ordering of cards inside a column.
- Delayed automations (an undo window before an email is sent) and more automation types (tags, scorecard requests, webhooks with ATS-014).
- Localized system emails per user locale, and a privacy footer in candidate emails.
- Editing a scorecard after submission with a recorded amendment.
- Scorecards for `client_reviewer` (EE), and a record of which scorecards each user has viewed (today a user who lost `scorecards.read_all` after reading could still join a panel).
- Filling an opening when an application reaches `hired` (ATS-015 owns the hire).
- Presence on the live board (who is viewing a board or dragging a card).
- Bulk moves of more than 100 applications.
- More board filters (source, tags, consent state, ATS-005's confirmation state) and search over other fields (phone, resume text).
- Live updates of automation run statuses in the application drawer.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Pipeline and scorecards" section.

- **Pipeline**: the ordered stages of one job that its applications move through.
- **Pipeline stage**: one column of a pipeline; its category is `active`, `hired`, or `rejected`.
- **Fractional index**: a string key that orders stages, chosen between its neighbours so that a reorder writes one row.
- **Application**: one candidate in one job's pipeline, with its current stage.
- **Stage move**: changing an application's stage, recorded as a stage transition in the same transaction as its automations.
- **Stage transition**: the append-only record of one stage move: from, to, who, and when.
- **Bulk move**: one all-or-nothing stage move of up to 100 applications of one job.
- **Stage-entry automation**: an action a stage runs once for each application that enters it: an email to the candidate or a notification to team members.
- **Automation run**: one execution of one automation for one stage transition, with its status.
- **Stage scorecard template**: the attributes interviewers rate at one pipeline stage, often copied from the job's scorecard template. A stage without one collects no scorecards.
- **Panel**: the people asked to submit a scorecard for one application at one stage.
- **Scorecard**: one panelist's ratings, recommendation, and notes for one application at one stage; final once submitted.
- **Blind review**: the rule that a panelist cannot read the other scorecards of a stage until they have submitted their own, enforced by the API.
- **Held automations**: an application created by a public intake whose stage-entry automations wait until the candidate confirms; while held, no move of it sends anything.
- **Keyset cursor**: a page position given by the last row's sort key (`stage_entered_at`, `id`), so a page at any depth reads only its own rows.
- **Live board event**: an IDs-only notice that a committed change touched a job's board, after which each open board refetches what it shows.
- **Volume run**: the scheduled load test of the board on a seeded dataset of 120,000 applications, compared with the p95 budgets; a green run is a release criterion.
