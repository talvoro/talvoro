# Migration Importer: CSV and JSON Bulk Import with Dry-Run Preview and Deterministic Deduplication

- **Status:** Draft (revision 5). The four slices retain the same order and upstream ticket dependencies (§9 and §11.4). The import ADR must land before the slices it governs. S1 needs A4, A5, and A6. S2 needs A1 to A3 and extends A6 to commit.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). The Enterprise items of the epic's license scope (guided connectors to legacy applicant tracking systems and the migration of historical stage timelines) are not acceptance criteria of the epic and move to Phase 2 (§12). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-023. Depends on ATS-005 (`docs/specs/career-site-and-fast-apply.md`, pull request #68: the upload path and the email proof-key lock), ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008: applications, stages, moves, automations), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004, ADR 0010: candidates and their identity keys, the privacy notice and its delivery without an email, retention, erasure, `audit_logs`), ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003: tenancy, roles, Country Packs and tax IDs), and ATS-000 (`docs/specs/shared-core-infrastructure.md`: object storage, email, the Underway worker).

## 1. Why

A company that moves to Talvoro brings years of candidates with it: a spreadsheet of a recruiter's talent pool, an export of the previous applicant tracking system, the active pipeline of the jobs that are open today. Retyping them is out of the question, and a blind bulk insert is worse: it creates the same person twice, imports invalid phone numbers and tax IDs, and cannot be undone once it has sent emails or mixed with live applications.

Talvoro imports a CSV or JSON file in four visible steps. A person uploads the file; maps its columns to Talvoro's fields, with suggestions from the column headers in English and Portuguese; maps the values of the job and stage columns to the business unit's open jobs and their stages; and reads a **dry-run preview** that says, row by row, what the import would do: create a candidate, merge the row into a candidate who already exists, skip it, or refuse it, with the line number, the column, and the reason. Nothing is written until the person commits. The commit runs in the background, survives a restart, and produces exactly the candidates and applications that the same rows would produce if a person entered them one by one through the API. Importing the same file again changes nothing.

A row needs a name and at least one of the four identity keys of ADR 0010: email, phone, person tax ID, or LinkedIn profile URL. A row without an email is imported like any other. Deduplication is deterministic and conservative: a row attaches to the one existing candidate that holds its keys, and a row whose keys point to two candidates, or disagree with the candidate they point to, is refused with every colliding key, never merged. The Country Pack of each row validates its tax ID and phone and reads its dates in the pack's format. Imported candidates get the same privacy notice as any candidate added by staff, by email, else by phone, else recorded as undelivered for staff to give another way; consents are never imported, and stage-entry automations never fire for a migrated application.

This epic delivers:

- **import batches**: upload, inspection of the file (format, encoding, delimiter, columns, row count), column and value mapping, and a preview revision;
- **Country Pack row validation and the deduplication plan**: a pure, deterministic planner shared by the preview and the commit;
- the **dry-run preview** with counts, per-row outcomes, and a downloadable error report;
- the **commit worker** on Underway: resumable, exactly once per row, through the same `ats-core` functions as the REST API;
- the **import pages**: upload, mapping, preview, commit, progress, result, and history.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Batch import worker (CE).** An Underway worker that inspects, validates, and commits uploaded files in batches (§7.5, §7.7).
2. **CSV and JSON uploads (CE).** RFC 4180 CSV (comma, semicolon, tab, or pipe; UTF-8 or Windows-1252) and a JSON array of objects (§6.1).
3. **Visual column mapping (CE).** Columns mapped to Talvoro fields with suggestions, and the values of the job and stage columns mapped to the unit's jobs and stages (§6.2, §7.3, S3).
4. **Country Pack validation (CE).** Each row's email, phone, tax ID, LinkedIn profile URL, country, locale, and dates validated and normalized by the Country Pack rules and the identity normalizers of ADR 0010 §2 (§6.3).
5. **Deterministic candidate deduplication (CE).** One candidate per identity key in the unit, across the file and the existing records (ADR 0010 §3): a row attaches to the one candidate that holds its keys; a row whose keys point to two candidates, or contradict the candidate they point to, is refused, never merged (§6.4).
6. **Dry-run preview (CE).** Rows to create, merge, or skip, and line-level errors, before anything is written (§7.4).
7. **Verification gate (CE).** The differential test against individual REST API submissions and the idempotency test on re-importing the same file (§10).
8. **Frontend (CE).** The import wizard, progress, result, and history pages, in `en-US` and `pt-BR`, Light and Dark (S3, S4).

## 3. Out of scope

- **Guided connectors to legacy applicant tracking systems** (Greenhouse, Lever, Gupy, Compleo) through their APIs, and **historical stage timelines** with their original dates (the epic's Enterprise license scope; §12). A legacy system's CSV or JSON export is imported like any other file.
- **Creating jobs.** Jobs go through the headcount approval gate (ATS-003); an import attaches applications to jobs that are already `open`.
- **Importing consents.** A consent purpose (`ai_scoring`, `interview_recording`, `talent_pool`) needs the candidate's own opt-in in Talvoro (consent spec P1); no column maps to a consent.
- **Importing resumes and other files.** Rows carry data, not documents (§12).
- **Overwriting existing candidates.** A merge adds applications, and an identity key the candidate lacks; it never changes a stored name, country, or locale, and never changes or clears a stored key (§6.4).
- **Merging two existing candidates.** Not in v1 (ADR 0010 §3); a row whose keys point to two candidates is an error, and staff resolve the duplicate on the candidates themselves.
- **Running stage-entry automations** for imported applications (§7.7).
- **Deduplication across business units.** Each unit may be a different controller (consent spec §5.1).
- **Any AI reading of the file.** The importer is deterministic; no data goes to the LLM gateway.
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core, multi-tenant, consent and privacy, job requisitions, pipeline, and career site specs applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext` (or the commit worker's principal, A1), the guarded `TenantTx` of ADR 0007 §1 for every write, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `ImportBatchId` and `ImportRowId` are distinct newtypes over UUID.
- **Business-unit-owned.** Import batches belong to one business unit and live under `/v1/business-units/{business_unit_id}/imports` (`…` below). Repository functions take `(&mut TenantTx, BusinessUnitId, …)` and filter on both columns (REL-01).
- **One path to the data.** The commit creates candidates, adds missing keys, creates applications, and moves stages only through the `ats-core` functions that serve `POST …/candidates`, `PATCH …/candidates/{candidate_id}`, `POST …/jobs/{job_id}/applications`, and `POST …/applications/{application_id}/move-stage`, with their validations, locks, audit rows, and outbox writes. The importer has no SQL of its own on `candidates`, `applications`, or `stage_transitions`. This is what the differential test proves (§10).
- **One planner.** The dry run and the commit decide every row with the same pure function (§6.4); the commit decides again against the state at commit time.
- **File content is candidate PII.** The uploaded file, every cell, every mapped value, the distinct values of a column, and the error report never appear in logs, metric labels, Problem Details, `audit_logs` details, job payloads, or object keys. Job payloads carry IDs and, for revision-bound jobs, revision numbers. Column headers and the file name are staff free text under the same rule.
- **Country rules live in the packs** (REL-06). Header synonyms and the default date format of each pack live in `crates/ats-core/src/country_packs/<id>/imports/`, the only place outside the locale bundles where Portuguese header synonyms are allowed (`CLAUDE.md` §1).
- **JSON columns** (`columns`, `mapping`, `values`, `errors`, `warnings`, `summary`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `import-state-conflict` | 409 | The operation is not allowed in the batch's current status, or the `expected_mapping_revision` or `expected_preview_revision` is no longer current. `detail` names the current status. |
| `import-in-progress` | 409 | A commit while another batch of the same unit is `committing`. The body names that batch's ID. |
| `import-limit` | 409 | An upload while the unit already has 10 batches in a non-terminal status (§5.1). |
| `import-purged` | 410 | Reading row values, column values, or the error report of a purged batch (§7.8). |

- **Existing types reused:** `validation-failed` (mapping errors, with a `pointer` and a `code` per problem), `forbidden`, `not-found`, `payload-too-large`, `unsupported-file` (a file that is not text: a NUL byte in the first 8 KiB, or a known binary signature such as PDF, ZIP, or an image), `rate-limited`, `csrf-rejected`.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `import_batches` (CE, S1; commit columns used from S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id` | uuid | Composite foreign key to `business_units`; row-level security. |
| `status` | text | `inspecting`, `needs_mapping`, `validating`, `previewed`, `committing`, `completed`, `cancelled`, `failed`, or `expired` (§7.1). Terminal: `completed`, `cancelled`, `failed`, `expired`. |
| `format` | text | `csv` or `json`. Detected at upload (§6.1); the person may override it in the mapping. |
| `encoding` | text, nullable | `utf-8` or `windows-1252`. Detected at inspection; overridable. Null for JSON (always UTF-8). |
| `delimiter` | text, nullable | `,`, `;`, `\t`, or `|`. Detected at inspection; overridable. Null for JSON. |
| `object_key` | text, nullable | The `ObjectStore` key of the file. No PII. Null after purge. |
| `file_name` | text, nullable | As the browser sent it, at most 255 characters, with Unicode control (Cc) and format (Cf) characters removed. Staff free text. Null after purge. |
| `size_bytes`, `sha256` | bigint, nullable text | Of the uploaded bytes. Clear the digest on purge. |
| `row_count` | integer, nullable | Data records (header excluded), set by inspection. |
| `columns` | jsonb, nullable | `[ { index, header, samples: [ … ] } ]`: up to 5 non-empty sample values per column, set by inspection. Retain internal source-row lineage for each sample under §7.9. Samples are PII and are purged (§7.8). |
| `suggested_mapping` | jsonb, nullable | The mapping that the header synonyms suggest (§6.2). Never applied without a person's `PUT`. |
| `mapping` | jsonb, nullable | The current mapping (§6.2). |
| `mapping_revision` | integer | Starts at 0; incremented by every accepted mapping `PUT` and every format, encoding, or delimiter override. |
| `preview_revision` | integer, nullable | The `mapping_revision` that the current preview was computed for. Null while no preview exists. |
| `summary` | jsonb, nullable | The preview counts (§7.4) and, from S2, the commit counts (§7.7). Counts only, no PII. |
| `processed_rows` | integer | Rows whose commit outcome is written (§7.7). Default 0. |
| `stop_requested_at` | timestamptz, nullable | Set by a cancel during `committing` (§7.6). |
| `failure_code` | text, nullable | Set with `failed`: `file.unreadable`, `file.too_many_rows`, `file.too_many_columns`, `file.cell_too_long`, `file.nested_too_deep`, `file.not_an_array`, `file.no_header`, `permission_revoked`, `job_failed`. |
| `created_by`, `committed_by` | uuid, nullable | Users (composite foreign keys to the organization's users). `committed_by` is set by the commit. |
| `created_at`, `updated_at`, `committed_at`, `finished_at` | timestamptz | `committed_at` and `finished_at` nullable. |
| `purge_after` | timestamptz | 7 days after the last change while not terminal (expiry); 7 days after `finished_at` after completion or a user stop during commit. For other terminal batches or an erasure purge, access is revoked immediately (§7.8). |
| `purged_at` | timestamptz, nullable | When stored source and row data were cleared and permanent file deletion was queued (§7.8). Erasure can revoke access before this timestamp is set (§7.9). |

- **At most one `committing` batch per unit** (partial unique index): imports of one unit never interleave, so the outcome of each is deterministic.
- **At most 10 non-terminal batches per unit;** the 11th upload gets `409 import-limit`.

### 5.2 `import_rows` (CE, S1; commit columns from S2)

One row per data record of the file, written by the dry run.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `batch_id` | uuid | Composite foreign key to `import_batches`; row-level security. |
| `line` | integer | CSV: the physical line where the record starts (1 is the header; a quoted field over several lines counts them all). JSON: the record's position in the array, from 1. Unique per batch. |
| `values` | jsonb, nullable | The mapped, normalized values (§6.3). PII. Null after purge or the candidate's erasure. |
| `preview_action` | text | `create`, `merge`, `skip`, or `error` (§6.4). |
| `preview_errors`, `preview_warnings` | jsonb | `[ { field, column, code, candidate_id?, conflicts? } ]` and `[ { code, field, candidate_id? } ]` (§6.5). `conflicts` is the per-key list of `candidate.key_held` (§6.4 rule 3). Codes and IDs only. Per-key holder evidence is internal to the planner and read projection (§6.4, §7.4). |
| `matched_on` | text[], nullable | For a `merge`: the identity keys the row shares with its candidate (`email`, `phone`, `tax_id`, `linkedin_url`), so the preview says why it merged. |
| `skip_reason` | text, nullable | `already_imported`, `no_change`, `retention_expired` (§6.4). |
| `committed_action` | text, nullable | S2. The outcome at commit: `created`, `merged`, `skipped`, or `error`. Null until the row is processed. |
| `committed_errors`, `committed_warnings` | jsonb, nullable | S2. As the preview's, decided at commit. |
| `changed_since_preview` | boolean | S2. True when the commit's action or codes differ from the preview's. |
| `candidate_id`, `application_id` | uuid, nullable | The candidate the row created or merged into, and the application it created or found. Composite foreign keys; never cascade. |

- `values` holds only the mapped fields. Unmapped cells are kept only in the original object and bounded inspection samples. They are never persisted as mapped row values.

## 6. The file, the mapping, and the planner

### 6.1 Formats and limits (S1)

- **Size:** at most 25 MiB (`413 payload-too-large` before the file is stored).
- **Format detection:** after an optional UTF-8 byte order mark, a first non-whitespace byte `[` means JSON; anything else is CSV.
- **CSV:** RFC 4180 quoting, the first record is the header, records may span lines inside quotes. The delimiter is the candidate among `,`, `;`, `\t`, `|` that splits the first 20 records into the same number of fields most often (ties in that order). The encoding is UTF-8 when the bytes are valid UTF-8, otherwise Windows-1252. A record with another number of fields than the header is a row error `row.cell_count`. Empty headers become `column_<n>`; duplicate headers get ` (2)`, ` (3)` appended.
- **JSON:** a top-level array of objects. Nested objects are flattened with `.` (`contact.email`), at most 8 levels; the columns are the union of keys in order of first appearance. A string, number, boolean, or null is a value (numbers keep their JSON text); an array value is a row error `value.array_not_supported`.
- **Limits:** at most 50,000 records, 200 columns, and 10,000 characters per value. A file over a limit, unreadable (invalid JSON, no header), or not an array ends inspection with `failed` and its `failure_code`; nothing else is stored from it.
- Inspection and subsequent reads use bounded streaming parsers. Enforce limits while decoding and flattening records, before retaining a value. The parser keeps bounded buffers and never loads the whole source object (§11.2 A4).

### 6.2 Mapping (S1)

The mapping is `{ format?, encoding?, delimiter?, fields, defaults, values }`:

- **`fields`**: target → column index. Targets: `full_name`, `first_name`, `last_name`, `email`, `phone`, `country_code`, `locale`, `tax_id`, `linkedin_url`, `last_activity_on`, `job`, `stage`. Each target at most once; each column at most once. Rules (`422 validation-failed`, one `errors` entry per problem):
  - at least one identity key is mapped: `email`, `phone`, `tax_id`, or `linkedin_url` (`mapping.identity_key_required`); none of them is required on its own, so a file without an email column imports;
  - `full_name`, or at least one of `first_name` and `last_name` (joined with one space), is required, never both forms (`mapping.name_required`, `mapping.name_conflict`);
  - `stage` requires `job` (`mapping.stage_without_job`);
  - `tax_id` requires that the default country's pack has a person tax ID kind, or that `country_code` is mapped (`mapping.tax_id_unsupported`).
- **`defaults`**: `country_code` (default: the unit's country) used to normalize phones and pick the tax ID kind when a row has no country, never stored on the candidate; `locale` (`en-US` or `pt-BR`; default: the unit's pack default) stored on candidates whose row has no locale; `date_format` (`YYYY-MM-DD`, `DD/MM/YYYY`, or `MM/DD/YYYY`; default from the unit's pack) for `last_activity_on`.
- **`values`**: `job`: `{ "<file value>": job_id | null }`, where null means "import the candidate without an application"; `stage`: `{ "<job_id>": { "<file value>": stage_id } }`. A job must belong to the unit (`mapping.unknown_job`), a stage to its job (`mapping.unknown_stage`). Values are compared after trimming. A job that is not `open` may be mapped; its rows are refused at the row level (`job.not_open`), so the preview shows them.
- **Suggestions:** inspection matches each header, trimmed, case-insensitively and without accents, against the header synonyms of the generic pack and of the unit's pack (`imports/header_synonyms.tsv`, for example `e-mail`, `email address`, `nome completo`, `telefone`, `celular`, `cpf`, `linkedin`, `perfil do linkedin`, `vaga`, `etapa`), and stores the result as `suggested_mapping`. A header that matches two targets is not suggested.

### 6.3 Row validation and normalization (S1, Country Packs)

Each row is validated with the same rules that the REST API applies, and normalized as the REST API stores it: the identity keys by the normalizers of `ats_core::candidates::identity` (ADR 0010 §2, ATS-002 I1), the only normalizers there are. Error codes per field:

| Field | Rule | Codes |
| :--- | :--- | :--- |
| identity keys | at least one of `email`, `phone`, `tax_id`, and `linkedin_url` is non-empty in the row (consent spec §7.1, "Identity keys"); a row with an invalid key and no valid one gets both codes | `candidate.identity_required` |
| `email` | `normalize_email` of the multi-tenant spec (the stored and matched form); empty is allowed | `email.invalid` |
| name | 1 to 200 characters after trimming | `full_name.missing`, `full_name.too_long` |
| `phone` | `normalize_phone(value, row country or default country)` (ADR 0010 §2) to E.164; empty is allowed. The default country always exists (§6.2), so a national number is never without one | `phone.invalid` |
| `linkedin_url` | the canonical profile URL of ADR 0010 §2 (`https://www.linkedin.com/in/<slug>`); Talvoro never requests it; empty is allowed | `linkedin_url.invalid` |
| `country_code` | ISO 3166-1 alpha-2 or alpha-3, case-insensitive, from the committed country list; empty is allowed | `country_code.unknown` |
| `locale` | `en-US` or `pt-BR`, case-insensitive, `_` accepted for `-`; empty takes the default | `locale.unsupported` |
| `tax_id` | the person tax ID rule of the row's country pack, or the default country's (checksum included), then the keyed digest (ADR 0010 §2); empty is allowed | `tax_id.unsupported_kind`, `tax_id.invalid_format`, `tax_id.invalid_checksum` |
| `last_activity_on` | a date in `date_format`, not after today in the unit's time zone; empty is allowed | `last_activity_on.invalid`, `last_activity_on.in_future` |
| `job` | the value is mapped | `job.unmapped_value`, `job.not_open` |
| `stage` | the value is mapped for the row's job; empty means the job's first active stage; the stage is not archived | `stage.unmapped_value`, `stage.archived` |

A row with any error is an `error` row and is never written. `values` stores the normalized values (the tax ID as its kind and digest, never the value itself).

### 6.4 The planner: deduplication and actions (S1)

`ats_core::imports::plan(rows, existing, rules) -> Vec<RowPlan>` is a pure function. `existing` is what the unit holds for the rows' keys: for each normalized email, E.164 phone, tax ID digest, and canonical LinkedIn URL of the file, the non-anonymized candidate of the unit that holds it (at most one, by the unique indexes of ADR 0010 §3) with that candidate's four keys; and applications by candidate and job with their current stage (A5). A row's **keys** are its non-empty identity keys after §6.3. A key's **holder** is the non-anonymized candidate of the unit that holds it, or the candidate that an earlier row of the file creates with it. Rows are decided in line order:

1. **No holder creates.** When none of the row's keys has a holder, the row creates a candidate with all of its keys.
2. **One holder attaches.** When the row's keys that have a holder all have the same one, and the row **contradicts** none of that candidate's keys (for each key kind that both have, the normalized values are equal), the row merges into it, and `matched_on` lists the shared keys. Any key can attach: staff, API, and import writes need no proof of control (ADR 0010 §3). A row's key that the candidate does not have is added to it (warning `key_added` with its `field`), as a person would through `PATCH …/candidates/{candidate_id}`, so a later row, or a later import, that carries only that key finds the same candidate (the idempotency below depends on it).
3. **Two holders refuse.** When the row's keys have two or more different holders, the row is an error `candidate.key_held` whose `conflicts` lists every colliding key as `{ key, candidate_id }`, exactly as a `POST …/candidates` with the same keys answers `409 candidate-key-held` (consent spec §7.1). It is never merged: merging two candidates is not in v1 (ADR 0010 §3).
4. **A contradiction refuses.** When the row's keys have one holder but the row contradicts one of its keys (for example the row's phone belongs to a candidate whose stored email is another one), the row is an error `candidate.key_mismatch` with the `field` that differs and the holder's `candidate_id`. A shared family phone or a recycled number never attaches a person's application to someone else; staff correct the file or the candidate and import again.
5. **A merge never overwrites.** For a merged row, the row's name, country, and locale are never written, and no stored key is changed or cleared; only a missing key is added (rule 2). A name, country, or locale that differs from the stored one is a warning (`full_name_differs`, `country_code_differs`, `locale_differs`). An added email or phone writes `candidate.contact_key_changed` and sends the key change notice to the candidate's other contact key, as every staff write does (consent spec §7.1); an added phone is never enrolled (P3).
6. **Visibility of a match or conflict.** Keep the planner's outcome and scoped holder/key evidence internal, independent of the actor's visibility. Project that evidence for each response under §7.4 using the current caller's permissions, never the batch creator's or committer's saved view. With no visible keys, emit the generic error code without match details; the row stays an error.
7. **Applications.** With a job, the row creates an application in its stage, unless the candidate already has an application to that job: then the application part is skipped, with the warning `stage_differs` when its current stage is not the row's stage (an existing application is never moved). Two rows of the file for the same candidate and job: the first creates, the later ones skip (`already_imported`).
8. **Retention.** A row without an application whose `last_activity_on`, under the effective privacy profile of the unit and the row's country (consent spec §6.3, §6.4, with the unit's `retention_days`), gives a `retention_until` in the past is skipped with `retention_expired`: data already past its retention is never imported.
9. **Actions.** `create`: the row creates a candidate (with or without an application). `merge`: the row attaches a new application, or adds a missing key (rule 2), to an existing candidate or to one an earlier row creates. `skip` (with `skip_reason`): the row writes nothing (`already_imported` when its candidate and application exist and it adds no key; `no_change` when its candidate exists, it names no job, and it adds no key; `retention_expired`). `error`: any error of §6.3, or rule 3 or 4.

Properties (proptest, S1): the plan is deterministic and independent of the order in which `existing` lists its entries; a row merges only into a candidate that holds at least one of its keys and none of whose keys it contradicts, and after the merge that candidate holds every key of the row; a row whose keys have two holders is never merged and lists every colliding key; no two candidates the plan creates share a key, and no created candidate takes a key that an existing candidate holds (the uniqueness of ADR 0010 §3); every row that has a valid key and no other error is decided by rules 1 to 4, whatever subset of the four keys it has (a row with only a phone, only a tax ID, or only a LinkedIn URL creates and merges like a row with an email); and **applying a plan and planning the same rows again gives only `skip` and the same `error` rows** (the idempotency of the planner).

### 6.5 Warnings and errors shown to staff

Each code has an `en-US` and a `pt-BR` message in the locale bundles; the API returns codes and may include the `field`, `column` header, and IDs where the read projection permits them (§7.4). The rows endpoint returns the projected source values beside them (§7.4), so the page shows the display value next to the reason.

## 7. Contracts

### 7.1 Status machine

```
upload ─► inspecting ─► needs_mapping ─► validating ─► previewed ─► committing ─► completed
               │              ▲  │             │          │  ▲            │
               ▼              │  └─(PUT)───────┘          │  │            ├─► cancelled (stop)
             failed           └──────────(PUT)────────────┘  │            └─► failed (permission_revoked, job_failed)
any non-terminal status before committing ─(cancel)─► cancelled;  not committed by purge_after ─► expired
```

An accepted parsing override returns an eligible batch to `inspecting`, including during a superseded inspection. Erasure can cancel an active batch under §7.9. Every transition is a conditional update on the expected status (and revision), so two racing requests leave exactly one winner (tests with two connections).

### 7.2 Permissions (amends the multi-tenant spec §6.2)

`imports.manage`: owner and admin (organization-wide) and `recruiter` (in the unit). Users only, never API keys: a migration is a human decision taken on a preview, and API clients already have the per-record REST API. Every operation below needs it. The commit also needs `candidates.manage` and `applications.manage`, checked at the commit request and again in every row transaction (§7.7).

### 7.3 Batches and mapping (CE, S1)

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `POST …/imports` | multipart: `file` | `201` batch in `inspecting`; `imports.inspect` queued in the same transaction | `413 payload-too-large`, `422 unsupported-file`, `409 import-limit` |
| `GET …/imports` | `?cursor&limit` (1 to 100, default 20) | `200 { items, next_cursor }`, newest first | |
| `GET …/imports/{import_id}` | — | `200` batch | `404` |
| `GET …/imports/{import_id}/values` | `?column=<index>&within_column=<index>?` | `200 { items: [ { value, within_value?, rows } ], truncated }`: the distinct trimmed values of one column (optionally per value of another), most frequent first, at most 500 | `404`, `409 import-state-conflict` (before `needs_mapping`), `410 import-purged`, `422` |
| `PUT …/imports/{import_id}/mapping` | `{ expected_mapping_revision, mapping }` (§6.2) | `202` batch in `validating`; `imports.dry_run` queued in the same transaction; a format, encoding, or delimiter change instead moves the batch to `inspecting` and queues `imports.inspect` with the new revision | `409 import-state-conflict` (`committing` or terminal, a stale revision, or a mapping update during inspection without a parsing override), `422 validation-failed` |
| `POST …/imports/{import_id}/cancel` | — | `200` batch: `cancelled` and source access revoked at once before `committing`; during `committing`, `stop_requested_at` is set and the worker stops after the current row (§7.6) | `409 import-state-conflict` (terminal) |

For a revoked or purged batch, detail and list retain safe history with cleared source fields and return the batch ID in `file_name` in place of the original name. The response keeps the existing string type. Return `source_access_revoked: true` immediately after revocation and project a revoked non-terminal batch as `cancelled`. `purged_at` remains null until clearing and deletion enqueue complete.

The batch response is `{ id, status, format, encoding, delimiter, file_name, size_bytes, row_count, columns, suggested_mapping, mapping, mapping_revision, preview_revision, summary, processed_rows, failure_code, created_by, committed_by, created_at, committed_at, finished_at, purge_after, source_access_revoked, purged_at }`.

Every route has a request builder in the cross-tenant proptest and a row in the route coverage test. The upload reuses the bounded storage path and orphan cleanup of ATS-005 S2 and ADR 0014 A5. Ownership is recorded before the object write and transfers only when the guarded batch publication succeeds. A rollback or uncertain write leaves an orphan for reconciliation.

### 7.4 Dry-run preview (CE, S1)

`imports.dry_run` reads the file, applies the mapping, and validates (§6.3) under the source access rules of §7.9. It plans from one tenant- and unit-scoped, read-only `REPEATABLE READ` snapshot across all lookup batches. It uses indexed exact key lookups in groups of at most 1,000 keys and fetches only the associated candidates and candidate/job application pairs (§6.4). It never loads the unit's entire candidate or application population. Planning still evaluates rows in file order.

Apply current candidate and application visibility on every preview and commit-result read, including paginated rows and freshly generated error reports. Recheck `imports.manage` and use the caller's live `candidates.read` grant and ADR 0010 §3 per-key masking on the scoped holder. Return each match or conflict only when the key is visible unmasked and the evidence still binds that key to the current holder. An absent, erased, or changed holder or key gives no identifying detail. A mismatch can name the mismatching field only when that field is visible and the caller can see at least one key that established the match. Suppress candidate-derived warning or error detail when its identifying evidence is hidden, including IDs, comparison fields and messages that would reveal them. Preserve generic row outcomes and source validation errors. A row-level candidate link backed by a match requires visible match evidence. Links to created records require current read access, and application links also require current application visibility. Apply the projection before filters, pagination and visibility-dependent counts, including warning counts and changes that are visible only through error or warning details. Batch and list responses keep aggregate action counts. The report uses that same projection and builds messages after filtering. It uses an empty field or column cell where naming it would disclose hidden detail. Uploaded values remain subject to import access and purge rules. Build responses from dedicated allowlisted types and build the CSV from the same safe projection. Apply these rules to every role, including an owner with unmasked candidate access. Never serialize stored rows, planner structs, internal holder/key evidence, raw tax IDs, or keyed identity digests. A privileged reader's projection is never cached or reused for another reader.

- **Preview rows.** Return the line, preview action and skip reason, projected errors and warnings, visible `matched_on` key kinds, display values, and permitted candidate and application IDs. An error or warning contains a code and, where allowed, a field, column, candidate ID, and visible conflict entries of the form `{ key, candidate_id }`. It contains no compared values, key fingerprints, or evidence records. Display values allow only normalized `full_name`, `email`, `phone`, `linkedin_url`, `country_code`, `locale`, `last_activity_on`, visible resolved `job_id` and `stage_id`, and a `tax_id_present` boolean. Show "Tax ID" from that boolean. Never include the tax ID kind and digest pair from storage.
- **Commit-result rows.** Use the same allowlists with the current authorized commit outcome, committed errors and warnings, and committed links once a row has been processed. Add `committed_action` and the projected `changed_since_preview` flag. Use committed match details only when recorded and visible. Unprocessed rows retain their preview projection. Keep batch summaries to their documented counts.
- **Error CSV.** Emit the fixed columns below and the display values from the allowlist in the same order, with empty cells for absent fields. Render `tax_id_present` as a presence marker only. Render localized messages from projected codes and permitted field labels. Omit match lists, conflict IDs, candidate and application IDs, and any stored evidence, comparison values, or hashes.

A separate guarded write transaction replaces the batch's `import_rows`, writes `summary`, sets `preview_revision`, and moves the batch to `previewed` only if the batch is still `validating`, the mapping revision matches, and the purge and erasure fence (§7.9) is current. The worker discards a stale plan and its buffers. The preview writes only `import_batches` and `import_rows` and sends nothing. Commit makes its own decision against current data in each row transaction.

`summary.preview` is `{ rows, create, merge, skip, error, with_warnings, candidates_to_create, applications_to_create, notices, by_skip_reason, by_error_code, by_warning_code }`. `notices` is `{ email, phone, undelivered }` and its three counts add up to `candidates_to_create`: each created candidate is owed the privacy notice (consent spec §7.12), and the preview says by which channel (§7.10).

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET …/imports/{import_id}/rows` | `?action=create\|merge\|skip\|error&has_warnings=true&changed_since_preview=true&cursor&limit` (1 to 200, default 100) | `200 { items: [ { line, action, skip_reason, errors, warnings, matched_on, values, candidate_id, application_id, committed_action, changed_since_preview } ], next_cursor }`, by line | `404`, `409 import-state-conflict` (no preview yet) |
| `GET …/imports/{import_id}/errors.csv` | — | `200 text/csv; charset=utf-8` with a byte order mark: `line, field, column, code, message`, then the allowlisted display values above, for every `error` row (the commit's outcome once committed, the preview's before); messages in the caller's locale | `404`, `409 import-state-conflict` (no preview yet), `410 import-purged` |

- **No formula injection.** Every cell of the error report that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return is prefixed with `'` (test with each character).
- **Line-level reporting.** Every error names the line, the field, and the column header; a file with an error in every field kind yields one entry per field (test per code of §6.3).
- `values` is `null` after purge or erasure revocation. Distinct values and `errors.csv` then return `410 import-purged` (§7.8–§7.9).

### 7.5 Inspection (CE, S1)

`imports.inspect` reads the stored file, detects the encoding and delimiter (unless overridden), counts the records, reads the headers and up to 5 samples per column, computes `suggested_mapping`, and moves the batch to `needs_mapping` (or `failed` with its `failure_code`). Bind each queued inspection to the batch, unit, source object identity and mapping revision accepted at enqueue. Carry only those identifiers and the revision in the payload. The worker rechecks the binding on entry. Both success and failure publish in a guarded transaction only while `inspecting` and only when that exact source and revision and the purge and erasure fence are still current. On a mismatch, discard the entire result without changing status, samples, suggestions, failure code, or source ownership and without scheduling deletion. An override during inspection is allowed by compare-and-set on the current mapping revision and supersedes the old job. Retries of a completed or superseded job have no effect.

### 7.6 Commit and stop (CE, S2)

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `POST …/imports/{import_id}/commit` | `{ expected_preview_revision }` | `202` batch in `committing`, `committed_by` the caller; `imports.commit` queued in the same transaction; `import.committed` in `audit_logs` with the preview counts | `409 import-state-conflict` (not `previewed`, or the revision is stale), `409 import-in-progress`, `403` (the caller lacks `candidates.manage` or `applications.manage`), `422 validation-failed` `import.nothing_to_commit` (no `create` or `merge` row) |

A second commit of the same batch, at any time, gets `409 import-state-conflict` and queues nothing (test with two concurrent requests: one `202`, one `409`, one job).

A cancel during `committing` sets `stop_requested_at`. The worker finishes any row already in its write transaction, then sets `cancelled` without taking another row. Rows already committed stay: they are ordinary candidates and applications.

### 7.7 The commit worker (CE, S2)

Each `imports.commit` invocation processes at most 200 rows in file order, with one row per write transaction (A1). If work remains, it records a durable continuation. Retry and continuation payloads carry IDs only.

1. **Authority for one row.** At the start of the guarded tenant transaction take the shared authorization guard for the recorded committing user using the authorization namespace of ADR 0014 A1 and ADR 0003. Every writer that removes membership, changes an applicable organization or unit role or grant, or revokes the account takes the conflicting exclusive guard before it changes authorization. A writer that changes authorization for several users locks their guards in ascending user ID order. Using a fresh read after acquiring the guard, recheck the user's active account, membership, and current `imports.manage`, `candidates.manage`, and `applications.manage` permissions for the unit. Hold the guard through row commit or rollback, including durable outcome writes. Take it before the import erasure fence and before domain row locks. Check batch state and source access under the import fence. A revocation that commits first prevents the row from writing. A row that acquires the guard first may commit, and the revocation applies before any later row whose guard it wins. Only then mint an import-only principal scoped to that user, tenant, unit, batch, and transaction. It authorizes the candidate create or missing-key update, application intake, and stage move required by that import. It cannot be used for other operations or reused in another transaction. On permission loss, record `failed` with `permission_revoked` and end the batch without further candidate or application writes.
2. **Order and ownership.** Serialize delivery ownership and progress in the database. A duplicate delivery either observes the current owner or resumes after the last durably committed outcome once it can claim ownership. A stale owner cannot publish further outcomes or queue continuations. The ADR defines the claim, fencing, and recovery mechanism.
3. **Recheck each row.** Use current scoped records and the same planner (§6.4). Record `changed_since_preview` when the outcome changes. A permanent row error rolls back all row effects and records the error and its progress as one durable outcome. A closed job yields `job.not_open`. An identity uniqueness race uses the existing `409 candidate-key-held` handling and records `candidate.key_held` with the permitted conflicts when that remains the outcome. A transient error rolls back the row and leaves it pending for retry.
4. **Atomic progress.** Candidate and application writes, their audit and outbox writes, the row outcome, and the progress update commit together. A restart before commit retries the row. A restart after commit advances to the next row, even if acknowledgment was lost. Before starting a row, check the stop request and the erasure fence again.
5. **Writes per row.** Use the REST API's core candidate and pipeline writers within the row transaction (§4). After authorization, the erasure fence, and import claim and progress locks, acquire the applicable organization-bound email proof-key lock before resolving holders, then lock candidate rows in ascending ID order. Resolve application existence under the candidate lock. Follow ADR 0008 §3 and ADR 0014 A2 for the two branches:
   - **Existing application.** If the row needs both application and job locks, take the application `FOR UPDATE` before the job `FOR SHARE`. Recheck the relevant current state under the locks. Preserve the existing stage and automation history, even if the mapping names a different stage.
   - **New application.** Take the job `FOR SHARE` and the first active stage and any distinct mapped target stage `FOR SHARE`, locking the stage rows in ascending ID order and rechecking eligibility. Use a composed new-intake path in the shared writer. It inserts the new application in the first active stage with `source = 'staff'` and `created_by` the committing user. If the mapped stage differs, record the ordinary move on the application this transaction just inserted. The composed writer already owns that new row and must never call an entry point that acquires an explicit application or candidate lock after the job or stage locks. Preserve ordinary intake and transition audit and the ordered transition history.
   - **Phone and completion.** When a row creates a phone holder or adds a phone, acquire the ADR 0010 §5 number lock last, after pre-acquiring all other locks the composed write needs, including any implicit foreign-key locks that can block against concurrent writers. Recheck the holder state under the number lock before finishing the write. Candidate creation and missing-key updates retain ordinary notices and audit. A permanent conflict produces the projected row error. A transient conflict retries the whole row without partial effects.
6. **Import-scoped suppression.** Use the existing pipeline writer for intake and stage moves with suppression scoped to the import principal. It preserves ordinary application state, transitions, and audit without writing a `stage_automation_runs` row or queuing a `pipeline.stage_entry` job. Once ATS-004 S6 is on `main`, group live board notifications by job at a durable progress boundary. Record the intent with progress for affected jobs so retry after interruption neither loses a committed change nor publishes a duplicate for the same boundary (A2).
7. **Activity and retention.** A newly created candidate without an application may use `last_activity_on` at the start of the day in the unit's time zone. Validate the derived timestamp against the injected clock at write time and pass it to the existing retention calculator. A candidate-only merge keeps the ordinary update rules. An application remains a hiring event and uses ordinary activity and retention behavior (pipeline spec §4).
8. **Completion.** Once the last row is durable, finalize once. Move the batch to `completed`, store `summary.commit = { created, merged, skipped, error, changed_since_preview, candidates_created, applications_created, notices }`, and write one `import.completed` audit with those counts. `notices` uses the channels in §7.4 from the outcomes the create function recorded. Set `purge_after` to seven days after completion.
9. **Retries.** Underway retries transient failures with backoff (five attempts). On exhaustion, mark the batch `failed` with `job_failed`. Durable outcomes remain and no transient failure is reported as a permanent row validation error.

### 7.8 Purge and expiry (CE, S1 for cancel, expiry, and erasure, S2 for commit)

- **Purge** revokes application access to the source object by clearing its reference and recording `purged_at` in the same transaction that queues permanent deletion through the existing `object_deletions` outbox. Erasure cleanup uses the erasure request. Routine purge uses the standalone deletion path from ATS-005 S2’s upstream contract. Erasure revokes access first under §7.9, and cleanup then clears row data and queues per-object deletion in bounded transactions. Clear the filename, digest, columns including headers and samples, suggestions, mapping including raw value keys, and all normalized row values. Keep non-PII history: counts, row actions, codes, line numbers, and permitted record IDs. Retain field identifiers and column indexes in error history and clear source header text. Clear references to erased candidates and their applications in import rows and embedded conflicts or warnings. The import APIs do not issue direct storage URLs for the source file. Responses for purged batches omit source and mapped data. Distinct values and the error report return `410 import-purged`.
- Cancel before commit and failure revoke source access immediately. An abandoned batch expires and purges seven days after its last change. A completed or stopped batch purges seven days after it finishes. Erasure can purge sooner (§7.9). `imports.purge` runs periodically using the injected clock. A missing object counts as deleted. A failed object deletion remains queued for retry through the existing outbox recovery path.

### 7.9 Candidate export and erasure (CE, S1 for stored data and preview, S2 for commit)

Use the existing `CandidateDataProvider` registry (ADR 0004 §7) from the first slice that stores import data. Scope discovery by organization and the candidate's business unit. Capture identity and import associations before any provider clears them. Keep source-row and field lineage for retained samples and derived values. Preserve a recorded association through a correction without exposing the former key to staff. Use Country Pack normalization (§6.3) and current or reliably bound historical evidence for comparisons. A name alone, an ambiguous key, or a match with conflicting provenance cannot authorize disclosure.

- **Export.** Before disclosing a retained cell or any provenance (batch ID, line, committed action and time), require reliable evidence that the specific source record described the candidate when the source record was collected. Bind the evidence to the immutable source revision and record, for example through a verified stable source subject identifier or independently established historical ownership of a source identity key at a reliable collection time with no conflicting subject evidence. Import time, current ownership of a key, and a preview or commit association alone, even one still recorded after correction, cannot establish source-time attribution. Generic CSV or JSON with no reliable evidence contributes no cells or provenance. With attribution established, verify cell-level lineage for each retained unmapped or mapped value, sample, or mapping entry. Exclude mixed-subject or unbound artifacts, raw files, and internal match evidence and digests. Export reads are bounded and omit uncertain items. Once purged, only surviving source-attributed provenance is eligible.
- **Erasure discovery.** Consider retained sources, derivatives and references in the candidate's unit, including terminal and already purged imports with surviving references. Rule out a batch only when reliable evidence covers all retained sources and derivatives (including filenames, headers, samples, mapping entries and mapped values) and excludes the candidate and their prior keys. Current keys alone cannot rule out a batch. Treat unreadable, unattributed, unvisited or partially inspected data as unresolved. A6 sets hard transaction budgets for metadata and row reads, decoded records, bytes, and elapsed discovery time, shared across all candidates in that transaction. Bound the number of carried-forward batch writes by the same discovery budget. Use indexed scoped reads and bounded streaming; stop at the first exhausted limit.
- **Immediate revocation.** Under the exclusive fence, advance a unit-scoped monotonic access generation and durably record cleanup intent through the prior generation. Batch publication binds to the current generation. After erasure commits, an older generation defaults to revoked, regardless of status or whether the batch was visited. Carry forward only batches conclusively ruled out within the shared budget for every affected candidate in that unit, and only from the previously accessible generation. Atomically invalidate access to the unresolved remainder without enumerating, updating, or queuing one job or outbox row per batch. All import readers and writers enforce this rule with fresh state. History may show safe action counts, codes and line numbers, while source data, candidate-derived details and links are hidden and active revoked batches cannot resume.
- **Durable cleanup.** Record the scoped generation cutoff, erasure request reference and resumable cursor in the erasure transaction, with no source values or identity keys in the work payload. The worker pages revoked batches and rows through the cutoff in bounded transactions. It cancels active batches, clears derivatives and candidate and application references in bounded pages, and detaches each object reference atomically with its durable deletion intent through the existing `object_deletions` outbox. Clear all identifying row links and evidence for unresolved batches so cleanup does not depend on recovering erased keys. Advance the cursor only with durable changes. Recover unfinished work from durable intent even when job delivery is lost, and retry failed cleanup and deletion idempotently. A later erasure cannot reopen an older generation, and a cleanup retry cannot touch a carried-forward or newly published batch. Other tenants, other units, and carried-forward batches remain accessible.
- **Fence order.** The CTO's ADR must place a shared import-access and exclusive erasure fence at the organization's import boundary. Manual erasure takes it in its final erasure transaction after any required authorization guard and before the first candidate lock; a request deferred for legal hold takes it at execution. Scheduled erasure and retention take it in the scoped worker transaction before any due-work query that locks candidate rows, including `FOR UPDATE SKIP LOCKED`. Unlocked discovery may identify proposed work but the transaction rechecks eligibility under its locks. Use one organization per transaction, acquire the fence once, then lock selected candidates in ascending ID order. Preserve ADR 0010 §5's final number-lock rules, including sorting all affected digests in a multi-candidate transaction or committing each candidate separately with a fresh fence. Apply this order by amending the common erasure entry points under A6, before a provider would run under a candidate lock (ADR 0004 §7).
- **Fence coverage.** Guard upload publication, inspection, source and derivative reads, report and export generation, preview publication, commit and purge. A registry export that also locks a candidate acquires the import-access fence first. Access checks use fresh state after fence acquisition. Reads finish before erasure can take effect or abort with buffered data discarded, including any export or report still being assembled. Erasure atomically revokes access and records cleanup intent; subsequent cleanup clears derivatives and queues physical deletion. A row that commits first is visible to ordinary erasure. If erasure wins, stale input cannot recreate the candidate or write an application, audit or notification. Bind upload admission and queued work to the access generation. A stale upload cannot publish. Work admitted for a carried-forward batch may continue only after revalidating both the batch and work revisions under the fence. Work admitted for a revoked batch stops. Use bounded reads and waits so a stalled file read cannot hold erasure open indefinitely.
- **Data minimization.** The registry's schema coverage includes the import tables. Test with a canary to show import PII appears in no log line, Problem Details body, job payload, or `audit_logs` details.

### 7.10 Candidates without an email (CE, S1 and S2)

The import's only message to a candidate is the privacy notice owed on creation (GDPR Art. 14, LGPD; consent spec §7.12, P10). Stage-entry automations never run for an import (§7.7 rule 6). A merge that adds an email or a phone sends the key change notice of consent spec §7.1 to the candidate's other contact key, by that section's own channel rule (an email, or the code channel, else recorded as `key_notice.undelivered`); a merge that adds no contact key sends nothing. So the no-email behavior is the notice's, and the import never skips it:

- **Rows without an email are accepted** when they have another identity key (§6.2, §6.3), and are deduplicated by those keys (§6.4).
- **The notice goes by the first channel that works** (consent spec §7.12): the email; else the phone, by the code channel in the `notice` lane, when the organization has one (ATS-002 I3; until then there is none); else nothing is sent and the candidate's notice is `undelivered` with `no_address` (no email and no phone) or `channel_unavailable` (a phone, no code channel), due 30 days after creation, shown on the candidate page with "Record notice given".
- **The preview counts each channel before anything is written** (§7.4 `notices`): `email` (created candidates with an email), `phone` (no email, a phone, and a code channel in the organization at the dry run), and `undelivered` (the rest). The dry run reads whether a code channel exists; the commit records what the create function decided, and `changed_since_preview` does not cover a channel added in between.
- **A large phone-only import is paced, not dropped.** Phone notices spend the day's `notice` lane and at most 2 per number per day (consent spec §7.12, P21); a notice the lane refuses stays `pending` ("deferred") and a later day's sweep sends it, within its 30-day due date. The preview and the commit confirmation say so when `notices.phone` is above zero.
- **Undelivered notices are staff work, stated up front.** The confirmation (S4) states how many created candidates will have no notice delivered and that staff must give it another way within 30 days; the result repeats the count and says that each such candidate's page carries the warning and "Record notice given", and that the candidates list flags the notice as overdue after its due date (consent spec §7.12).

## 8. Edition split

| Part | Edition |
| :--- | :--- |
| Batches, inspection, mapping, validation, the planner, the preview, the commit worker, purge | CE |
| Import pages | CE |
| Legacy system connectors and historical stage timelines | Phase 2 (§12; EE when built) |

Nothing in this epic imports from `ats-ee`. The edition parity transcript gains an upload, a mapping, a preview, and a commit (S1, S2).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → (S2, S3) → S4**. Backend engineers take S1 and S2; the frontend engineer takes S3 as soon as S1 is merged, in parallel with S2, and S4 after S2 and S3. S1 delivers the batch, mapping, and preview contract that S3 builds on; S2 delivers the commit contract that S4 builds on.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Size (changed lines, estimate) | Depends on | Waits for |
| :--- | :--- | :--- | :--- |
| S1 Import batches, mapping, Country Pack validation, the planner, and the dry-run preview (the API contract) | 2,500 | ATS-002 I1 (the four identity keys, their normalizers, the tax ID digest, the per-key `409`, lookup by key); ATS-005 S2 (the upload path); ATS-004 S1 (`applications`, stages, the first active stage) | ADR: A4, A5, A6 |
| S2 Commit worker, stop, purge on completion, candidate data, and the epic's verification gate | 2,000 | S1; ATS-004 S2 (stage-entry automations, which the commit must not run) | ADR: A1, A2, A3, A6 |
| S3 Upload, column and value mapping, and preview pages | 2,000 | S1 (the contract it builds on); ATS-002 S9 (the candidates pages, on `main`) | — |
| S4 Commit, progress, result, and history pages, and the epic's journey | 1,300 | S2, S3 | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-004 S1 to S8; ATS-005; ATS-006; ATS-007; ATS-008; ATS-011; ATS-012; ATS-015 |
| :--- | :--- |
| S1 | Tables: `candidates` and `applications` (read only), `audit_logs` (new actions), `object_deletions`. Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004, ATS-005, ATS-008, ATS-011, ATS-012, ATS-015 add permissions), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the problem types (`crates/ats-api/src/error.rs`), the Country Pack directories (`crates/ats-core/src/country_packs/*/imports/`, new; ATS-005, ATS-008, ATS-011, ATS-012, ATS-015 add their own subdirectories), the identity normalizers and the lookup by key of ATS-002 I1 (`crates/ats-core/src/candidates/identity.rs`, `normalize_phone`, the tax ID digest; read only), the privacy profile combination (`crates/ats-core/src/country_packs/privacy.rs`; read only), `crates/ats-workers/src/lib.rs` (the `imports.*` jobs; ATS-004 S2, ATS-005, ATS-012, ATS-015 add jobs there), the multipart upload path of ATS-005 S2 (A4), the candidate data registry and erasure entry points (A6), the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`), the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `Cargo.toml` and `Cargo.lock` (the CSV parser and the Windows-1252 decoder, A4), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, `frontend/src/locales/en-US.json` and `pt-BR.json` (the error and warning messages), a new file in `migrations/`. |
| S2 | Tables: `candidates` (created; `last_activity_at`), `applications` and `stage_transitions` (created through the pipeline functions), `stage_automation_runs` (asserted untouched), `pipeline_events` once ATS-004 S6 is merged, `audit_logs`, `object_deletions`. Files: the pipeline intake and move functions in `crates/ats-core/src/pipeline/` (the new dispatch, A2; ATS-004 S2, S6, S7, ATS-005 S2, ATS-015 S2 change them), the candidate create function in `crates/ats-core/src/candidates.rs` (the activity date, A3; ATS-002 I1 and I3 and ATS-005 S2 change it), the provider list (`crates/ats-core/src/privacy/registry.rs`), `crates/ats-workers/src/lib.rs`, the edition parity transcript, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`. |
| S3 | Files: the router tree (`frontend/src/routes/_app/candidates/`; ATS-005 S5 changes the candidate page), the candidates list page (an "Import" action), the locale bundles, `frontend/e2e/fixtures/` (the import files). |
| S4 | Files: the router tree under `frontend/src/routes/_app/candidates/import/` (S3's), the locale bundles, `frontend/e2e/fixtures/`. |

### S1. Import batches, mapping, Country Pack validation, the planner, and the dry-run preview (backend; full gate)

Depends on: ATS-002 I1, ATS-005 S2, ATS-004 S1. Delivers the batch, mapping, and preview contract that S3 builds against.

1. Migration adds `import_batches` and `import_rows` per §5.1 and §5.2 (with S2's columns, nullable or defaulted, so S2 adds no migration), under forced row-level security, with `CHECK` constraints on every closed set, the partial unique index of one `committing` batch per unit, and composite foreign keys that never cascade from `candidates` or `applications`; the schema test covers both tables.
2. `imports.manage` in the role matrix, its snapshot, the multi-tenant spec §6.2 table, and `GET /v1/roles`; an API key never gets it (property test over every key scope).
3. The operations of §7.3 and §7.4 with their errors and regenerated OpenAPI and frontend types. Verify size and binary limits during bounded upload, orphan cleanup on rollback, `import-limit`, and immediate access revocation on cancel (§7.8).
4. Inspection (§6.1, §7.5): format, encoding, and delimiter detection (tests per format, encoding, and delimiter, including a Windows-1252 `;` file with `ç` and `ã`, a quoted field over three lines, a byte order mark), every `failure_code` (one test each), the header synonyms of the generic, `us`, `eu`, and `br` packs, and `suggested_mapping`.
5. The mapping rules of §6.2 (one test per `mapping.*` code, including a file with a phone column and no email column, which maps); an override of format, encoding, or delimiter re-inspects. With barriers, let the previous job return a success and, separately, a failure after it has been superseded while the new revision is still inspecting. Neither result changes status, revision, source access, failure code, or derivatives. Only the current job publishes.
6. Row validation of §6.3 through the Country Pack rules and the identity normalizers (one test per code; `candidate.identity_required` for a row with every key empty; tax ID test vectors per pack; phone variants per pack; LinkedIn URL variants; each `date_format`).
7. The planner of §6.4 and its **deduplication proptest** (all six properties), plus example tests for each rule: an email in another case and with spaces merges; a phone-only, a tax-ID-only, and a LinkedIn-only row each create, and merge on a second file; a row whose email and phone belong to two candidates is `candidate.key_held` listing both; a row whose phone belongs to a candidate with another email is `candidate.key_mismatch`; a key the candidate lacks is added (`key_added`) and a later row of the file with only that key merges into the same candidate; two rows of the file with the same key and job; the rule 6 read projection for preview rows, batch and list summaries, and error reports. Compare a different reader with fewer grants to the creator, then change visibility after persistence and read again. As a fully privileged owner, assert against the decoded preview response and CSV headers and cells that the allowlists apply. Seed tax-ID rows and a multi-key conflict, and assert that raw tax IDs, keyed digests and internal match evidence are absent while allowed presence markers, visible key kinds and generic outcomes remain. Verify that hidden match keys, field details, IDs, links, messages and derived counts are absent while generic outcomes and source errors remain; `retention_expired` under each pack's profile.
8. Verify the dry run of §7.4 with a stale mapping update and a concurrent identity update between lookup batches. All lookups see one read-only snapshot. A stale plan writes nothing. The dry run writes only the import tables. Test formula neutralization and a 50,000-row file in a unit with unrelated candidates and applications, plus the same key in another unit. Assert exact outcomes and counts, use of scoped indexed lookups with at most 1,000 keys per query, and that no unrelated population is loaded. A 50,001-row file fails with `file.too_many_rows`.
9. Status transitions as conditional updates, with the two-connection tests of §7.1 (mapping against cancel, cancel against dry-run completion).
10. Cross-tenant proptest and route coverage, the canary test of §7.9 for inspection and preview, and edition parity for upload, mapping, and preview. Exercise export of a source-only row, samples and mapped values in a mixed-candidate file when source-time attribution is established. A historical row for a different subject whose contact key now belongs to the exported candidate contributes neither cells nor provenance, even if the planner associates it with the exported candidate. Erase during inspection and during preview publication with two connections. Assert revoked access, cleared derivatives, no stale publication, and durable deletion intent. Test an in-flight upload and report or export read against the same fence, ambiguous or incomplete provenance, a corrected identity with positive lineage, a corrected identity without historical lineage, and PII present only in a retained artifact even when the source is gone. Create retained terminal history beyond the transaction budget, with a separate fixture for previously purged history that retains references. Assert bounded transaction work and durable intent without per-batch writes for the unvisited suffix. Before cleanup runs, verify every unresolved batch denies source and report access, omits identifying history and export details, and cannot resume. Preserve a batch reliably ruled out and another tenant, and admit a new batch after the fence advances. Interrupt and retry cleanup across several bounded pages and a second erasure. Verify every revoked artifact and reference is cleared and deletion failure retries without touching spared or new batches. Exercise production manual, due scheduled and retention entry points under the common fence, including a multi-candidate retention batch.

### S2. Commit worker, stop, purge on completion, candidate data, and the epic's verification gate (backend; full gate)

Depends on: S1, ATS-004 S2.

1. The commit operation of §7.6 with its permission checks, the single-commit race test, `import-in-progress`, and `import.nothing_to_commit`.
2. Verify per-row authority and writes (§7.7). Exercise both guard acquisition orders at the production entry points for membership removal, a role or grant reduction, and account deactivation. If revocation wins, the row writes no effects. If the row wins, its effects and outcome persist and revocation prevents the next row that starts after it commits. Reject a mismatched tenant or unit and reuse of the import principal outside its transaction or operations. Cover preview drift (a concurrent match merges, contradictory keys error, a closed job errors with no partial write) and import racing Fast Apply with the same phone (one eligible holder, no deadlock). Use transaction barriers for import racing an ordinary move on an existing application, and new intake with a noninitial target racing ordinary intake or job closure. Verify the job, application, stage and phone lock order at the writer boundaries, unchanged existing stage history, and exact intake and move effects for a new application.
3. Verify durable ordered progress with concurrent duplicate deliveries, stale ownership, a transient failure before row commit, and lost acknowledgment after row commit. Assert one outcome and one set of effects per row, a single finalization, and the same graph as an uninterrupted run. Commit a file of more than 200 rows across invocations and assert the first invocation commits at most 200 and a durable continuation finishes it.
4. The dispatch of A2: a job whose stages have automations gets no `stage_automation_runs` row and no queued `pipeline.stage_entry` job from an import, and its imported applications, transitions, and audit match ordinary pipeline writes. Once ATS-004 S6 is present, retry across a durable boundary with several rows for the same job and verify one grouped notification per job for that boundary. The privacy notice of §7.10: one email per created candidate with an email (Mailpit counts them); a created candidate with only a phone and no code channel gets `undelivered` `channel_unavailable`, one with only a tax ID or a LinkedIn URL gets `undelivered` `no_address`, each with its due date and audit row; `summary.commit.notices` matches; a merge that adds no key sends nothing; a merge that adds a phone to a candidate with an email writes `candidate.contact_key_changed` and sends the key change notice to that email (Mailpit), and the phone is not enrolled (tests).
5. Test activity and retention with the injected clock: a candidate-only creation with a mapped date uses the existing retention calculator, a future date is rejected, and an application uses ordinary activity. Include a candidate-only merge to confirm ordinary update behavior.
6. Stop during `committing` (§7.6), completion counts, `audit_logs` actions, purge on completion and expiry with the injectable clock (§7.8).
7. Extend §7.9 coverage to committed provenance and both orders of the commit/erasure race through manual, scheduled and retention erasure entry points, including a retention batch with several candidates and shared phone digests. Reapply the §7.4 read-visibility cases to committed rows and reports. Assert the commit-result response and CSV allowlists directly as a fully privileged owner with processed tax-ID and multi-key conflict rows. Check that projected outcome and allowed display fields remain and that raw tax IDs, keyed digests and internal evidence are absent. When erasure wins, assert no stale candidate recreation, application, or notification effect and no subsequent read from the batch. When the row wins, verify erasure covers the newly recorded candidate data and the original file. Assert reliably excluded batches and other tenants are unaffected. Run the canary test over commit.
8. **Differential test (the epic's gate):** see §10.
9. **Idempotency test (the epic's gate):** see §10.
10. Cross-tenant proptest; route coverage; the edition parity transcript gains a commit and its result.

### S3. Upload, column and value mapping, and preview pages (frontend)

Depends on: S1. It runs in parallel with S2.

1. "Import candidates" on the candidates list, shown with `imports.manage`, opens `/candidates/import/new`: a drop zone and file picker for `.csv` and `.json` (25 MiB stated), upload progress, then the batch page.
2. `/candidates/import/$importId` is a stepper (Upload, Map columns, Map values, Preview, Import) that follows the batch status, polling while it is `inspecting` or `validating` (TanStack Query `refetchInterval`, stopped when the status settles; no `sleep` in tests).
3. **Map columns:** one row per file column with its header, up to 5 samples, and a target select (LinkedIn profile URL among the targets; the rule "Map at least one of email, phone, tax ID, or LinkedIn URL" shown until one is mapped); suggested targets are pre-selected and marked "Suggested"; the detected format, encoding, and delimiter with an override; defaults (country, locale, date format); the mapping rules' messages next to their controls; Continue sends the `PUT` with `expected_mapping_revision` and handles `409` by reloading.
4. **Map values:** for the job column, every distinct value with its row count and a select of the unit's jobs (open jobs first, others marked with their status) or "Import without an application"; for the stage column, the distinct values per mapped job with a select of its stages. A truncated list (more than 500 values) says so.
5. **Preview:** summary tiles (new candidates, merged into existing, new applications, skipped, errors, and privacy notices by email, by phone, and not deliverable, the last with "Staff must give these another way within 30 days"); tabs by action and a "With warnings" filter; a virtualized table (TanStack Table) of line, name, the row's keys (email, phone, LinkedIn URL, and "Tax ID" when present, never its value), job, stage, action, the keys a merge matched on, and the messages of each error and warning with the column header, a `candidate.key_held` or `candidate.key_mismatch` error linking only candidates present in the caller's projected response; "Download error report"; "Edit mapping" back to the mapping steps.
6. A failed inspection shows the reason in plain words and a way to upload another file. Cancel discards the batch after a confirmation. When source access is revoked, stop preview and mapping actions and remove cached source values and report controls from the page on the next response.
7. Playwright E2E `frontend/e2e/import-preview.spec.ts`, in `en-US` and `pt-BR`, Light and Dark: a Windows-1252, semicolon-separated file with Portuguese headers is suggested its mapping; values mapped; the preview shows the expected counts for create (including a row with a phone and no email), merge (an existing candidate with the same email in another case), skip, and error, the notice counts by channel (the phone-only row counted as not deliverable, no code channel in the test organization), a line-level error with its column (an invalid CPF), and a row refused with `candidate.key_held` naming two candidates; the error report downloads. A revoked-batch fixture removes preview values and report controls after refresh. In an authorization fixture that permits import reads with limited candidate visibility, a second reader sees generic conflict text and no hidden candidate links in the preview or identifying details in the download. Axe checks on each step.

### S4. Commit, progress, result, and history pages, and the epic's journey (frontend)

Depends on: S2, S3.

1. **Import:** a confirmation dialog states what will happen (the counts; how many existing candidates get a key added and are told so; the privacy notices by channel, how many cannot be delivered and must be given another way within 30 days, and, when some go by phone, that they may be spread over several days; that error rows are skipped, that consents are not imported, and that stage emails are not sent), and commits with `expected_preview_revision`; `409` reloads the preview with a message.
2. **Progress:** a progress bar from `processed_rows` and `row_count`, polled while `committing`; "Stop import" with a confirmation explaining that imported rows stay.
3. **Result:** the commit counts, the notices by channel with the undelivered count stated as staff work (§7.10), rows changed since the preview (filter), links to the candidates list and to the job boards of the imported applications, the error report, and the purge date. Show only links present in the current caller's projected result.
4. **History:** `/candidates/import` lists the unit's batches (file name, status, counts, created by, dates) with links; a revoked batch shows its counts and says its file and values are unavailable. When `purged_at` is set, say the application data was cleared.
5. Playwright E2E `frontend/e2e/import-commit.spec.ts`, in `en-US` and `pt-BR`, Light and Dark: commit the S3 file, watch the progress to completion, find the new candidate in the candidates list and the imported application in its mapped stage on the job's board, see the merged candidate with the new application; **upload the same file again and see a preview with nothing to create or merge**. In an authorization fixture, repeat the result and report read after candidate visibility is reduced while import read access remains. The result hides affected links and the fresh report omits hidden details. In a revoked-batch fixture with cleanup still pending, verify safe history and no report control or cached source values after refresh. Axe checks.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. New dependencies (the CSV parser and the Windows-1252 decoder, A4) go to the CTO before they land, with their licenses on the `deny.toml` allow list.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- **Differential test (S2).** A proptest generates a business unit with open jobs and their stages (some with stage-entry automations disabled, so both sides compare equal), existing candidates (each with a random non-empty subset of the four identity keys, some without an email), existing applications, and a file of rows: emails repeated in other cases and with spaces, phone formatting variants, LinkedIn URL variants, rows with any subset of the four keys (rows with no email, and rows with no key), keys that point to two candidates, keys that contradict their holder, invalid values of every field, rows with and without a job and a stage. From the same starting database, run A imports the file and commits it; run B is a reference driver that, for each row in line order, calls the REST API as a person would: `POST …/candidates` with the row's keys; on `201` that is the row's candidate; on `409 candidate-key-held` whose `conflicts` name exactly one candidate, it reads that candidate (`GET …/candidates/{candidate_id}`) and uses it unless one of its keys differs from the row's (then the row is refused, as `candidate.key_mismatch`), adding the row's keys it lacks with `PATCH …/candidates/{candidate_id}`; with two or more, the row is refused; then `POST …/jobs/{job_id}/applications`, then `move-stage` when the row's stage is not the first. The driver does not use the planner. **The two databases hold the same `candidates` and `applications` graph:** the same candidates by their set of identity keys (name, email, phone, LinkedIn URL, tax ID kind and digest, country, locale, privacy notice outcome, anonymization), the same applications by candidate key set and job (current stage, source, `created_by`, and the ordered `stage_transitions` with their stages and `moved_by`), and the same `audit_logs` actions per candidate; and each row's committed action matches the driver's outcome (created, merged, skipped, or the refusal the REST call got). IDs and clock timestamps are excluded, nothing else; generated files do not map `last_activity_on`, which has its own test (S2 item 5).
- **Idempotency test (S2).** Import a file and commit it; upload the same bytes again as a new batch: its preview has no `create` or `merge` row, every other row is `skip` (`already_imported` or `no_change`) or the same `error`; committing is refused with `import.nothing_to_commit`, and the database is unchanged, timestamps included. Also: two concurrent commit requests of one batch give one `202` and one job; a commit interrupted and resumed gives the uninterrupted run's graph (S2 item 2).
- `proptest`: the deduplication planner (S1, §6.4); zero cross-tenant access (S1, S2); the differential test (S2).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: **upload, mapping, and dry-run preview with line-level errors** (S3); **commit, progress, result, and the re-import that changes nothing** (S4).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-023 S1 | Migration importer API: CSV and JSON upload and inspection (format, encoding, delimiter, columns), column and value mapping with header suggestions per Country Pack, Country Pack row validation, the deterministic deduplication planner over the four identity keys (rows without email accepted), the dry-run preview with line-level errors and a formula-safe error report, `imports.manage` | `cargo test -p ats-core -p ats-api -p ats-workers` (deduplication proptest, inspection formats and revision races, validation codes, 50,000-row preview, current read visibility, preview and CSV allowlists, source-time export attribution, bounded erasure across terminal history and resumable cleanup, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-023 S2 | Import commit worker: resumable, exactly once per row through the REST API's core functions, re-decided at commit, no stage-entry automations, privacy notices by email, phone, or recorded as undelivered, stop, purge, candidate data provider; the differential and idempotency tests | `cargo test -p ats-core -p ats-api -p ats-workers` (differential proptest against REST submissions, idempotency on re-import, duplicate delivery and resumption, authorization and pipeline lock order, commit/erasure races including retention, current result visibility, commit-result and CSV allowlists, Mailpit) | Full (existing E2E suite) |
| ATS-023 S3 | Import pages: upload, column mapping with suggestions, value mapping to jobs and stages, dry-run preview with counts, line-level errors, and the error report | `frontend/e2e/import-preview.spec.ts` (includes a second reader with limited visibility and source revocation) | Full (UI) |
| ATS-023 S4 | Import pages: commit confirmation, progress and stop, result, history, and the re-import that changes nothing | `frontend/e2e/import-commit.spec.ts` (includes a result read after visibility changes and history before erasure cleanup) | Full (UI) |

## 11. Decisions

### 11.1 Board questions

None. Every acceptance criterion of the epic is in a slice. Revision 2 applies the Board's rule that a candidate's email is optional (ADR 0010): rows without an email import when they have another identity key, and their privacy notice goes by phone or is recorded as undelivered for staff to give another way, never skipped (§7.10). For the Board's information, reported on the epic issue: the guided connectors to Greenhouse, Lever, Gupy, and Compleo named in the epic's title, and the migration of historical stage timelines named in its license scope, are not in its deliverables or gate and are Phase 2 (§12); their CSV or JSON exports import through this epic. Jobs are not created by an import (they keep the approval gate), consents are never imported, and a person erased in Talvoro who is still in a legacy export would be imported again as a new candidate (an erasure suppression list is Phase 2, §12).

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | Define the import principal, guarded authority check, claim and progress protocol, and retry and continuation fencing. | Hold the shared authorization guard through each row commit and serialize with membership, role, grant and account revocation. Mint the principal only after current authority is rechecked. Use one row per write transaction and at most 200 rows per invocation. Serialize claim and progress, commit effects and outcome together, and keep transient failures retriable (§7.7). | S2 |
| A2 | Define import-scoped suppression and durable grouping of board notifications. | Use the existing pipeline writer with suppression scoped to the import principal. Preserve state, transitions, and audit. Write zero automation runs and jobs. Group board notifications by job at a durable progress boundary once ATS-004 S6 lands (§7.7). | S2 |
| A3 | Define the candidate-only activity override and apply the existing lock order. | Validate against the injected clock, reuse the retention calculator, and preserve ordinary application activity. Compose the new-intake path and initial move without taking an earlier lock after the job or stages. For an existing application take its lock before the job. Follow ADR 0014 A2, ADR 0008 §3 and ADR 0010 §5, with the number lock last (§7.7). | S2 |
| A4 | Select and audit bounded parser and decoder dependencies, and reuse the upload path. | Reuse ATS-005 S2 bounded multipart upload and orphan cleanup. Stream CSV and JSON with the limits in §6.1. Exact dependency versions are subject to the repository's dependency audit and license gate. | S1 |
| A5 | Define bounded preview lookups and publication fencing. | Use scoped indexed key lookups of at most 1,000 keys per query in one read-only snapshot. Fence inspection success and failure by source and mapping revision. Publish preview separately under revision and erasure checks. Persist scoped evidence and project allowlisted API and CSV fields using current visibility at read time (§7.4–§7.5). | S1, S2 |
| A6 | Define import artifact discovery, privacy registry integration, and the shared fence for readers, writes, and erasure. | Specify source-time subject evidence for export and shared discovery budgets per erasure transaction. Amend ADR 0004 §7 to support scoped generation revocation with durable bounded cleanup and the existing object-deletion outbox. Specify the fence order at manual, scheduled and retention entry points and cover multi-candidate ordering (§7.8–§7.9). | S1, S2 |

This spec is security-sensitive (bulk writes of candidate PII, a background worker acting for a user, uploaded files, a downloadable report built from uploaded content): its pull request gets the one adversarial pass before any code.

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | The import writes only through the REST API's `ats-core` functions, so an imported record is indistinguishable from one a person entered, and every rule of those functions (validation, locks, audit, the privacy notice) applies. |
| P2 | Deduplication uses the four identity keys of ADR 0010 alike: a row attaches to the one candidate that holds its keys, when it contradicts none of that candidate's keys. A row whose keys point to two candidates, or that contradicts the one it points to, is an error with every colliding key, never merged. A merge never overwrites a stored value; it adds a key the candidate lacks, audited and announced like any staff write, so a re-import of the same file changes nothing. |
| P3 | An imported key is held like a key staff typed (ADR 0010 §3, §4): a key that another candidate of the unit holds is never taken, and an import never enrolls a phone (consent spec §7.4). |
| P4 | The dry run is mandatory, and the commit decides every row again against the state at commit time, so a preview that went stale never duplicates a record. |
| P5 | Error rows never block the rest of the file: they are skipped and reported, and the person fixes them and imports the corrected rows (a re-import skips what is already there). |
| P6 | No stage-entry automation runs for an imported application; each created candidate is still owed the privacy notice, because the law requires it (GDPR Art. 14, LGPD): by email, else by phone, else recorded as undelivered for staff to give another way within 30 days. The preview states how many by each channel (§7.10). |
| P11 | A file without an email column imports: a row needs a name and one identity key (ADR 0010 §1). |
| P7 | Consents are never imported, and data already past its retention under the Country Pack is never imported. |
| P8 | Imports need a person (`imports.manage`, users only) and one unit commits one batch at a time. |
| P9 | Purge revokes access to the source, clears stored source data and mapped values, and queues permanent deletion. Erasure can purge sooner than routine expiry (§7.8–§7.9). |
| P10 | Jobs are mapped, not created; an application can be imported only into an open job, in any of its active stages. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| The four identity keys on `candidates` (email optional, `phone` unique per unit, `tax_id_kind` and `tax_id_digest`, `linkedin_url`), their normalizers in `ats_core::candidates::identity`, the per-key `409 candidate-key-held` with its visibility rule, the exact lookup by key, `candidate.identity_required`, and the privacy notice outcomes `no_address` and `channel_unavailable` (ADR 0010 §1 to §3, §7, §8; consent spec §7.1, §7.12) | ATS-002 I1 | S1, S2 |
| The advisory lock on the email's proof-key digest (career site spec A2) | ATS-005 S2 | S2 |
| The code channel, the `notice` lane, `privacy_notices`, and the number lock (ADR 0010 §5, §7) | ATS-002 I3 | S2 (not required: before I3 a phone-only notice is `channel_unavailable`, §7.10) |
| The bounded multipart upload path, orphan ownership and cleanup (ADR 0014 A5), and use of the standalone object deletion path | ATS-005 S2 | S1 |
| `applications`, `pipeline_stages`, `stage_transitions`, the intake function with its `Enqueue` and `Hold` dispatch, and the move function with its locks | ATS-004 S1 | S1, S2 |
| Stage-entry automations and `stage_automation_runs` | ATS-004 S2 | S2 |
| Live board events | ATS-004 S6 | S2 (only once merged) |
| Open jobs and `jobs::accepts_applications` | ATS-003 S3 (through ATS-004 S1) | S1, S2 |
| The guarded `TenantTx` | ATS-001 S8a1 (through ATS-004 S1) | every slice |

Already on `main`: tenancy, `AuthContext`, `TenantTx`, roles, and the cross-tenant proptest harness (ATS-001); the Country Pack engine, the country list, and the person tax ID rules (ATS-001 S3); candidates, the privacy notice email, privacy profiles and retention, `audit_logs`, export, erasure, and the retention sweeper (ATS-002 S1 to S3, S7); the staff candidate pages (ATS-002 S9); object storage with signed URLs and `object_deletions` (ATS-000 S3, ATS-002 S7); email with the Mailpit harness (ATS-000 S6); the Underway worker; ADR 0008 (lock order, the staff principal).

## 12. Phase 2

Beyond the epic's acceptance criteria; no ticket in this epic.

- **Guided legacy connectors (EE):** reading jobs, candidates, and applications directly from Greenhouse, Lever, Gupy, and Compleo through their APIs, behind a pluggable connector trait, with saved mappings per system.
- **Historical stage timelines (EE):** importing each application's past stage moves with their original dates, for funnel reports over pre-migration data.
- Saved and shared mapping templates.
- Importing resumes and documents (a ZIP archive referenced by the rows).
- Importing jobs as drafts that go through the approval gate.
- Filling an existing candidate's empty country or locale on merge.
- An erasure suppression list (keyed digests of erased identity keys) that warns before re-importing an erased person.
- Asking imported candidates for talent pool consent in one campaign.
- JSON Lines, XLSX, and encodings beyond UTF-8 and Windows-1252.
- Undoing a committed import.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Migration importer" section.

- **Import batch**: one uploaded CSV or JSON file and everything done with it, from inspection through mapping, preview, and commit.
- **Inspection**: the reading of an uploaded file that detects its format, encoding, delimiter, columns, and row count, and suggests a mapping.
- **Column mapping**: the choice of the Talvoro field each column of a file fills.
- **Value mapping**: the choice of the job, or the stage of a job, that each distinct value of the job or stage column stands for.
- **Header synonym**: a column header that a Country Pack recognizes as a Talvoro field, used to suggest a column mapping.
- **Import planner**: the pure function that decides, for each row and against the unit's existing records, whether the row creates, merges, skips, or is refused.
- **Dry-run preview**: the planner's result for every row of a batch, with counts and line-level errors, computed before anything is written.
- **Merge (import)**: a row whose identity keys point to one candidate (existing, or created by an earlier row) without contradicting any of its keys, and that adds an application, and any identity key the candidate lacks, without changing what the candidate holds.
- **Key mismatch (import)**: a row whose keys point to one candidate but disagree with one of that candidate's stored keys; it is refused, never merged.
- **Commit (import)**: the background run that writes a previewed batch, row by row, through the same core functions as the REST API, deciding each row again.
- **Changed since preview**: a committed row whose outcome differs from its preview because the unit's records changed in between.
- **Import purge**: clearing stored source and row data and queuing permanent file deletion after access has been revoked. Non-PII history remains.
