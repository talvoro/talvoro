# Native Technical Assessments with a Server-Side Timer, and the Behavioral DISC Engine

- **Status:** Draft (revision 3). Revision 2 runs the legal guardrail of the job requisitions spec over every template's text (§5.1.2, slice S1). Revision 3 applies the current blocking rules at every send, clears the progression outcome on erasure, keeps a single question's result out of the export, withholds an assessment's provenance from readers without `assessments.read`, and states the text-level guardrail entry point S1 delivers. Revision 4 binds each invitation to the candidate's email, checks every send and resend against the unit's and the job's packs, orders autosaves by an item revision, keeps the single-question rule for the progression outcome in the export, and leaves `passed` null for an incomplete attempt. Revision 5 cancels a started attempt when the candidate's email is corrected, so the old recipient's answers are never scored, counts the answered questions for the single-question rule of the export, checks the title under the knockout rules, and ends a final submission's link at a correction too. Slices S1 to S6 are ready to file once this spec is merged. S1 builds on the knockout rule scopes, `FieldKind`, and committed knockout vectors of ATS-003 S2b (`talvoro-b2l`, not on `main` yet, §11.4), and delivers `JobGuardrail::check_text`, which ATS-007 and ATS-012 use. S2 builds on ATS-004 S1 (`applications`, the move function) and S2 (the transactional enqueue of ADR 0008 §2), and on the guarded `TenantTx` of ADR 0007 §1 (ATS-001 S8a1); none of them is on `main` yet (§11.4). S2 and S3 build on the architecture decisions A1 to A4 and A6 (§11.2), which the CTO answers in an ADR before S2's own code starts. S1 waits for no ADR: this spec states its numerics in full (§6), and the ADR records them as A5.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-011. Depends on ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008: applications, stage moves, stage-entry automations, the application drawer), ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005: jobs), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004: candidates, erasure, export, `audit_logs`), ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003: tenancy, roles, Country Packs), and ATS-000 (`docs/specs/shared-core-infrastructure.md`: email, the Underway worker).

## 1. Why

Many hiring teams pay for a separate assessment product to ask a few screening questions, to give a short timed technical test, or to collect a behavioral profile. Each one is another vendor, another copy of the candidate's data, and another place where the result has to be pasted back into the ATS by hand. Talvoro builds the three common cases in:

- a **knockout questionnaire**: a few questions, some of which flag an answer that disqualifies under the job's rules;
- a **timed technical test**: multiple-choice questions scored automatically, with a time limit that the **server** enforces, so a candidate cannot buy extra time by changing the clock of their computer or by keeping a request open;
- a **behavioral DISC profile**: a forced-choice questionnaire scored by a pure, deterministic Rust function, with no LLM, that gives four percentages (Dominance, Influence, Steadiness, Conscientiousness) summing to exactly 100 and a distance to the profile the hiring team set for the job.

A candidate who passes a scored assessment moves forward in the pipeline at once, without waiting for a recruiter. A candidate who does not pass is never moved, hidden, or rejected: a person decides (positioning: signals inform, humans decide). A DISC profile never moves anyone; it is information for the people who decide.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Tables (CE).** `assessment_templates` (§5.1) and `assessment_submissions` (§5.2), and one column on `jobs`, the job's ideal DISC profile (§5.3).
2. **Assessment templates (CE).** A business unit's library of three kinds: `questionnaire` (with knockout questions), `technical` (timed, scored), and `disc` (the built-in instrument).
3. **Server-side deadline enforcement (CE).** `started_at` + `time_limit_minutes` + a 30-second network tolerance, measured by the server; answers after it are refused, and the server finalizes the submission with the answers it saved (§7.6).
4. **The DISC calculator (CE).** `disc_calculator`, a pure Rust function: barycentric normalization so that `D + I + S + C = 100.00` exactly, and the Euclidean distance to the job's `ideal_disc_vector`, with no LLM (§6).
5. **Automatic stage progression (CE).** When a candidate's score reaches the passing score configured for that assessment, the application moves to the configured stage in the transaction that finalizes the submission (§7.8). Never on a DISC profile, never backwards, never to `hired` or `rejected`.
6. **Frontend (CE).** The public timed assessment runner and the candidate's DISC radar chart, with the staff pages that make them usable (template library, ideal profile, sending and results), in `en-US` and `pt-BR`, Light and Dark.
7. **Verification (CE).** A `proptest` (Rust) and a `fast-check` (TypeScript) property proving `D + I + S + C = 100.00` for every valid answer set; a differential test against a 100-row reference sheet; Playwright E2E for the countdown timer and the DISC chart (§10).

## 3. Out of scope

- **Knockout questions of the public application form (ATS-005).** The job's own `knockout_questions` are answered in Fast Apply and flag the application there (`docs/specs/career-site-and-fast-apply.md`). A questionnaire here is a separate assessment, sent after the application exists; both flags are shown to staff, and neither moves or rejects anyone.
- **Code execution.** A technical test in v1 has choice and free-text questions; running a candidate's code in a sandbox is in §12.
- **Proctoring and integrity signals** (webcam, tab switches, copy and paste): ATS-021 owns integrity signals, and they never auto-reject.
- **Automatic rejection of any kind.** No result moves an application backwards or to `rejected` (P2).
- **Using a DISC profile to move, rank, filter, or reject** (P3).
- **AI scoring.** Nothing in this epic calls the LLM gateway; so no consent purpose of the consent spec §6.1 applies (P8).
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, the job requisitions spec, and the pipeline spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext`, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, `403` inside the caller's organization, the lock order of ADR 0008 §3 with the candidate row first for every write of a candidate's data, and the guarded `TenantTx` of ADR 0007 §1 for every write that locks a candidate. In addition:

- **Typed IDs.** `AssessmentTemplateId`, `AssessmentSubmissionId`, `AssessmentQuestionId`, and `AssessmentOptionId` are distinct newtypes over UUID.
- **Business-unit-owned.** Templates and submissions belong to a business unit and live under `/v1/business-units/{business_unit_id}/…` (`…` below). A submission belongs to the unit of its application.
- **Answer keys never reach a candidate.** Which option is correct, which option disqualifies, the points of a question, the passing score, and the DISC dimension of a statement are kept on the server. The runner's response types (§7.5) are separate Rust types that have no field for any of them (A6).
- **Candidate-facing text lives in the Country Packs.** The invitation email and the notice the candidate reads before starting are templates in `crates/ats-core/src/country_packs/<pack>/assessments/`, in `en-US` and `pt-BR` (`CLAUDE.md` §1), as the messaging texts of ATS-008 are. The DISC statements are translated keys in the locale bundles (§6.1). Questions written by staff are sent as written.
- **Staff free text** (template titles, instructions, questions, options) and **candidate answers** never appear in logs, metric labels, Problem Details, `audit_logs` details, or job payloads.
- **Exact arithmetic.** Scores and DISC values are integers on the server (points, and hundredths of a percent); no floating-point value is stored or compared (§6, A5).
- **JSON columns** (`questions`, `template_snapshot`, `answers`, `ideal_disc_vector`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `assessment-already-sent` | 409 | The application has a submission of that template that is not `expired` or `cancelled`. The body carries its `submission_id`. |
| `application-held` | 409 | Sending an assessment to an application whose automations are held (an unconfirmed public application, pipeline spec §7.3): nobody has proven the address yet. |
| `assessment-not-started` | 409 | An answer or a submit before `start`. |
| `assessment-time-over` | 409 | An answer or a submit received after the deadline plus the tolerance (§7.6). The submission is finalized in the same request. |
| `assessment-finalized` | 409 | An answer, a submit, a cancel, or a resend for a submission that is `submitted`, `timed_out`, `expired`, or `cancelled`. |
| `template-archived` | 409 | Sending an archived template. |
| `invalid-token` | 401 | The runner's token is unknown, malformed, of an older link, or of a cancelled or expired invitation, sent to an address the candidate's record no longer has, or of an anonymized candidate; one body for every case (§7.5). |

- **Existing types reused:** `validation-failed`, `notice-changed` (consent spec §7.4: the start notice changed), `forbidden`, `not-found`, `candidate-anonymized`, `csrf-rejected`, `rate-limited`, `job-state-conflict`, `pipeline-conflict`.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `assessment_templates` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id` | uuid | Foreign keys; row-level security. |
| `kind` | text | `questionnaire`, `technical`, or `disc`. Fixed after creation. |
| `title` | text | 1 to 120 characters after trimming. |
| `language` | text | The language the staff wrote the template in: `en-US` or `pt-BR`, as a job's `language` (job requisitions spec §5.1). Default `en-US`. It selects the guardrail's phrases (§5.1.2); it never changes what the candidate sees, which is the text as written. |
| `instructions` | text | Plain text, at most 5,000 characters, shown before the start. Default empty. |
| `time_limit_minutes` | smallint, nullable | 1 to 240. **Required for `technical`**; optional for `questionnaire` and `disc`. |
| `instrument` | text, nullable | `talvoro-disc-v1` exactly when `kind = 'disc'` (a `CHECK`), null otherwise. |
| `questions` | jsonb | `[ Question ]` (§5.1.1), 1 to 100 for `questionnaire` and `technical`; `[]` for `disc`. |
| `archived_at` | timestamptz, nullable | An archived template is listed and readable but cannot be sent. |
| `created_by` | jsonb | The principal, `{ kind: "user" \| "api_key", id }`. |
| `created_at`, `updated_at` | timestamptz | |

#### 5.1.1 Questions

`Question` = `{ id, type, prompt, options, points, knockout }`:

| Member | Rules |
| :--- | :--- |
| `id` | A UUID the server assigns when it is missing; unique in the template. |
| `type` | `single_choice`, `multiple_choice`, or `free_text`. |
| `prompt` | 1 to 2,000 characters, plain text. |
| `options` | `[ { id, label, correct } ]`, 2 to 10 for a choice question, `[]` for `free_text`. `label` 1 to 500 characters; `id` assigned when missing. |
| `points` | 0 to 100. A question with `points > 0` is **scored**. |
| `knockout` | `null`, or `{ disqualifying_option_ids }` (1 or more option IDs of the question). |

Rules, each a `422 validation-failed` with a code under `assessment.*`:

- **Scored question:** a `single_choice` with exactly one `correct` option, or a `multiple_choice` with at least one; `points` 1 to 100; `knockout` null.
- **Knockout question:** only in a `questionnaire`, only `single_choice`, `points` 0, no `correct` option.
- **Unscored question:** `points` 0, no `correct` option, no knockout: a choice question asked for information, or any `free_text` question (a person reads the answer; it never counts in the score).
- A `technical` template has at least one scored question and no knockout question. A `questionnaire` has at least one scored or knockout question.

#### 5.1.2 The legal guardrail on templates (S1)

A question in a template asks a candidate something, and a knockout question turns the answer into a filter. That is the case the job requisitions spec §6.3 (S2b) closed for a job's knockout questions, so the same guardrail checks every template.

- **Same rules, no new ones.** The checker uses the rule sets of `JobGuardrail` (job requisitions spec §6.3, ADR 0005 §4): the phrase rules with scope `all` and the knockout rules with scope `knockout_question` (ATS-003 S2b), of the pack of the business unit's `country_code` plus the `generic` baseline, in the template's `language`. It is pure and deterministic, never calls an LLM, and never reads the database.
- **One text-level entry point.** S1 adds `JobGuardrail::check_text(text: &str, country: CountryCode, kind: FieldKind, language: JobLanguage) -> Vec<Finding>` to `crates/ats-core/src/jobs/guardrail.rs`: the phrase rules of the pack of `country` plus `generic` whose scope applies to `kind` (`FieldKind::Text`: scope `all`; `FieldKind::KnockoutQuestion`: scope `all` and `knockout_question`), in `language`, with each finding's `start` and `end` in `text` and no pointer (the caller sets it). It never runs the pay transparency rule, which reads a job's salary, not a text. The job's own check keeps its result unchanged (test: the committed job vectors give the same findings). This is the one function ATS-007 (search queries) and ATS-012 (scheduling link titles) use; neither adds another. The template check calls it with `FieldKind::KnockoutQuestion` for the title, the instructions, every prompt, and every option label.
- **What is checked.** With the rules of scope `all`: the `title`, the `instructions`, every question's `prompt`, and every option's `label`. With the knockout rules: the `title`, the `instructions`, every question's `prompt`, and every option's `label`, whatever the question's type, `points`, or `knockout`. The candidate reads the title and the instructions before the questions, so a question asked there ("Are you pregnant? Short screening", "Before you start: are you pregnant?") asks the same thing as a prompt and gets the same finding, at the save, the manual send, the resend, and the `send_assessment` run. A question about a protected characteristic sorts candidates by it whether it disqualifies, earns points, or is asked "for information", so the report is the same for a prompt as a knockout question, as a scored question, and as an unscored one (test). A `disc` template has only its title and instructions to check; the instrument's statements are not staff text.
- **Finding.** The shape of the job guardrail's findings: `{ rule_id, severity, category, code, legal_reference, pointer, start, end, excerpt }`, with `pointer` one of `/title`, `/instructions`, `/questions/<i>/prompt`, `/questions/<i>/options/<j>/label`, `start` and `end` in UTF-16 code units, and `code` = `assessment.compliance.<rule_id>` (for example `assessment.compliance.generic.knockout.pregnancy`).
- **`block` refuses the save.** A create or a `PATCH` whose resulting template has a `block` finding gets `422 validation-failed`, with one entry per `block` finding in `errors`, each `{ pointer, code, start, end }`, and stores nothing. A `warn` finding never blocks: it is returned in the template's `compliance` (§7.2) for a person to read. There is no per-template override (as decision P3 of the job requisitions spec: a false `block` is a pack defect fixed in a release).
- **Every read reports.** The template response carries `compliance` = `{ rules_version, findings, blocking }`, computed on every read, so a template saved under older rules shows a newer rule's finding. Such a template stays readable; its next edit must clear the `block` finding to save.
- **Every send checks again, against both packs.** A template with a `block` finding under the current rules is never sent. A manual send (§7.3), a resend (§7.3), and every `send_assessment` run (§7.9) run the same check over the snapshot they send (the snapshot about to be written, or the stored one for a resend), in the snapshot's `language`, with the current rules of **the pack of the business unit's `country_code` and the pack of the job's `location_country_code`** (job requisitions spec §5.1), each with `generic`; findings of both are merged, one per rule, pointer, and range. A `block` finding of either pack refuses: a manual send or a resend gets `422 validation-failed` with one `{ pointer, code, start, end }` per `block` finding and writes nothing (a resend keeps the old link and `link_version`); a run ends `skipped` with `outcome_code = 'compliance_blocked'`. So a rule added in a release stops a template saved before it at its next send or resend, not only at its next edit, and a template of a Brazilian unit sent for a job in the United States meets the `us` rules too. The save (above) checks the unit's pack only, because a template has no job.
- **Limits.** The guardrail finds wording, not meaning. A paraphrase ("Are you expecting a baby?") or look-alike letters from another script can evade every phrase and get no finding. No finding is not proof that a question is lawful; the staff who write and send a template are responsible for it, and the editor says so (§9 S4).

### 5.2 `assessment_submissions` (CE, S2)

One row per assessment sent to one application. It is the invitation, the candidate's answers, and the result.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id` | uuid | Foreign keys; row-level security. Composite foreign key `(organization_id, business_unit_id, job_id, application_id)` to `applications`. |
| `candidate_id` | uuid | Composite foreign key to `candidates`; the application's candidate. Never cascades a delete. |
| `template_id` | uuid | Composite foreign key to `assessment_templates` of the same unit. |
| `kind` | text | The template's kind, copied. |
| `template_snapshot` | jsonb | The template's title, language, instructions, instrument, and questions at the moment of sending, answer keys included, so a later edit never changes what was asked or how it is scored. |
| `time_limit_minutes` | smallint, nullable | The template's limit, or the value given at sending (1 to 480, for example extra time as an accommodation). Null: untimed. |
| `passing_score` | smallint, nullable | 0 to 100. Set only for a template with at least one scored question; null for `disc`. |
| `advance_to_stage_id` | uuid, nullable | Composite foreign key to `pipeline_stages` of the same job. Set exactly when `passing_score` is set (a `CHECK`). |
| `invited_stage_id` | uuid | The application's stage when the assessment was sent. Composite foreign key to `pipeline_stages`. |
| `invited_transition_id` | uuid | The `stage_transitions` row by which the application entered `invited_stage_id`: its most recent transition when the assessment was sent, read under the application lock (§7.3). For a `send_assessment` run, the transition of the run (§7.9). Composite foreign key to `stage_transitions` of the same application. A leave and a return to the same stage writes a new transition, so this column tells the two entries apart (§7.8). |
| `status` | text | `invited`, `started`, `submitted`, `timed_out`, `expired`, or `cancelled` (§7.4). |
| `link_version` | integer | Starts at 1; a resend adds 1, and a correction of the candidate's `email` adds 1 to every submission of the candidate whose link can still work (§7.5), final ones before their cutoff included; either ends every older link. |
| `recipient_email_sha256` | text | SHA-256 of the candidate's `email` (lowercased, consent spec §5.1) read under the candidate lock when the assessment is sent or resent. The link works only while the candidate's current `email` has this digest (§7.5): correcting the address ends the link sent to the old one at once. A resend after a correction writes the new digest. Cleared to null on erasure. |
| `expires_at` | timestamptz | The end of the invitation: the sending time plus `expires_in_days` (1 to 30, default 7). |
| `notice_version`, `notice_sha256` | integer, text, nullable | The start notice the candidate read (§7.5). Set exactly when `started_at` is set. |
| `started_at`, `deadline_at` | timestamptz, nullable | Set together at the start, from the server's clock (A2). `deadline_at` is `started_at + time_limit_minutes`, or `expires_at` for an untimed assessment. |
| `answers` | jsonb | `{ <question_or_block_id>: Answer }` with each answer's `revision` (§7.5), written as the candidate saves; cleared on erasure (§7.10). Default `{}`. |
| `answers_saved_at` | timestamptz, nullable | The last accepted save. |
| `finalized_at` | timestamptz, nullable | Set when the status becomes `submitted`, `timed_out`, `expired`, or `cancelled`. |
| `cancel_reason` | text, nullable | `staff`, `candidate_erased`, or `recipient_changed` (§7.5) when `status = 'cancelled'`. |
| `earned_points`, `total_points` | integer, nullable | Set at finalization of a `questionnaire` or `technical` submission. Null after erasure. |
| `knockout_flagged` | boolean, nullable | Set at finalization of a `questionnaire` or `technical` submission: true when a saved answer chose a disqualifying option. Null before finalization and after erasure (§7.10). |
| `passed` | boolean, nullable | `earned_points × 100 ≥ passing_score × total_points`, set at finalization when `passing_score` is set and the attempt is not incomplete (§7.7). Null for an incomplete attempt (`progression = 'incomplete'` requires `passed` null, a `CHECK`), and null after erasure. |
| `disc_d`, `disc_i`, `disc_s`, `disc_c` | smallint, nullable | The DISC result in hundredths of a percent, each 0 to 10,000, all set or all null, with `disc_d + disc_i + disc_s + disc_c = 10000` (a `CHECK`). Set at finalization of a complete `disc` submission (§6). Null after erasure. |
| `progression` | text, nullable | The automatic progression's outcome at finalization (§7.8): `advanced`, `incomplete`, `not_passed`, `knockout`, `stage_left`, `target_unavailable`, `job_not_open`, `held`, or `erased`; null when `passing_score` is null or the submission did not finish. Erasure replaces every outcome with `erased` (§7.10). |
| `progression_transition_id` | uuid, nullable | The `stage_transitions` row of an `advanced` progression. |
| `automation_run_id` | uuid, nullable | Unique. The `send_assessment` run that created it (§7.9), else null. |
| `results_erased_at` | timestamptz, nullable | Set by erasure (§7.10). The `CHECK`s that require `earned_points`, `total_points`, `knockout_flagged`, `passed`, or the DISC vector on a scored submission apply only while it is null; once it is set, all of them are null and `progression` is `erased` or null (a `CHECK`). `progression = 'erased'` only when it is set (a `CHECK`). |
| `invitation_email` | text | `pending`, `sending`, `sent`, `failed`, `recipient_changed` (§7.4), with the claim columns of ADR 0008 §2 (`claimed_until`, `claim_token`, `attempts`), for the invitation email (§7.4). |
| `invited_by` | jsonb | The principal that sent it: `{ kind: "user" \| "api_key" \| "automation", id }`. |
| `created_at`, `updated_at` | timestamptz | |

**One live submission per template.** A unique partial index on `(application_id, template_id)` where `status` is not `expired` or `cancelled`: a second send of the same template to the same application gets `409 assessment-already-sent`, also after it was submitted (a retake is in §12).

### 5.3 `jobs.ideal_disc_vector` (CE, S1)

A nullable column on `jobs` (the job requisitions spec §5.1): `{ d, i, s, c }`, integers in hundredths of a percent that sum to 10,000 (a `CHECK`). It is set through its own operation (§7.2), not through `PATCH …/jobs/{job_id}`, so it is not a content field: it can change in every job status except `closed` and `filled`, it never appears on a public job page, and changing it does not send the job back to approval.

## 6. The DISC engine (CE, S1)

### 6.1 The instrument `talvoro-disc-v1`

- **24 blocks** of **4 statements**. In each block, each of the four dimensions D, I, S, C has exactly one statement. The order of the statements inside a block is fixed by the instrument and differs from block to block, so the position never tells the dimension.
- The candidate picks, in each block, the statement **most** like them and a different one **least** like them. A block answer is `{ most, least }`, two different statement IDs of that block.
- **Structure in `ats-core`, text in the locale bundles.** `ats_core::assessments::disc::INSTRUMENT_V1` holds the block IDs, the statement IDs (opaque, for example `b07s3`), and each statement's dimension. The statements are short adjective phrases translated in `frontend/src/locales/en-US.json` and `pt-BR.json` under `assessments.disc.v1.<statement_id>`; the server sends only IDs. A test checks that every statement ID has a non-empty text in both bundles and that no bundle key names a dimension.
- **Original wording.** The statements are written for Talvoro and reviewed with the pack's other `pt-BR` texts; none is copied from a commercial instrument. The instrument is open source, so its key is public: DISC is a self-report and can be steered by a candidate who reads the repository. This is one more reason why it never decides (P3).

### 6.2 `disc_calculator`

`ats_core::assessments::disc::calculate(answers: &[BlockAnswer; 24]) -> DiscVector` is pure and total over valid answer sets; validation of IDs happens before it.

1. **Raw counts.** For each dimension X: `most_X` and `least_X`, the number of blocks where the statement of dimension X was picked as most and as least. `r_X = most_X − least_X`, in −24 to 24.
2. **Shift.** `s_X = r_X + 24`, in 0 to 48. Because each block gives one most and one least, `s_D + s_I + s_S + s_C = 96` for every valid answer set.
3. **Barycentric normalization in hundredths.** The exact share is `q_X = 10,000 × s_X / 96`. Each `p_X` starts at `floor(q_X)`; the hundredths left over (`10,000 − Σ floor(q_X)`, 0 to 3) go one each to the dimensions with the largest remainders `10,000 × s_X mod 96`, ties broken in the order D, I, S, C (the largest remainder method). So `p_D + p_I + p_S + p_C = 10,000` exactly, and `|p_X − q_X| < 1` for each dimension.
4. **Normalizing the ideal profile.** `ats_core::assessments::disc::normalize(weights: [u32; 4]) -> Result<DiscVector, _>` applies step 3 to any four non-negative integers, each at most 10,000 and with a positive sum (`q_X = 10,000 × w_X / Σw`). The ideal profile operation (§7.2) stores its result.
5. **Distance.** `distance(p, ideal) -> u16` is the Euclidean distance in hundredths of a percentage point: `N = Σ (p_X − ideal_X)²` as an exact integer, `m = isqrt(N)`, and the result is `m + 1` when `N − m² > m`, else `m` (rounding half up without a floating-point value). It is 0 exactly when the two vectors are equal, symmetric, and at most 14,143 (√2 × 10,000).
6. **Incomplete answers.** A `disc` submission finalized with any block unanswered (the deadline passed) gets no vector (`disc_*` null); the staff view says it is incomplete. A partial profile is never computed.

The API shows each value as an integer in hundredths (`{ d: 2604, i: … }`); the pages format it with two decimals, so the four shown values always sum to `100.00`.

### 6.3 Properties and the reference sheet

- **Rust `proptest` (S1),** over arbitrary valid answer sets (each block any of its 12 ordered pairs of different statements) and arbitrary weight vectors: `p_D + p_I + p_S + p_C == 10,000`; each `p_X` within 0 to 10,000 and `|p_X − q_X| < 1` (checked in integers as `|96 × p_X − 10,000 × s_X| < 96`, and for `normalize` as `|Σw × p_X − 10,000 × w_X| < Σw`); the result is deterministic; `distance` is 0 exactly for equal vectors, symmetric, and at most 14,143; `normalize` of a vector that already sums to 10,000 returns it unchanged.
- **TypeScript `fast-check` (S1),** over the same generator: the TypeScript module `frontend/src/lib/disc.ts` (the same `calculate`, `normalize`, and `distance`, used by the ideal profile editor, §9 S4) gives four integers that sum to 10,000, and the four values formatted with two decimals sum to exactly `100.00` in decimal arithmetic.
- **The reference sheet (S1).** `crates/ats-core/tests/fixtures/disc_reference_v1.csv`, **100 rows**: an answer set (24 pairs of statement IDs), an ideal profile, and the expected `p_D`, `p_I`, `p_S`, `p_C`, and distance. Rows 1 to 12 are computed by hand, with the arithmetic in a `note` column: all D as most, all C as least, the balanced set (every dimension `s = 24`, so 2,500 each), each corner, the remainder ties, and the largest distance. Rows 13 to 100 are generated from a fixed seed by `frontend/scripts/disc-reference.ts` with the TypeScript module, an implementation independent of the Rust one. **Differential test:** the Rust calculator reproduces every row, and a `vitest` test reproduces every row with the TypeScript module. A change of the formula changes the sheet and the instrument version, never one implementation alone.

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `assessments.read` | unit | **new:** owner, admin, recruiter, hiring_manager. Reads templates (answer keys included), submissions, answers, scores, and DISC profiles. |
| `assessments.manage` | unit | **new:** owner, admin, recruiter. Creates, edits, and archives templates; sends, resends, and cancels assessments. |
| `jobs.manage` | unit | unchanged grants. Now also sets a job's ideal DISC profile. |

S1 adds both permissions to the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot. An organization-wide `admin` API key gets both. `interviewer` and `client_reviewer` (EE) get neither: a DISC profile and a candidate's answers are not for every viewer of the board.

### 7.2 Templates and the ideal profile (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/assessment-templates` | `assessments.read` | `?kind&include_archived&cursor&limit` (1 to 100, default 50) | `200 { items, next_cursor }`, newest first | |
| `POST …/assessment-templates` | `assessments.manage` | `{ kind, title, language?, instructions?, time_limit_minutes?, questions? }` | `201` template | `422` (including `assessment.compliance.*`, §5.1.2) |
| `GET …/assessment-templates/{template_id}` | `assessments.read` | — | `200` template | `404` |
| `PATCH …/assessment-templates/{template_id}` | `assessments.manage` | `{ title?, language?, instructions?, time_limit_minutes?, questions? }` | `200` template | `409 template-archived`, `422` (including `assessment.compliance.*`, §5.1.2) |
| `POST …/assessment-templates/{template_id}/archive` | `assessments.manage` | — | `200` template | |
| `GET …/assessment-instruments/talvoro-disc-v1` | `assessments.read` | — | `200 { id, blocks: [ { id, statements: [ { id, dimension } ] } ] }` | |
| `PUT …/jobs/{job_id}/ideal-disc-profile` | `jobs.manage` | `{ d, i, s, c }`, non-negative integers, each at most 10,000, positive sum | `200 { d, i, s, c }` normalized (§6.2 step 4) | `409 job-state-conflict` (`closed`, `filled`), `422` |
| `DELETE …/jobs/{job_id}/ideal-disc-profile` | `jobs.manage` | — | `204` | `409 job-state-conflict` |

- The template response is `{ id, kind, title, language, instructions, time_limit_minutes, instrument, questions, compliance, archived_at, created_by, created_at, updated_at }`, answer keys included (staff only). `compliance` is the guardrail's report (§5.1.2).
- The job response (`GET …/jobs/{job_id}`) gains `ideal_disc_vector` (null when unset) for readers who hold `assessments.read`, and null for every other reader; the public job API never carries it.
- Template edits change future sends only; a sent assessment keeps its `template_snapshot` (§5.2).
- `audit_logs`: `assessment.template_created`, `assessment.template_updated` (names of the changed fields, never their values), `assessment.template_archived`, and `job.ideal_disc_profile_changed`, IDs only.

### 7.3 Sending and reading results (CE, S2)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/applications/{application_id}/assessments` | `assessments.manage` | `{ template_id, time_limit_minutes?, passing_score?, advance_to_stage_id?, expires_in_days? }` | `201` submission (staff view) | `409 assessment-already-sent`, `409 application-held`, `409 template-archived`, `410 candidate-anonymized`, `422` (including `assessment.compliance.*`, §5.1.2) |
| `GET …/applications/{application_id}/assessments` | `assessments.read` | — | `200 { items }`, newest first | `404` |
| `GET …/assessment-submissions/{submission_id}` | `assessments.read` | — | `200` submission with `questions` and answers | `404` |
| `POST …/assessment-submissions/{submission_id}/resend` | `assessments.manage` | `{ expires_in_days? }` | `200` submission | `409 assessment-finalized`, `422` (`assessment.compliance.*`, §5.1.2) |
| `POST …/assessment-submissions/{submission_id}/cancel` | `assessments.manage` | — | `200` submission | `409 assessment-finalized` |

- **Sending** locks the candidate `FOR UPDATE` (checks `anonymized_at`), then the application `FOR SHARE` (A3), refuses a held application (`409 application-held`), copies the template into `template_snapshot`, runs the current guardrail rules of the unit's and the job's packs over that snapshot and refuses a `block` finding (`422`, `assessment.compliance.*`, §5.1.2), stores the digest of the candidate's current `email` as `recipient_email_sha256`, records the application's current stage as `invited_stage_id` and its most recent `stage_transitions` row as `invited_transition_id`, and in one transaction writes the submission with `invitation_email = 'pending'`, writes the `audit_logs` row, and enqueues the invitation email job with the transactional enqueue of ADR 0008 §2. A job in any status may receive an assessment, as moves are allowed in every status (pipeline spec §7.4).
- **Progression settings are checked at sending:** `passing_score` and `advance_to_stage_id` are both set or both absent; they are refused for a `disc` template and for a template with no scored question (`assessment.no_passing_score`); the target is an `active` stage of the same job that is not archived and comes after `invited_stage_id` in the board order, never `hired` or `rejected` (`assessment.target_not_forward`).
- **The staff view** (`AssessmentSubmission`) = `{ id, application_id, candidate: { id, full_name }, template: { id, title, kind }, status, invited_by, invited_at, expires_at, link_version, started_at, deadline_at, finalized_at, time_limit_minutes, invited_stage_id, passing_score, advance_to_stage_id, invitation_email, score: { earned_points, total_points, percent_hundredths } | null, knockout_flagged | null, passed | null, results_erased, progression: { outcome, transition_id } | null, disc: { d, i, s, c } | null, disc_incomplete, ideal_disc: { d, i, s, c } | null, disc_distance | null }`. `percent_hundredths` is `floor(10,000 × earned / total)`, for display only; `passed` is decided by the exact comparison of §5.2, and is null for an incomplete attempt (§7.7), so an empty attempt with a `passing_score` of 0 never reads as passed. `ideal_disc` is the job's current profile and `disc_distance` is computed at read time (§6.2 step 5), so changing the ideal profile changes the distance of every profile of the job at once. The candidate's fields pass through `PiiMasker`. After erasure, `results_erased` is true, `score`, `knockout_flagged`, `passed`, `disc`, and `disc_distance` are null, and `progression.outcome` is `erased` (§7.10).
- **The detail** adds `questions`: each snapshot question with its options, which were correct or disqualifying, the candidate's answer, and whether it earned its points; for `disc`, each block with the statements picked as most and least and their dimensions.
- **Resend** locks the candidate first, runs the guardrail check of a send over the stored snapshot (§5.1.2; a `block` finding gives `422` and changes nothing), adds 1 to `link_version` (every older link stops working at once, §7.5), writes the digest of the candidate's current `email` as `recipient_email_sha256`, may extend `expires_at` for an `invited` submission, and queues the email again. It is allowed while `invited` or `started`; a started deadline is never moved.
- **Cancel** ends an `invited` or `started` submission as `cancelled` (`cancel_reason = 'staff'`); its link stops working, no score is computed, and nothing moves.
- **The link is never shown to staff.** No staff response, export, log, or row carries the token or the link (§7.5).
- `audit_logs`: `assessment.sent`, `assessment.resent`, `assessment.cancelled`, `assessment.started`, `assessment.finalized` (with the status only: never the progression outcome, the score, or the flag, because `audit_logs` outlive erasure), `assessment.invitation_email_sent`, with `subject: { kind: "candidate", id }` and IDs only.

### 7.4 Submission states (CE, S2)

| From | To | When |
| :--- | :--- | :--- |
| — | `invited` | Sent by staff (§7.3) or by a `send_assessment` automation (§7.9). |
| `invited` | `started` | The candidate starts it (§7.5). |
| `invited` | `expired` | `expires_at` passes before a start. |
| `started` | `submitted` | The candidate submits before the deadline plus the tolerance. |
| `started` | `timed_out` | The deadline plus the tolerance passes without a submit; the server finalizes with the saved answers (§7.6). |
| `invited`, `started` | `cancelled` | Staff cancel it, or the candidate is erased (§7.10). |

`submitted`, `timed_out`, `expired`, and `cancelled` are final. A submission is **scored** when it ends `submitted` or `timed_out`: the score, the knockout flag, `passed`, the DISC vector, and the progression are computed once, in the finalizing transaction, from `template_snapshot` and the saved answers, and never again.

**The invitation email** is one email per send or resend, in the candidate's locale, from the pack template `assessments/invitation.<locale>.txt` of the business unit's pack with the placeholders `{organization_name}`, `{job_title}`, `{assessment_title}`, `{time_limit}`, `{expires_at}`, and `{link}`, through the shared `EmailSender`. It is delivered by the job `assessments.invitation_email` (`{ organization_id, submission_id }`: IDs only) with the guard, claim, send, and fenced result write of ADR 0008 §2 on the submission's claim columns: it skips (`invitation_email` stays as it is, nothing sent) when the submission is final or the candidate is erased, and at most 5 attempts. **The recipient is checked under the candidate lock.** The guard step takes the candidate `FOR SHARE` and sends only when the digest of the candidate's current `email` equals `recipient_email_sha256`; otherwise it ends the delivery as `recipient_changed` and sends nothing, so a staff resend is what reaches the corrected address. A correction also ends a `pending` or `sending` delivery itself (§7.5), so a delivery never sends after the address was corrected back. A correction committed after the claim cannot stop an email already handed to `EmailSender`, but that email's link is refused at verification (§7.5), so the old address never opens the assessment. The delivery guarantee of the pipeline spec §7.5 applies.

### 7.5 The runner API (CE, S2)

The candidate is not a user and has no portal session here: the link in the invitation email is the only credential, as the screening page of ATS-008 does it.

- **The link** is `/assessments/open#token=…`. **The token is derived, never stored:** `base64url(submission_id ‖ link_version ‖ HMAC-SHA256(ASSESSMENT_LINK_KEY, "assessment-link" ‖ submission_id ‖ link_version))`. The delivery job computes it when it builds the email and puts it only in the email; no row, response, export, or log carries it. A repeat of the same email (a retried delivery) carries the same link; a resend carries a new one and ends the old. `ASSESSMENT_LINK_KEY` is a required setting (32 bytes, the same on every API instance, checked at startup); rotating it ends every open link, which `docs/deployment` states (A1).
- **The page** reads the token from the fragment, removes it from the address bar and history at once, keeps it in the tab's `sessionStorage` so a reload resumes, and sends it only in the `Authorization: Assessment <token>` header, so it never reaches a log or a `Referer`.
- **Verification** recomputes the MAC in constant time, then, in the request's transaction and against the database clock (`clock_timestamp()`, A2), accepts the token only when its `link_version` is the submission's current one, the candidate is not anonymized, the SHA-256 of the candidate's current `email`, read with the candidate `FOR SHARE` in that transaction, equals `recipient_email_sha256` (so a `PATCH` that corrects the address ends the old link with its commit, A1), and the submission's status allows it:
  - `invited`: only while the database clock is before `expires_at`. An elapsed invitation is refused at once, whether or not the sweep (§7.6) has expired it yet;
  - `started`: accepted, so a late write reaches the rule of §7.6 and finalizes;
  - `submitted` or `timed_out`: only while the database clock is before the **cutoff of a final link**, `greatest(expires_at, finalized_at + 1 hour)`, so a reload right after the end still shows how it ended and the link then stops working;
  - `expired` or `cancelled`: never.

  **A correction ends every link and every started attempt.** The candidate update (`PATCH …/candidates/{candidate_id}`, candidates spec), when it changes the digest of the candidate's `email`, does all of this in its own transaction, under the candidate lock it already takes `FOR UPDATE`:
  - **A started attempt is cancelled, never scored.** Every `started` submission of the candidate becomes `cancelled` with `cancel_reason = 'recipient_changed'` and `finalized_at` set; its `answers` are cleared to `{}` and `answers_saved_at` to null; no score, flag, `passed`, DISC vector, or progression is computed, and nothing moves. The answers may be the old recipient's, not the candidate's, so they never reach a result. The finalization job, the sweep, and a late write then find a final row and do nothing (§7.6), and so does a submit. The `assessment.cancelled` audit row carries the reason. Staff who still want the result send the template again: the cancelled submission no longer holds the unique index (§5.2), so the send creates a new submission with a new link to the corrected address.
  - **Every link that can still work ends.** It adds 1 to `link_version` of every `invited` submission of the candidate, and of every `submitted` or `timed_out` one whose cutoff of a final link (above) has not passed by the database clock, and ends each `pending` or `sending` invitation delivery of these as `recipient_changed` (§7.4). An `invited` submission stays `invited`: no answer exists yet, and a resend sends a working link to the current address.

  So a link sent before a correction never works again, also when the address is later corrected back (A to B to A: the digest matches again, the version does not), for an open submission and for a final one before its cutoff alike; no delivery sends a link that no person sent; and no answer saved through the old link is ever scored. The digest check above stays as a second guard.

  Every other case, an unknown or malformed token included, gets the same `401 invalid-token` with the same body. No status change is needed for a link to stop working, so a refusal never depends on a worker having run.
- **Operations** (public, no `AuthContext`; `AssessmentContext` (A1) scopes each request to one submission; `Origin` checked on unsafe methods; 120 requests per IP per minute and 600 per submission per hour, `429 rate-limited`):

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/assessments/current` | — | `200 RunnerState` | `401 invalid-token` |
| `POST /v1/assessments/current/start` | `{ notice_version, notice_sha256 }` | `200 RunnerState` with the questions | `409 notice-changed`, `409 assessment-finalized`, `401` |
| `PUT /v1/assessments/current/answers/{item_id}` | `Answer` | `200 { saved_at, deadline_at, server_now, revision }` | `409 assessment-not-started`, `409 assessment-time-over`, `409 assessment-finalized`, `422`, `401` |
| `POST /v1/assessments/current/submit` | `{ answers?: { <item_id>: Answer } }` | `200 RunnerState` (status `submitted`) | `409 assessment-not-started`, `409 assessment-time-over`, `409 assessment-finalized`, `422`, `401` |

- **`RunnerState`** = `{ organization_name, business_unit_name, job_title, locale, status, assessment: { kind, title, instructions, time_limit_minutes, item_count, instrument }, notice: { version, sha256, text }, expires_at, started_at, deadline_at, server_now, items, answers }`. Before the start, `items` and `answers` are absent. After the start, `items` are the questions `{ id, type, prompt, options: [ { id, label } ] }` in the template's order, or the DISC blocks `{ id, statements: [ id ] }`; `answers` are the saved ones. After finalization, `items` and `answers` are absent and `status` says how it ended; **the runner never shows a score, a pass, or a flag** (P5). The notice is the pack template `assessments/notice.<locale>.txt` of the business unit's pack (version and hash as for privacy notices, consent spec §6.2): what the assessment measures, the time limit and how it is counted, that a passing score moves the application forward at once and that no result moves it back or rejects it, that a person reviews every result, and the portal address for the candidate's rights.
- **`Answer`** = `{ revision }` plus one of `{ option_id }` (`single_choice`), `{ option_ids }` (`multiple_choice`, 1 to 10, no duplicate), `{ text }` (`free_text`, at most 5,000 characters), or `{ most, least }` (a DISC block, two different statement IDs of that block). An answer to an unknown item, or of the wrong shape, gets `422`.
- **Item revisions order the saves.** `revision` is a positive integer the page raises by 1 for each change of an item; the saved answers in `RunnerState` carry theirs, so a reload goes on from the highest. The API keeps, per item, the answer with the highest revision: a save whose `revision` is greater than the stored one replaces it; a save with an equal or lower revision is answered `200` with the stored `revision` and changes nothing. The save response is `{ saved_at, deadline_at, server_now, revision }`. The submit's `answers` carry their revisions and follow the same rule item by item. So a delayed autosave delivered after a newer one never overwrites it, and the score reads the newest answer. The revision is part of the runner contract from S2 on.
- **The start** checks the notice the candidate saw against the current one (`409 notice-changed` with the current notice, as the consent spec §7.4 does), sets `started_at` and `deadline_at` from the server's clock, stores the notice version and hash, and, for a timed assessment, enqueues the finalization job for `deadline_at + 30 s` (A2), in one transaction. Starting an already started submission returns its state and changes nothing, so a reload never restarts the clock.
- **No answer key reaches the candidate (A6).** `RunnerState` and every runner response are built from their own types, which have no field for correctness, points, knockout, passing score, the progression target, or a DISC dimension. A test serializes every runner response for two templates that differ only in their answer keys, knockouts, points, and progression settings, and finds the bytes identical.

### 7.6 The server-side deadline (CE, S2)

- **The server's clock decides** (A2). `deadline_at` is fixed at the start (§7.5). An answer or a submit is accepted when the server receives it no later than `deadline_at + 30 s` (the network tolerance); the client's clock and any time the client sends are ignored.
- **A late write finalizes.** An answer or a submit received after `deadline_at + 30 s` gets `409 assessment-time-over`, stores nothing from that request, and finalizes the submission as `timed_out` with the answers saved before, in the same transaction.
- **Abandoned submissions finalize on time.** The finalization job `assessments.finalize` (`{ organization_id, submission_id }`) runs at `deadline_at + 30 s` and finalizes a still `started` submission as `timed_out`; it does nothing to a final one, a submission cancelled by a correction (§7.5) included. A sweep, scoped to one organization at a time like the retention sweeper, finalizes `started` submissions past `deadline_at + 30 s` and expires `invited` ones past `expires_at` that a lost job left, so no submission stays open more than 15 minutes past its end.
- **One finalization.** The submit, a late write, the job, and the sweep each lock the submission row (after the candidate and the application, A3) and finalize only a `started` row; of two that race, exactly one finalizes and the other sees a final status (test).
- **An untimed assessment** has `deadline_at = expires_at` and follows the same rules.
- **The page's countdown** shows `deadline_at − (server_now + the time elapsed on the page's monotonic clock since that response)`, so a wrong computer clock changes nothing. At zero the page submits the answers it holds once, shows that the time is over, and accepts no more input (§9 S5).

### 7.7 Scoring (CE, S2)

At finalization, from `template_snapshot` and the saved answers:

- **Points.** A `single_choice` question earns its points when the chosen option is the correct one; a `multiple_choice` question when the chosen set equals the set of correct options exactly (all or nothing). An unanswered question earns nothing. `total_points` is the sum of the points of every scored question, answered or not.
- **Knockout.** `knockout_flagged` is true when any saved answer to a knockout question chose a disqualifying option. A flag never moves, hides, or rejects the application (P2); it prevents the automatic progression (§7.8) and is shown to staff.
- **Passed.** `passed = earned_points × 100 ≥ passing_score × total_points`, in integers, when `passing_score` is set and the attempt is not incomplete (below). An incomplete attempt has `passed` null, so neither the staff view nor the export shows it as passed.
- **DISC.** `disc_calculator` over the 24 saved block answers when all 24 are saved; otherwise no vector (§6.2 step 6).
- **Free text** is stored for a person to read and never counts.
- **Answered.** A question is answered when the saved answers hold an answer for it at finalization. An attempt is **incomplete** when a knockout question is unanswered or no scored question is answered; that decides `passed` (above) and the `incomplete` outcome of §7.8.

### 7.8 Automatic stage progression (CE, S3)

When a submission with a `passing_score` is finalized (`submitted` or `timed_out`), the same transaction decides its `progression`. The rows are checked in order and the first that holds is the outcome; `advanced` is the outcome only when no row above it holds:

| Order | Outcome | When | Effect |
| :--- | :--- | :--- | :--- |
| 1 | `incomplete` | a knockout question is unanswered, or no scored question is answered (§7.7), whatever the score: an empty attempt never passes, not even with a `passing_score` of 0 | Nothing moves. |
| 2 | `knockout` | `knockout_flagged` | Nothing moves. |
| 3 | `not_passed` | `passed` is false | Nothing moves. |
| 4 | `stage_left` | the application's most recent `stage_transitions` row is not `invited_transition_id`: a person moved it out of `invited_stage_id`, whether or not it has returned there since | Nothing moves. |
| 5 | `target_unavailable` | the target stage was archived | Nothing moves. |
| 6 | `job_not_open` | `job.status <> 'open'`: `draft`, `pending_approval`, `closed`, or `filled` | Nothing moves. |
| 7 | `held` | the application's automations are held (pipeline spec §7.3) | Nothing moves. |
| 8 | `advanced` | none of the above | The application moves to `advance_to_stage_id`. |

The `progression` `CHECK` holds these eight values and `erased`, which only erasure writes (§7.10). **Leave and return.** An application sent the assessment in Screening, moved to Interview by a person, and moved back to Screening has a new transition into Screening, so its most recent transition is not `invited_transition_id` and the outcome is `stage_left`: a result earned in an earlier stay never moves a later one. A finalization never meets an anonymized candidate: it then writes nothing (§7.10).

- **The move is a normal stage move.** S3 calls the move function of the pipeline spec §7.4 (ATS-004 S1), never a copy, with the principal `{ kind: "assessment", id: <submission_id> }`: it writes the `stage_transitions` row, the candidate's activity, the `application.stage_moved` audit row, the target stage's automation runs and queued job (ADR 0008 §2), and, when the live board (ATS-004 S6) is on `main`, its event. A move function that refuses (`409 stage-conflict`, `409 pipeline-conflict`) gives `stage_left` or `target_unavailable` and rolls back nothing of the finalization.
- **Lock order.** Finalization locks the candidate, then the application `FOR UPDATE`, then the submission `FOR UPDATE`, then the job `FOR SHARE` and the target stage `FOR SHARE` (A3), and decides every outcome under those locks. So a person's move of the same application either commits first (`stage_left`) or waits for the finalization and then gets `409 stage-conflict` from its own `from_stage_id`.
- **Forward only, never to an end stage** (P2): the target is checked at sending (§7.3) and again at finalization.
- **Recorded.** `progression` and `progression_transition_id` are on the submission; the application's history shows the transition with `moved_by: { kind: "assessment", id }`, and the drawer names the assessment (§9 S6).
- **Provenance only for `assessments.read`.** Every reader of the application's history sees the transition (its stages and time): it is a stage move of the board. Its assessment provenance, the `moved_by` of kind `assessment`, the submission ID, and the link to the submission, is shown only to a reader who holds `assessments.read` in the unit. Every other reader (an `interviewer`, an EE `client_reviewer`, a masked view) gets `moved_by: { kind: "withheld", id: null }` in the application response's `history` and in every other place that shows the transition's principal, the live board event (ATS-004 S6) included, and the drawer shows the move with no mover. So a reader who may not see a result cannot infer it from who made the move.

### 7.9 The `send_assessment` stage-entry automation (CE, S3)

The pipeline spec's `Automation` (§7.5 there) gains a third type:

| `type` | Members | Effect |
| :--- | :--- | :--- |
| `send_assessment` | `id`, `template_id`, `passing_score?`, `advance_to_stage_id?`, `expires_in_days?` (1 to 30, default 7) | Sends the template to the application that entered the stage, as `POST …/applications/{application_id}/assessments` does, with `invited_by: { kind: "automation", id: <run_id> }`. |

- **Saved with the stage** (`PATCH …/jobs/{job_id}/stages/{stage_id}`, `jobs.manage`): the template is an active template of the job's unit; the progression settings follow §7.3, with the stage that holds the automation as `invited_stage_id`; at most one `send_assessment` per stage. Errors are `422 validation-failed` with `automation.*` codes.
- **One run per entry.** A move writes one `stage_automation_runs` row for it, like a `send_candidate_email` (§5.4 there). Held moves write none, so an unconfirmed application gets no assessment (pipeline spec §7.4).
- **The run completes in its guard transaction** (A4). It has no email of its own: under the locks of the guard step it creates the submission exactly as the staff operation does (which queues the invitation email, §7.4) with `automation_run_id` set to the run's ID, and ends the run `sent`; or it ends the run `skipped` with a new `outcome_code`: `stage_left` (as for any run), `candidate_erased`, `no_email`, `already_sent` (a live submission of that template exists), `template_archived`, or `compliance_blocked` (the snapshot has a `block` finding under the current rules of the unit's or the job's pack, §5.1.2). The unique `automation_run_id` makes a repeated delivery a no-op (test).
- S3's migration adds `send_assessment` to the run's type `CHECK` where one exists and `already_sent`, `template_archived`, and `compliance_blocked` to the `outcome_code` `CHECK`; nothing else of ATS-004's tables changes.

### 7.10 Candidate data (CE, S2)

- **Provider.** S2 registers a `CandidateDataProvider` (consent spec §7.6, ADR 0004 §7) claiming `assessment_submissions`. The schema test of unclaimed `candidate_id` tables passes.
- **Export.** An `assessments` section: for each submission, the assessment's title and kind, the job, the times, the status, the questions as asked (prompt and option labels only) with the candidate's answers, the score, `passed`, the knockout flag, the DISC vector, and the progression outcome. It holds **no answer key and no per-question result**: no correct or disqualifying option, no points of a question, no mark of which answer earned points. A template is sent to many candidates, often while others are still taking it, so a key in one export would reach the next candidate (P6). The export is built from its own type, which has no field for a key, as the runner's types are (A6).
- **No single question's result.** When a result member would be the result of one question, the export leaves it out. The rule counts the questions that **contributed**, the ones answered at finalization (§7.7), not the questions of the snapshot, because an unanswered question earns nothing and flags nothing: a snapshot with five scored questions of which the candidate answered one has a score that is that one answer's result. So a submission with exactly one answered scored question gets no `earned_points`, `total_points`, or `passed`, and a submission with exactly one answered knockout question gets no knockout flag. The progression outcome follows the same rule, and more strictly: rows 4 to 7 of §7.8 are reached only after the score and knockout checks have passed, so `stage_left`, `target_unavailable`, `job_not_open`, and `held` tell the candidate the one answer was right as surely as `advanced` does. For a submission with exactly one answered scored question or exactly one answered knockout question, the export keeps an outcome of `incomplete` or `erased`, which no answer key decides, and leaves out every other outcome. With no answered scored question, the score is zero whatever the key is and the outcome is `incomplete` (§7.8), so nothing of a key shows. The candidate keeps their own answers and the rest of the section either way, and the staff view is unchanged. The rule reads the stored answers and the snapshot, so it holds for every template; it refuses no template at save. **Limit:** with two or more answered scored questions, an extreme score (all or none of the points) still tells the candidate which of their own answers earned points. That is the candidate's own result, which P6 keeps in the export; question pools and per-candidate selection, which would protect a key from it, are Phase 2 (§12). **Residual:** the candidate's own stage in the application still shows whether a move happened; the start notice already tells the candidate that a passing score moves the application forward at once (§7.5).
- **Erasure** takes the candidate lock first (ADR 0004 §1), sets every `invited` and `started` submission of the candidate to `cancelled` with `cancel_reason = 'candidate_erased'`, and on every submission clears `answers`, `recipient_email_sha256`, and the result: `earned_points`, `total_points`, `passed`, `knockout_flagged`, and the DISC vector, and sets `results_erased_at`. A score and a DISC vector are an evaluation of the person, and a DISC vector is a behavioural profile, so neither outlives the erasure. It sets `progression` to `erased` on every submission that has an outcome, whatever the outcome was: `not_passed`, `knockout`, and `incomplete` are an evaluation of the person, and one neutral value for all eight keeps the others from telling them apart. It keeps the status, the times, and `progression_transition_id`, which describe what happened to the application, not the person; the transition stays in the application's history as every stage move does (pipeline spec). No `audit_logs` row of this epic carries an outcome, a score, or a flag (§7.3), so nothing of the result outlives erasure there. An erased candidate's link gets `401` (§7.5). A save or a finalization that holds the candidate lock first either commits before erasure, and its answers are then cleared, or sees the candidate anonymized and writes nothing (test with a canary answer).

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Templates, the runner, the server-side deadline, scoring, the DISC engine, automatic progression, and every page of this epic | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/` |

No requirement needs the Enterprise Edition. `client_reviewer` (EE) holds neither `assessments.read` nor `assessments.manage` (§7.1), so it gets `403` on every staff operation of this epic, and the drawer shows it no assessment. The edition parity transcript gains a template created and an assessment sent (S2).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → (S2, S4) → (S3, S5) → S6**. Backend engineers take S1, S2, and S3; the frontend engineer takes S4 as soon as S1 is merged, S5 as soon as S2 is merged, and S6 last. S4 and S5 do not wait for S3, the last backend slice.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1 Templates, the DISC engine, and the ideal profile (the staff API contract) | ATS-003 S2b (`talvoro-b2l`: knockout rule scopes, `FieldKind`, knockout vectors); ATS-003 S1 and ATS-001 are on `main` | — |
| S2 Sending, the runner API, the server-side deadline, and scoring (the runner contract) | S1; ATS-004 S1 (applications, the move function); ATS-004 S2 (the transactional enqueue); ATS-001 S8a1 (the guarded `TenantTx`) | the ADR's A1, A2, A3, A6 |
| S3 Automatic stage progression and the `send_assessment` automation | S2; ATS-004 S2 (automation types and the run worker) | the ADR's A3, A4 |
| S4 Template library and the ideal DISC profile (frontend) | S1 | — |
| S5 The public assessment runner (frontend) | S2 | — |
| S6 Sending, results, and the DISC radar chart in the application drawer (frontend) | S2, S3, S4, S5; ATS-004 S4 (the drawer and the stage settings) | — |

**Security-sensitive.** S2 adds a public, token-authenticated surface (the runner) and S3 adds a move that no person requested. This spec gets its adversarial pass on the spec pull request, and both slices' pull requests are reviewed as `high` risk or above.

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-004 S1 to S8, ATS-005 S1 to S5, ATS-006, ATS-007, ATS-008, ATS-020, ATS-001 S8a, ATS-002 S8 and S10, ATS-003 S3, S4, S6, S7 |
| :--- | :--- |
| S1 | Tables: `jobs` (the `ideal_disc_vector` column), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-003 S3, ATS-004 S1 and S3, ATS-008 S1a add permissions), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the job response in `crates/ats-core/src/jobs/` and `crates/ats-api/src/routes/jobs.rs`, the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`, `tenant_isolation.rs`), the route coverage test (`auth_coverage.rs`), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, `frontend/package.json` and `frontend/pnpm-lock.yaml` (adds `fast-check` as a development dependency), `frontend/src/locales/en-US.json` and `pt-BR.json` (the DISC statements), the guardrail (`crates/ats-core/src/jobs/guardrail.rs` and its rule sets; S1 adds the public `JobGuardrail::check_text` of §5.1.2 and changes nothing else; ATS-003 owns it, ATS-003 S2b changes it before S1, and ATS-007 and ATS-012 call `check_text`), a new file in `migrations/`. |
| S2 | Tables: `applications`, `candidates` (locks only; no change), `audit_logs`. Files: the candidate update route and its core function (`crates/ats-api/src/routes/candidates.rs`, `crates/ats-core/src/candidates/`; S2 adds the `link_version` raise of §7.5 to the email correction and changes nothing else of it), the provider list (`crates/ats-core/src/privacy/registry.rs`; ATS-004 S1 and S3, ATS-005 S2, ATS-008 S1b), `crates/ats-workers/src/lib.rs` (ATS-004 S2 and S6, ATS-005, ATS-008 add jobs), the public route allowlist and `Origin` checks in `crates/ats-api/` (ATS-005 S2, ATS-008 S4 add public routes), the per-IP rate limit counters (ADR 0003 §2), the country pack directories (`crates/ats-core/src/country_packs/<pack>/assessments/`; ATS-008 adds `messaging/` beside it), the configuration (`ASSESSMENT_LINK_KEY`), `docs/deployment/`, the cross-tenant proptest harness, the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S3 | Tables: `stage_transitions` (the `moved_by` kind `assessment`; ATS-005 S2 adds the kind `candidate` to the same `CHECK`), `stage_automation_runs` (the type and `outcome_code` `CHECK`s; ATS-004 S2 creates it). Files: the pipeline move function and the principal type in `crates/ats-core/src/pipeline/` (ATS-004 S1, S6, ATS-005 S2), the automation types and their validation (ATS-004 S2), the stage-entry worker (`pipeline.stage_entry`, ATS-004 S2), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S4 | Files: the router tree (`frontend/src/routes/_app/settings/`, `frontend/src/routes/_app/jobs/$jobId.tsx`; ATS-003 S6 and S7, ATS-020 S4 change the job page), the settings sub-nav, the locale bundles. |
| S5 | Files: a new public route tree `frontend/src/routes/assessments/`, the public layout (ATS-005 S4 and S5, ATS-008 S4 add public pages), the locale bundles. |
| S6 | Files: the application drawer and the stage settings automation editor (ATS-004 S4 and S5, ATS-005 S5, ATS-008 S5, ATS-006 S5 change the drawer), the locale bundles. |

### S1. Templates, the DISC engine, and the ideal profile (backend; full gate)

Depends on: ATS-003 S2b (`talvoro-b2l`, §11.4); everything else is on `main`. Waits for: no ADR (§6 states the numerics; the ADR records them as A5). Its pull request carries no spec change; this spec's PR added the `FEATURE_MAP.md` rows and the `GLOSSARY.md` entries.

1. Migration adds `assessment_templates` (§5.1) under forced row-level security with the `tenant_isolation` policy and `CHECK` constraints on every closed set, and `jobs.ideal_disc_vector` (§5.3) with its sum `CHECK`; the schema test passes.
2. The template operations of §7.2 with every rule of §5.1.1, each refused case a `422` with its `assessment.*` code (tests per rule); a `technical` template without a time limit, a knockout in a `technical` template, and a scored question without a correct option are refused; `kind` cannot change; an archived template cannot be edited.
3. **The legal guardrail on templates** (§5.1.2), on create and `PATCH`: per pack (`generic`, `us`, `eu`, `br`) and per language (`en-US`, `pt-BR`), "Are you pregnant?" and its Portuguese are refused with `422` and `assessment.compliance.generic.knockout.pregnancy` at the right `pointer`, `start`, and `end`, as a knockout question, as a scored question, as an unscored question, and as an option label; a neutral question ("Which HTTP method is idempotent?") is saved with no finding; a `warn` (for example "Are you at least 18 years old?", `generic.knockout.age_bound`) is saved and returned in `compliance`; a `block` phrase in the title or the instructions is refused; **the instructions under the knockout rules:** the same knockout vector ("Are you pregnant?") as a prompt and as a sentence of the `instructions` is refused in each place with the same knockout code, at `/questions/<i>/prompt` and at `/instructions`; **the title under the knockout rules:** the same vector as the `title` is refused with the same knockout code at `/title`; the report is identical for the three question roles (test); a template stored before a rule existed shows the rule's finding on read and cannot be saved again until it is fixed. The tests reuse the job guardrail's committed knockout vectors (ATS-003 S2b) as prompts. **`JobGuardrail::check_text`** (§5.1.2) is public in `ats-core` with the signature stated there: unit tests per `FieldKind` (a knockout vector gives its knockout finding with `KnockoutQuestion` and none with `Text`; a phrase of scope `all` gives its finding with both), `start` and `end` within the text, no finding from the pay rule for any text; the job guardrail's committed vectors give the same report as before.
4. `INSTRUMENT_V1` (§6.1) and `GET …/assessment-instruments/talvoro-disc-v1`; the 96 statements in `en-US` and `pt-BR` in the locale bundles; a test checks 24 blocks, one statement of each dimension per block, unique IDs, a translation of every statement in both bundles, and that no two consecutive blocks share an order of dimensions.
5. **`disc_calculator`** (§6.2): `calculate`, `normalize`, `distance`, pure, in `ats-core`, with no LLM dependency and no floating-point value. **`proptest`** with every property of §6.3, including `p_D + p_I + p_S + p_C == 10,000` for every valid answer set.
6. **TypeScript twin and `fast-check`:** `frontend/src/lib/disc.ts` with the same three functions, and a `vitest` property test with `fast-check` (new development dependency, MIT) proving four integers summing to 10,000 and values summing to exactly `100.00` once formatted, for every valid answer set and weight vector.
7. **Reference sheet and differential test** (§6.3): the 100-row `disc_reference_v1.csv`, rows 1 to 12 computed by hand with their arithmetic, rows 13 to 100 generated by `frontend/scripts/disc-reference.ts` from a fixed seed; the Rust calculator and the TypeScript module each reproduce every row.
8. The ideal profile operations: `PUT` normalizes (test: `{3, 1, 1, 1}` gives `{5000, 1667, 1667, 1666}`), refuses all zeros, a negative value, and a value above 10,000 with `422`, and refuses a `closed` or `filled` job with `409`; `DELETE` clears it; the job response carries it only for readers with `assessments.read`, and the public job API never does (test).
9. `assessments.read` and `assessments.manage` join the role matrix per §7.1 (snapshot, `GET /v1/roles`, the multi-tenant spec table); an interviewer and an EE `client_reviewer` get `403` on every operation of §7.2; an organization-wide admin key and a recruiter's unit key can create templates; a unit key works only in its unit.
10. `audit_logs` rows of §7.2 with IDs only (canary test: a template title and a question prompt never appear in `audit_logs`).
11. **Proptest, zero cross-tenant access:** the harness covers the new table and every new operation, with foreign organization, unit, template, and job IDs in the path and the body.

### S2. Sending, the runner API, the server-side deadline, and scoring (backend; full gate)

Depends on: S1, ATS-004 S1, ATS-004 S2, ATS-001 S8a1 (§11.4). Waits for: the ADR's A1, A2, A3, A6. A public token-authenticated surface: its pull request gets the adversarial review.

1. Migration adds `assessment_submissions` (§5.2) under forced row-level security with its composite foreign keys, the unique partial index of one live submission per template, the unique `automation_run_id`, and `CHECK` constraints on every closed set and on the column pairs of §5.2; the provider of §7.10 claims it; the schema test passes.
2. The operations of §7.3: sending with the snapshot, `invited_stage_id`, `invited_transition_id` (the application's most recent transition), the progression settings checks (a `disc` template, a template without a scored question, a target before or equal to the current stage, `hired`, `rejected`, an archived stage, and a stage of another job are refused), `409 assessment-already-sent` with the existing ID, `409 application-held` for a held application, `409 template-archived`, `410` for an anonymized candidate; **the guardrail at send** (§5.1.2): a template stored with no finding, then given a `block` finding by a rule added through a test rule set, is still readable and gets `422` with `assessment.compliance.<rule_id>` at its pointer on a manual send, in `en-US` and in `pt-BR` (one template of each language), and nothing is written; **a resend after a rule update**: an `invited` submission whose snapshot a test rule set gives a `block` finding gets `422` on resend, and its `link_version`, `expires_at`, and link are unchanged; **the job's own pack**: a template of a `br` unit with a phrase that only the `us` pack blocks is saved and sends for a job in Brazil, and gets `422` on a send and on a resend for a job whose `location_country_code` is `US`; **the instructions at send and resend:** a template whose prompt, or whose `instructions`, carries a knockout vector that a test rule set adds after it was saved gets `422` with the knockout code at `/questions/<i>/prompt` or at `/instructions` on a manual send and on a resend; **the title at send and resend:** a template whose `title` carries that vector gets `422` with the same knockout code at `/title` on a manual send and on a resend; resend and cancel with their other rules; the staff view and the detail with `PiiMasker` on the candidate (EE test: a `client_reviewer` gets `403`).
3. **The invitation email** (§7.4): one email per send and per resend, in the candidate's locale, from the pack template, through `EmailSender` (Mailpit integration test: the link opens the runner; a retried delivery sends the same link; a resend's link works and the old one gets `401`); the claim, skips, and at most 5 attempts of ADR 0008 §2 (tests with a failing `RecordingEmailSender`). **Email correction:** after a `PATCH` of the candidate's `email`, the link sent to the old address gets `401` at once, with the workers stopped; a delivery that is claimed but not yet sent when the correction commits sends nothing and ends `recipient_changed`; a delivery whose email was handed to `EmailSender` before the correction commits (test hook between the send and the result write) still yields a link that gets `401`; a resend after the correction emails the new address, and its link works. **Corrected back:** after a correction from A to B and back to A, the link first sent to A gets `401`, the first send's delivery, if still `pending`, ends `recipient_changed` and sends nothing, and a resend emails A a new link that works; **a final link corrected back before its cutoff:** a `submitted` submission whose candidate is corrected from A to B and back to A within the cutoff of a final link gets a new `link_version`, and the link first sent to A gets `401` (a correction after the cutoff changes nothing a link could use). **A started attempt at a correction** (tests with the injectable clock and the workers stopped, then started): a `started` submission with saved answers whose candidate's `email` is corrected becomes `cancelled` with `cancel_reason = 'recipient_changed'`, `answers` `{}`, and no score, flag, `passed`, or `progression`; then (a) the finalization job run at `deadline_at + 30 s`, (b) the sweep run past `deadline_at + 30 s`, and (c) a late answer and a submit through the old link each finalize nothing, score nothing, and move nothing (the link gets `401`); (d) a resend of the cancelled submission is refused like any resend of a final one, and a new send of the same template to the same application creates a new submission whose link, emailed to the corrected address, works; a passing set of answers saved before the correction never advances the application.
4. **The link is never stored or shown:** a test sends an assessment, delivers its email, and searches every row of every table, every staff response (submission, detail, export), and the captured logs for the token and the link; none contains them, and the sent email does. The API refuses to start without `ASSESSMENT_LINK_KEY`.
5. **The runner operations** of §7.5: the same `401 invalid-token` body for an unknown, malformed, older-version, cancelled, expired, corrected-email, corrected-back-email, and erased-candidate token (one test over all eight); **item revisions**: two saves of one item delivered in reverse order (revision 2, then revision 1) keep revision 2, the second gets `200` with `revision: 2` and changes nothing, and the finalized score reads the revision 2 answer; a submit carrying an older revision of an item keeps the newer saved one; **clock-based expiry at verification, with the finalization workers and the sweep stopped** (injectable database clock): an `invited` submission whose `expires_at` has passed but whose status is still `invited` gets `401`; a `submitted` submission's link works until `greatest(expires_at, finalized_at + 1 hour)` and gets `401` one microsecond after; a `started` submission past `expires_at` but before its deadline still accepts answers; the MAC compared in constant time (a source test fails on `==` or `!=` between MAC values in the module); `Origin` on every unsafe method; the per-IP and per-submission limits; a token of one organization never reads another's submission (the cross-tenant harness gains a token principal).
6. **The start** with the notice check (`409 notice-changed`), times from the server's clock, the notice version and hash stored, the finalization job enqueued in the same transaction; a second start changes nothing (test).
7. **No answer key reaches the candidate:** the byte-identical serialization test of §7.5 over every runner response; a source test fails if a runner response type has a field named `correct`, `points`, `knockout`, `disqualifying_option_ids`, `passing_score`, `advance_to_stage_id`, or `dimension`.
8. **The server-side deadline (tests with the injectable clock):** an answer at `deadline_at + 30 s` is accepted and one at `deadline_at + 30 s + 1 µs` gets `409 assessment-time-over`, stores nothing from that request, and finalizes as `timed_out` with the earlier answers; a time sent by the client changes nothing; the finalization job finalizes an abandoned submission at `deadline_at + 30 s` and leaves a submitted one alone; the sweep finalizes a submission whose job was lost and expires an `invited` one past `expires_at`; an untimed assessment ends at `expires_at`. **Races (tests with two connections, both orders forced):** a submit and the finalization job, and a late answer and a submit, each give exactly one finalization.
9. **Scoring** (§7.7): a proptest over arbitrary templates and answer sets compares `earned_points`, `total_points`, `knockout_flagged`, and `passed` with a reference model, including all-or-nothing `multiple_choice`, unanswered questions, and the boundary `earned × 100 = passing × total` (passes); a complete DISC submission stores the vector of the calculator, and an incomplete one stores none.
10. **Candidate data** (§7.10): the export section with the questions as asked, the answers, the score, `passed`, the knockout flag, and the DISC vector, and no key: a test sends one template to two candidates whose windows overlap, finalizes the first, and checks that the first one's export holds no correct or disqualifying option, no per-question points, and no per-question result, so nothing in it tells the second the key; with the same overlapping attempts, a template with exactly one scored question gives an export with the answers and no `earned_points`, `total_points`, or `passed`, a template with exactly one knockout question gives no knockout flag, each of the two gives no progression outcome other than `incomplete` or `erased`, and a template with two of each gives every member. **Answered questions count, not the snapshot:** a template with three scored and two knockout questions is sent to two candidates; while the second candidate's attempt is `started`, the first candidate's attempt is finalized with exactly one scored question answered (both knockouts answered), and the candidate's assembled portal export (consent spec, every provider's section) holds the answers and no `earned_points`, `total_points`, `passed`, or progression outcome other than `incomplete` or `erased`; a second attempt with two scored questions and one of the two knockout questions answered gives no knockout flag (its outcome is `incomplete`, which stays); an attempt with two scored questions and both knockouts answered gives every member. **The whole section is compared:** for a one-scored-question template and for a one-knockout-question template, two candidates with overlapping windows, the same times from the injectable clock, and different answers to that question, one passing and one failing (for the knockout template, one not disqualifying and one disqualifying), with the job closed in both (so the passing attempt ends `job_not_open` and the failing one `not_passed` or `knockout`), get `assessments` sections that are byte-identical except for the answer values themselves; a source test fails if the export type has a field named as in criterion 7. Erasure cancels open submissions and, on every submission, clears `answers`, `earned_points`, `total_points`, `passed`, `knockout_flagged`, and the DISC vector and sets `results_erased_at`, keeping the status and the times: a test reads the stored row and the staff view and detail after erasure (`results_erased: true`, every result field null) for a submitted questionnaire and a complete DISC submission, and finds no `assessment.finalized` row with anything but the status. The link then gets `401`; the erasure race with a canary answer leaves no canary after erasure commits.
11. `audit_logs` rows of §7.3 with IDs only (canary over answers and prompts). The edition parity transcript gains a template created and an assessment sent.
12. **Proptest, zero cross-tenant access** covers the new table and every new staff operation; `docs/deployment` states `ASSESSMENT_LINK_KEY`, its rotation, and the email delivery guarantee.

### S3. Automatic stage progression and the `send_assessment` automation (backend; full gate)

Depends on: S2, ATS-004 S2 (§11.4). Waits for: the ADR's A3, A4. A move no person requested: its pull request gets the adversarial review.

1. **Progression** (§7.8): a finalization with `passed` and no flag moves the application through the pipeline move function in the same transaction, with `moved_by: { kind: "assessment", id }`, one `stage_transitions` row, the candidate's activity, the `application.stage_moved` audit row, and the target stage's automation runs and queued job (test with a `send_candidate_email` on the target: the email goes out once); `progression_transition_id` names the transition.
2. Each other outcome of §7.8 moves nothing and is recorded (one test per outcome: `incomplete`, `knockout`, `not_passed`, `stage_left`, `target_unavailable`, `job_not_open`, `held`). **`job_not_open`** for each status other than `open`: `draft`, `pending_approval`, `closed`, `filled`, and a job unpublished to `draft` and submitted again for approval while the assessment is open (`pending_approval` at finalization). **Erasure of each outcome:** for each of the eight outcomes, erasing the candidate leaves `progression = 'erased'`, the staff view and detail show `erased`, and no `audit_logs` row of the submission names the outcome. **`incomplete`:** a questionnaire whose knockout question is unanswered and whose scored questions all earn their points gives `incomplete`; an empty attempt that times out with a `passing_score` of 0 gives `incomplete`, not `advanced`, and its staff view and detail show `passed: null` with `progression.outcome: "incomplete"` (the `CHECK` refuses a stored `passed` with `incomplete`). **Leave and return:** an application moved out of `invited_stage_id` and back before the submit gives `stage_left`, not `advanced`. A proptest over the order of §7.8 checks that the first row that holds is the outcome; a `disc` submission never moves anything; no outcome moves an application backwards or to `hired` or `rejected` (a proptest over arbitrary pipelines, settings, stage changes, and results: the application's stage after finalization is either unchanged or `advance_to_stage_id`, and only when every condition of `advanced` holds).
3. **Races (tests with two connections, both orders forced):** a person's move of the application and the finalization: either the person's move commits first and the outcome is `stage_left`, or the finalization moves first and the person's move gets `409 stage-conflict`; never two transitions from the same stage. An archive of the target stage and the finalization: never an application in an archived stage. A rollback of the finalization (test hook) leaves no transition, no run, and the submission `started`.
4. The migration adds the kind `assessment` to the `moved_by` `CHECK` of `stage_transitions`, and `send_assessment`, `already_sent`, `template_archived`, and `compliance_blocked` to the `CHECK`s of `stage_automation_runs`; the append-only triggers and grants of `stage_transitions` are unchanged (test).
5. **`send_assessment`** (§7.9): validated when the stage is saved (an archived template, a template of another unit, a `disc` with a passing score, a target not after the stage, two per stage are refused); a move into the stage creates one submission and queues one invitation email, with `invited_by: { kind: "automation", id }`; a second delivery of the same run creates nothing (unique `automation_run_id`); a candidate who already has a live submission of the template gives `skipped already_sent`; an archived template gives `skipped template_archived`; a template stored before a test rule set gave it a `block` finding gives `skipped compliance_blocked` and no submission, in `en-US` and in `pt-BR`, while the template stays readable; a template of a `br` unit with a phrase only the `us` pack blocks gives `skipped compliance_blocked` on a stage of a job in the United States; a template whose `instructions` carry a knockout vector that a test rule set adds after it was saved gives `skipped compliance_blocked`, as the same vector in a prompt does, and so does the same vector in the `title`; for each, the check the run's guard step runs (a unit test of its core function) reports the same knockout code at the same pointer as the save, the manual send, and the resend; a held move creates nothing (test).
6. The application response's `history` shows the transition's principal `{ kind: "assessment", id }` to a reader with `assessments.read`, and the submission is reachable from it; **masked readers** (§7.8): an `interviewer` and an EE `client_reviewer` with a masked view get the same transition with `moved_by: { kind: "withheld", id: null }` and no submission ID anywhere in the response (test over the serialized response); the board, when the live board is on `main`, receives the move's event like any move (test only when ATS-004 S6 is merged; otherwise the move function's own tests cover it).
7. **Journey test (API):** a job with a stage "Technical test" carrying a `send_assessment` (passing score 70, advance to Interview); two applications are moved into it; the first candidate opens the emailed link, starts, answers to 80% and submits, and the application is in Interview with its transition; the second answers to 60% and stays, with `not_passed`; neither is rejected.

### S4. Template library and the ideal DISC profile (frontend)

Depends on: S1.

1. `/settings/assessments` (in the settings sub-nav, `assessments.read`): the unit's templates with kind, title, time limit, and question count, filters by kind, and archived templates behind a toggle.
2. The template editor (`assessments.manage`): title, instructions, time limit (required for a technical test); questions of the three types, with options, the correct option or options, points, and, in a questionnaire, the knockout setting; reordering by buttons and by keyboard; the server's `assessment.*` codes shown as translated messages on their fields; the guardrail's findings (§5.1.2) highlighted in their field at `start` to `end`, a `block` as an error that keeps the template unsaved and a `warn` as a notice with its legal reference, and a standing note that the check finds wording, not meaning, so the author stays responsible for every question. A DISC template shows the instrument's blocks read-only in the page locale.
3. **The ideal DISC profile** on the job page (`/jobs/{job_id}`, `jobs.manage` to edit, `assessments.read` to see): four inputs, a live preview of the normalized values with `frontend/src/lib/disc.ts`, saved through `PUT` and cleared through `DELETE`; the values shown are the server's response.
4. **The DISC radar chart component** (`DiscRadarChart`): an SVG drawn by the app (no chart library) with four axes D, I, S, C, one polygon per profile (here the ideal), semantic tokens only, a legend, and a table with the four values to two decimals as its accessible alternative; used again in S6.
5. Every interactive element has a deterministic `data-testid` (REL-07); keyboard reachable; semantic tokens only.
6. Playwright E2E (`frontend/e2e/assessment-templates.spec.ts`): a recruiter creates a technical test with a time limit and three questions, a questionnaire with a knockout question, and a DISC template; edits one, archives another, and finds it behind the toggle; sets a job's ideal profile to `3, 1, 1, 1`, sees `50.00`, `16.67`, `16.67`, `16.66` and the radar chart with one polygon whose vertices match the values (asserted on the SVG's data attributes); an interviewer sees no settings entry. In `en-US` and `pt-BR`, Light and Dark.

### S5. The public assessment runner (frontend)

Depends on: S2.

1. `/assessments/open#token=…` (public, outside the app shell, in the candidate's locale): reads the token from the fragment, removes it from the address bar and history at once, keeps it in `sessionStorage`, and sends it only in the `Authorization: Assessment` header; an invalid link shows one translated message for every case.
2. **Before the start:** the organization, the job, the assessment's title, instructions, and time limit, and the notice; one "Start" action that sends the notice version and hash; `409 notice-changed` shows the new notice.
3. **The questions:** one question per screen with a progress count, previous and next, and a question list to jump; single choice, multiple choice, and free text; each answer is saved when given (`PUT`) with the item's next revision (§7.5), with a visible saved state and a retry on failure that resends the same revision; a reload resumes at the same place with the saved answers and the same remaining time.
4. **DISC:** each block shows its four statements from the locale bundle; the candidate picks one "Most like me" and a different "Least like me" with the mouse or the keyboard alone.
5. **The countdown** (§7.6): the remaining time from `deadline_at`, `server_now`, and the monotonic clock, as minutes and seconds, announced to screen readers at 5 minutes and 1 minute (an `aria-live` region), with a visible warning in the last minute; at zero the page submits once, shows "Time is over", and accepts no more input; `409 assessment-time-over` shows the same.
6. **The end:** a confirmation before submitting that names unanswered questions; after the submit, a thank-you page with no score, pass, or flag (P5).
7. Deterministic `data-testid`s (REL-07), semantic tokens only, keyboard reachable, usable on a mobile viewport.
8. Playwright E2E (`frontend/e2e/assessment-runner.spec.ts`), **with Playwright's clock control and no `sleep`:** a technical test with a 2-minute limit is sent through the API and its link read from Mailpit; the candidate opens it, starts, and sees the countdown at `2:00` falling as the browser clock is advanced; answers two questions, reloads, and sees both answers and the remaining time continue, not restart; advancing the clock past zero submits the answers and shows "Time is over". A submission whose start the test sets in the past through the test database opens on "Time is over", and a direct `PUT` with its token gets `409 assessment-time-over`. A DISC assessment is completed with the keyboard alone. A changed link shows the invalid-link message. In `en-US` and `pt-BR`, Light and Dark.

### S6. Sending, results, and the DISC radar chart in the application drawer (frontend)

Depends on: S2, S3, S4, S5, ATS-004 S4.

1. The application drawer gains an **Assessments** section (`assessments.read`): each submission with its template, status, times, invitation email state, score as earned of total points and a percentage, `passed`, the knockout flag ("Knockout answer: a person decides"), and the progression outcome, translated; resend and cancel (`assessments.manage`) with confirmation.
2. **"Send assessment"** (`assessments.manage`): template, optional extra time, optional passing score and target stage (only stages after the current one are offered; none for a DISC template), and expiry; the server's codes translated (`application-held`, `assessment-already-sent` with a link to the existing submission).
3. **The detail:** every question with the candidate's answer, the correct options, the points earned, and the free-text answers to read; for DISC, the blocks with most and least.
4. **The candidate's DISC radar chart** (the S4 component): the candidate's profile and, when the job has one, the ideal profile as a second polygon, the four values of each to two decimals (summing to `100.00`), the distance, and a fixed note that a DISC profile is a self-report that informs and never decides; an incomplete profile says so and draws nothing.
5. The application history names an automatic move as made by the assessment, with a link to its submission, for a reader with `assessments.read`; for a `withheld` principal (§7.8) it shows the move with no mover and no link (component test with a `client_reviewer` response).
6. The stage settings' automation editor (ATS-004 S4) gains `send_assessment`: template, passing score and target stage, expiry.
7. Playwright E2E (`frontend/e2e/assessment-results.spec.ts`): a recruiter gives the stage after Screening a `send_assessment` with a passing score of 70 and Interview as target; moves two cards into it; each candidate opens their Mailpit link in another browser context; the first passes and, back on the board, the card is in Interview with "moved by assessment" in its history; the second fails and stays, with no rejection; a DISC assessment sent from the drawer is completed, and the drawer draws the candidate's and the job's ideal polygons, the values sum to `100.00`, and the distance is shown. Zero console errors. In `en-US` and `pt-BR`, Light and Dark.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. S1 adds `fast-check` (MIT) as a development dependency of `frontend/`; any other new dependency goes to the CTO before it lands.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- `proptest`: `D + I + S + C = 10,000` hundredths for every valid answer set, the bounds and closeness of normalization, and the distance (S1); zero cross-tenant access (S1, S2); scoring against a reference model (S2); progression only forward and only when every condition holds (S3).
- `fast-check` (TypeScript): the same sum for every valid answer set, and `100.00` once formatted (S1).
- Differential: the 100-row reference sheet reproduced by the Rust calculator and by the TypeScript module (S1).
- Integration tests: the deadline with the injectable clock, finalization races, the invitation email with Mailpit, and the byte-identical runner responses (S2); the progression move and its races (S3).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: the template library and the ideal profile with its chart (S4); the countdown timer, resume, and time over (S5); automatic progression and the candidate's DISC radar chart (S6).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-011 S1 | Assessment templates (questionnaire with knockout questions, timed technical test, DISC), the `talvoro-disc-v1` instrument, the pure `disc_calculator` (barycentric normalization to exactly 100.00, Euclidean distance to the job's ideal profile, no LLM), its TypeScript twin, the 100-row reference sheet, and the job's ideal DISC profile | `cargo test -p ats-core -p ats-api` (DISC proptest, reference sheet differential, template rules, legal guardrail on template questions per pack, cross-tenant proptest); `pnpm --dir frontend test` (`fast-check` sum property, reference sheet) | Full (existing E2E suite) |
| ATS-011 S2 | Sending assessments, the token-authenticated runner API, the server-side deadline with a 30-second tolerance, finalization, scoring with knockout flags, answer keys never sent to the candidate, candidate data export and erasure | `cargo test -p ats-core -p ats-api -p ats-workers` (deadline and finalization races, link expiry at verification with workers stopped, link ended by an email correction, autosave item revisions, scoring proptest, byte-identical runner responses, export without answer keys, erasure of results, invitation email with Mailpit, token never stored, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-011 S3 | Automatic stage progression on a passing score through the pipeline move, forward only and never on a knockout or a DISC profile, and the `send_assessment` stage-entry automation | `cargo test -p ats-core -p ats-api -p ats-workers` (progression outcomes and proptest, move races, automation run idempotency, journey) | Full (existing E2E suite) |
| ATS-011 S4 | Assessment template library and editor, the job's ideal DISC profile editor, and the DISC radar chart component | `frontend/e2e/assessment-templates.spec.ts` | Full (UI) |
| ATS-011 S5 | Public timed assessment runner: link from the fragment, notice and start, autosave and resume, server-driven countdown and time over, DISC most and least | `frontend/e2e/assessment-runner.spec.ts` | Full (UI) |
| ATS-011 S6 | Assessments in the application drawer: send, resend, cancel, scores and knockout flags, automatic progression in the history, the stage automation editor, and the candidate's DISC radar chart against the job's ideal profile | `frontend/e2e/assessment-results.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

None open. Every product choice below stays inside the epic's acceptance criteria. Decision P1 extends the pipeline spec's rule P3 ("no automation moves an application") for exactly one case the acceptance criteria name, automatic progression on a passing score; it is reported to the CEO with this spec.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The runner's principal: how a token-authenticated, public request gets a tenant scope bound to one submission, which functions accept it, and the token format, key, and rotation. | A derived token as ATS-008's screening page token (HMAC-SHA256 under `ASSESSMENT_LINK_KEY` over the submission ID and `link_version`, never stored), the `Authorization: Assessment` header, the token valid only while the candidate's current `email` matches the submission's `recipient_email_sha256`, read under the candidate lock (§7.5); a correction of the candidate's `email` adds 1 to `link_version` of every submission of the candidate whose link can still work (final ones before their cutoff included) and cancels every `started` one (`recipient_changed`, answers cleared, never scored) in the same transaction, so a link never revives when the address is corrected back and no answer saved through the old link reaches a result; an `AssessmentContext` with a `pub(crate)` constructor accepted only by the runner functions of `ats_core::assessments::runner`, which filter on the organization, unit, and submission; constant-time comparison; one `401` body; per-IP and per-submission limits on the counters of ADR 0003 §2. | S2, S5 |
| A2 | The clock of the deadline and the finalization schedule. | The database clock (`clock_timestamp()` read in the writing transaction) for `started_at`, `deadline_at`, and the receive time, so every API instance agrees, with the injectable clock in tests; the finalization job enqueued in the start transaction to run at `deadline_at + 30 s` (Underway's scheduled run), and an hourly sweep per organization for lost jobs and expired invitations. | S2 |
| A3 | Where a submission sits in the lock order of ADR 0008 §3, and the principal of a move made by an assessment. | Candidate, application, **assessment submission**, job, stage; an answer save takes the candidate `FOR SHARE` and the submission `FOR UPDATE`; finalization takes the candidate, the application `FOR UPDATE`, the submission `FOR UPDATE`, the job `FOR SHARE`, and the target stage `FOR SHARE`, and calls the pipeline move function with a `MovePrincipal::Assessment(submission_id)`, stored as `moved_by: { kind: "assessment", id }`. | S2, S3 |
| A4 | A `send_assessment` run inside ATS-004's stage-entry worker. | The run completes in its guard transaction (it creates the submission, which queues its own invitation email, and ends `sent` or `skipped`), so it never has a send step; idempotent through the unique `automation_run_id`; two new `outcome_code` values. | S3 |
| A5 | The DISC numerics. | Integers in hundredths, the largest remainder method with ties in the order D, I, S, C, an integer square root rounded half up for the distance, `smallint` columns with a sum `CHECK`; the reference sheet generated by the TypeScript twin and checked by both. The spec states this in full (§6), so S1 does not wait for the ADR; the ADR records it, and a change goes through a spec amendment. | S1 |
| A6 | How the absence of answer keys in runner responses is enforced. | Separate runner types with no key fields, a source test on their field names, and the byte-identical serialization test of §7.5. | S2 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | Automatic progression moves an application forward to a stage the staff chose when sending, only on a passing score without a knockout flag, only while the application is still where it was when the assessment was sent, and only while the job is `open`. It is a stage move like any other, recorded with the assessment as its principal. This is the one exception to the pipeline spec's P3, and it is the acceptance criterion's own. |
| P2 | No result moves an application backwards, to `hired`, or to `rejected`, and no result hides it. A failed or flagged result leaves the application where it is for a person (positioning: zero auto-rejection). |
| P3 | A DISC profile never moves, ranks, filters, or rejects anyone. It has no passing score. Staff see it with the job's ideal profile and the distance, and a note that it is a self-report. |
| P4 | Knockout questions belong to questionnaires; a technical test is scored only. A knockout flag blocks the automatic progression and is shown to staff; it never rejects. |
| P5 | The runner never shows the candidate a score, a pass, or a flag. The candidate's own export (privacy portal) contains the overall result (P6). |
| P6 | The candidate's export includes the questions as asked, the candidate's answers, the score, the pass result, the knockout flag, and the DISC vector: an evaluation of a person is their personal data (as the pipeline spec's P5). It never includes an answer key or a per-question result, because the same template is sent to other candidates, at times while one is still open; a result member that would be one question's result (one scored question, or one knockout question), is left out, and for such a template so is every progression outcome but `incomplete` and `erased` (§7.10). Erasure clears the result and the progression outcome with the answers (§7.10). |
| P7 | One live submission per template and application; a retake is Phase 2. A resend renews the link, never the clock. |
| P8 | Assessments are scored by fixed rules, with no AI, so no consent purpose applies; the start notice (Country Pack text, versioned and hashed) tells the candidate what is measured and how a result is used, and its version is stored with the start. |
| P9 | Staff may give a candidate more time than the template when sending (up to 480 minutes), so an accommodation never needs a second template. |
| P10 | A template's text passes the same legal guardrail as a job's (§5.1.2): a `block` finding refuses the save and a `warn` is shown. An assessment is not a way around the rule that closed knockout questions on a protected characteristic for a job (job requisitions spec §6.3, S2b). |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `applications`, `pipeline_stages` with their board order, `stage_transitions` with `moved_by`, `automations_held`, and the move function with a principal and `409 stage-conflict` | ATS-004 S1 | S2 (sending, `invited_stage_id`, `application-held`), S3 (the move) |
| The transactional enqueue on a `TenantTx` (`enqueue_using`, ADR 0008 §2), the claim pattern, `stage_automation_runs`, `entry_automations_json` validation, and the `pipeline.stage_entry` worker | ATS-004 S2 | S2 (the invitation email and finalization jobs), S3 (`send_assessment`) |
| The guarded `TenantTx` constructor and the retryable `503` of ADR 0007 §1 | ATS-001 S8a1 | every write of S2 and S3 |
| The application drawer and the stage settings automation editor | ATS-004 S4 | S6 |
| Pipeline events recorded by the move function | ATS-004 S6 (optional; S3 needs nothing from it) | S3 criterion 6 |
| Guardrail rules with a `scope` (`all`, `knockout_question`), the `FieldKind` of a checked field (`Text`, `KnockoutQuestion`), the knockout rules of the `generic` and `us` packs, and each pack's committed knockout vectors in `en-US` and `pt-BR` | ATS-003 S2b (`talvoro-b2l`, PR #71) | S1 (§5.1.2 and criterion 3) |
| `JobGuardrail::check_text(text, country, kind, language) -> Vec<Finding>` (§5.1.2) | **this epic's S1** (`talvoro-bnr`), on the ATS-003 S2b contract above; ATS-007 and ATS-012 use it and add no other text-level entry point | S1, S2 (the check at send), S3 (`send_assessment`) |

Already on `main`: `jobs`, the job page, and the job guardrail without rule scopes (ATS-003 S1, S2, S5); `candidates`, `PiiMasker`, `audit_logs`, the candidate data provider registry, erasure, and the export (ATS-002); the role matrix, `BusinessUnitScope`, the rate limit counters, the Country Packs (ATS-001); the Underway worker, `EmailSender` with `RecordingEmailSender` and Mailpit (ATS-000).

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- Code questions run in a sandbox, and questions graded by a person with points.
- Question pools, random order, and random selection per candidate.
- Retakes, and a cool-down between attempts.
- Partial credit for multiple-choice questions.
- Assessment results on the board card, and board filters by result.
- Proctoring and integrity signals for assessments (with ATS-021, never auto-rejecting).
- More behavioral instruments, and DISC norms per population.
- A library of shared templates across business units.
- Showing the candidate their own result in the runner.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Assessments" section.

- **Assessment template**: a business unit's reusable assessment: a questionnaire, a timed technical test, or the DISC instrument.
- **Knockout questionnaire**: an assessment whose knockout questions flag an answer that disqualifies under the job's rules; the flag never rejects.
- **Assessment submission**: one assessment sent to one application: the invitation, the candidate's answers, and the result.
- **Server-side deadline**: the end of a timed assessment, fixed by the server at the start (`started_at + time_limit_minutes`) and enforced with a 30-second network tolerance, whatever the candidate's clock says.
- **Passing score**: the percentage of points, set when sending, at or above which a submission without a knockout flag moves its application forward automatically.
- **Automatic progression**: the stage move an assessment makes when its passing score is reached; forward only, never to `hired` or `rejected`.
- **DISC profile**: four shares, Dominance, Influence, Steadiness, and Conscientiousness, that sum to exactly 100.00, computed by a fixed formula from a forced-choice questionnaire; it informs and never decides.
- **Ideal DISC profile**: the DISC profile a hiring team sets for a job, against which each candidate's profile is compared by Euclidean distance.
- **Assessment runner**: the public page where a candidate takes an assessment from the link in their email.
