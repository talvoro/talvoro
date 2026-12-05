# Migration Importer: CSV and JSON Bulk Import with Dry-Run Preview and Deterministic Deduplication

- **Status:** Draft (revision 2: candidate email is optional, and a row is identified by any of the four identity keys of ADR 0010; §6.2 to §6.4, §7.10). Slices S1 to S4 are ready to file once this spec is merged. S1 builds on ATS-002 I1 (the four identity keys, their normalizers, the tax ID digest, and `409 candidate-key-held`), ATS-005 S2 (the upload path and the email proof-key lock) and ATS-004 S1 (`applications`, pipeline stages, the intake and move functions), neither on `main` yet (§11.4). S2 also builds on ATS-004 S2 (stage-entry automations, which the import must not run). The slices build on the architecture decisions A1 to A5 (§11.2), which the CTO answers in an ADR before S1's own code starts; S1 needs A4 and A5.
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
- the **commit worker** on Underway: chunked, resumable, exactly once per row, through the same `ats-core` functions as the REST API;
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
- **One path to the data.** The commit creates candidates, applications, and moves only through the `ats-core` functions that serve `POST …/candidates`, `POST …/jobs/{job_id}/applications`, and `POST …/applications/{application_id}/move-stage`, with their validations, locks, audit rows, and outbox writes. The importer has no SQL of its own on `candidates`, `applications`, or `stage_transitions`. This is what the differential test proves (§10).
- **One planner.** The dry run and the commit decide every row with the same pure function (§6.4); the commit decides again against the state at commit time.
- **File content is candidate PII.** The uploaded file, every cell, every mapped value, the distinct values of a column, and the error report never appear in logs, metric labels, Problem Details, `audit_logs` details, job payloads, or object keys. Job payloads carry IDs only. Column headers and the file name are staff free text under the same rule.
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
| `file_name` | text | As the browser sent it, at most 255 characters, with Unicode control (Cc) and format (Cf) characters removed. Staff free text. |
| `size_bytes`, `sha256` | bigint, text | Of the uploaded bytes. |
| `row_count` | integer, nullable | Data records (header excluded), set by inspection. |
| `columns` | jsonb, nullable | `[ { index, header, samples: [ … ] } ]`: up to 5 non-empty sample values per column, set by inspection. Samples are PII and are purged (§7.8). |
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
| `purge_after` | timestamptz | 7 days after the last change while not terminal (expiry); 7 days after `finished_at` once `completed`; `finished_at` for `cancelled`, `failed`, and `expired` (§7.8). |
| `purged_at` | timestamptz, nullable | When the file, the samples, and the row values were deleted (§7.8). |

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
| `preview_errors`, `preview_warnings` | jsonb | `[ { field, column, code, candidate_id?, conflicts? } ]` and `[ { code, field, candidate_id? } ]` (§6.5). `conflicts` is the per-key list of `candidate.key_held` (§6.4 rule 3). Codes and IDs only. |
| `matched_on` | text[], nullable | For a `merge`: the identity keys the row shares with its candidate (`email`, `phone`, `tax_id`, `linkedin_url`), so the preview says why it merged. |
| `skip_reason` | text, nullable | `already_imported`, `no_change`, `retention_expired` (§6.4). |
| `committed_action` | text, nullable | S2. The outcome at commit: `created`, `merged`, `skipped`, or `error`. Null until the row is processed. |
| `committed_errors`, `committed_warnings` | jsonb, nullable | S2. As the preview's, decided at commit. |
| `changed_since_preview` | boolean | S2. True when the commit's action or codes differ from the preview's. |
| `candidate_id`, `application_id` | uuid, nullable | The candidate the row created or merged into, and the application it created or found. Composite foreign keys; never cascade. |

- `values` holds only the mapped fields. Columns mapped to nothing are never read past inspection and never stored (data minimization).

## 6. The file, the mapping, and the planner

### 6.1 Formats and limits (S1)

- **Size:** at most 25 MiB (`413 payload-too-large` before the file is stored).
- **Format detection:** after an optional UTF-8 byte order mark, a first non-whitespace byte `[` means JSON; anything else is CSV.
- **CSV:** RFC 4180 quoting, the first record is the header, records may span lines inside quotes. The delimiter is the candidate among `,`, `;`, `\t`, `|` that splits the first 20 records into the same number of fields most often (ties in that order). The encoding is UTF-8 when the bytes are valid UTF-8, otherwise Windows-1252. A record with another number of fields than the header is a row error `row.cell_count`. Empty headers become `column_<n>`; duplicate headers get ` (2)`, ` (3)` appended.
- **JSON:** a top-level array of objects. Nested objects are flattened with `.` (`contact.email`), at most 8 levels; the columns are the union of keys in order of first appearance. A string, number, boolean, or null is a value (numbers keep their JSON text); an array value is a row error `value.array_not_supported`.
- **Limits:** at most 50,000 records, 200 columns, and 10,000 characters per value. A file over a limit, unreadable (invalid JSON, no header), or not an array ends inspection with `failed` and its `failure_code`; nothing else is stored from it.
- Parsing streams the object and never holds the whole file in memory twice (A4).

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
6. **Visibility of a conflict.** The `candidate_id`s of rules 3 and 4, and of `matched_on`, follow the per-key visibility rule of ADR 0010 §3 for the user the plan is made for (the batch's creator at the dry run, `committed_by` at the commit): a key that user does not see unmasked on the holder is left out of `conflicts` (and out of `matched_on`), and the row stays an error. The planner takes that visibility as an input, so a unit test covers a viewer who sees no key of the holder, whatever roles hold `imports.manage` today.
7. **Applications.** With a job, the row creates an application in its stage, unless the candidate already has an application to that job: then the application part is skipped, with the warning `stage_differs` when its current stage is not the row's stage (an existing application is never moved). Two rows of the file for the same candidate and job: the first creates, the later ones skip (`already_imported`).
8. **Retention.** A row without an application whose `last_activity_on`, under the effective privacy profile of the unit and the row's country (consent spec §6.3, §6.4, with the unit's `retention_days`), gives a `retention_until` in the past is skipped with `retention_expired`: data already past its retention is never imported.
9. **Actions.** `create`: the row creates a candidate (with or without an application). `merge`: the row attaches a new application, or adds a missing key (rule 2), to an existing candidate or to one an earlier row creates. `skip` (with `skip_reason`): the row writes nothing (`already_imported` when its candidate and application exist and it adds no key; `no_change` when its candidate exists, it names no job, and it adds no key; `retention_expired`). `error`: any error of §6.3, or rule 3 or 4.

Properties (proptest, S1): the plan is deterministic and independent of the order in which `existing` lists its entries; a row merges only into a candidate that holds at least one of its keys and none of whose keys it contradicts, and after the merge that candidate holds every key of the row; a row whose keys have two holders is never merged and lists every colliding key; no two candidates the plan creates share a key, and no created candidate takes a key that an existing candidate holds (the uniqueness of ADR 0010 §3); every row that has a valid key and no other error is decided by rules 1 to 4, whatever subset of the four keys it has (a row with only a phone, only a tax ID, or only a LinkedIn URL creates and merges like a row with an email); and **applying a plan and planning the same rows again gives only `skip` and the same `error` rows** (the idempotency of the planner).

### 6.5 Warnings and errors shown to staff

Each code has an `en-US` and a `pt-BR` message in the locale bundles; the API returns codes, the `field`, the `column` header, and IDs, never a value. The rows endpoint returns the row's `values` beside them, so the page shows the value next to the reason.

## 7. Contracts

### 7.1 Status machine

```
upload ─► inspecting ─► needs_mapping ─► validating ─► previewed ─► committing ─► completed
               │              ▲  │             │          │  ▲            │
               ▼              │  └─(PUT)───────┘          │  │            ├─► cancelled (stop)
             failed           └──────────(PUT)────────────┘  │            └─► failed (permission_revoked, job_failed)
any non-terminal status before committing ─(cancel)─► cancelled;  not committed by purge_after ─► expired
```

Every transition is a conditional update on the expected status (and revision), so two racing requests leave exactly one winner (tests with two connections).

### 7.2 Permissions (amends the multi-tenant spec §6.2)

`imports.manage`: owner and admin (organization-wide) and `recruiter` (in the unit). Users only, never API keys: a migration is a human decision taken on a preview, and API clients already have the per-record REST API. Every operation below needs it. The commit also needs `candidates.manage` and `applications.manage`, checked at the commit request and again in every chunk (§7.7).

### 7.3 Batches and mapping (CE, S1)

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `POST …/imports` | multipart: `file` | `201` batch in `inspecting`; `imports.inspect` queued in the same transaction | `413 payload-too-large`, `422 unsupported-file`, `409 import-limit` |
| `GET …/imports` | `?cursor&limit` (1 to 100, default 20) | `200 { items, next_cursor }`, newest first | |
| `GET …/imports/{import_id}` | — | `200` batch | `404` |
| `GET …/imports/{import_id}/values` | `?column=<index>&within_column=<index>?` | `200 { items: [ { value, within_value?, rows } ], truncated }`: the distinct trimmed values of one column (optionally per value of another), most frequent first, at most 500 | `404`, `409 import-state-conflict` (before `needs_mapping`), `410 import-purged`, `422` |
| `PUT …/imports/{import_id}/mapping` | `{ expected_mapping_revision, mapping }` (§6.2) | `202` batch in `validating`; `imports.dry_run` queued in the same transaction; a format, encoding, or delimiter change queues `imports.inspect` again instead | `409 import-state-conflict` (`committing` or terminal, or a stale revision), `422 validation-failed` |
| `POST …/imports/{import_id}/cancel` | — | `200` batch: `cancelled` and purged at once before `committing`; during `committing`, `stop_requested_at` is set and the worker stops after the current chunk (§7.6) | `409 import-state-conflict` (terminal) |

The batch response is `{ id, status, format, encoding, delimiter, file_name, size_bytes, row_count, columns, suggested_mapping, mapping, mapping_revision, preview_revision, summary, processed_rows, failure_code, created_by, committed_by, created_at, committed_at, finished_at, purge_after, purged_at }`.

Every route has a request builder in the cross-tenant proptest and a row in the route coverage test. The upload's object handling follows ATS-005 A5 (written before the transaction; an orphan swept) as decided in A4.

### 7.4 Dry-run preview (CE, S1)

`imports.dry_run` reads the file, applies the mapping, validates (§6.3), plans (§6.4), replaces the batch's `import_rows`, writes `summary`, sets `preview_revision` to the mapping revision it read, and moves the batch to `previewed`, all in one transaction that first checks the batch is still `validating` at that `mapping_revision` (a newer mapping wins; the stale run writes nothing). It writes nothing to `candidates`, `applications`, or any other table.

`summary.preview` is `{ rows, create, merge, skip, error, with_warnings, candidates_to_create, applications_to_create, notices, by_skip_reason, by_error_code, by_warning_code }`. `notices` is `{ email, phone, undelivered }` and its three counts add up to `candidates_to_create`: each created candidate is owed the privacy notice (consent spec §7.12), and the preview says by which channel (§7.10).

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET …/imports/{import_id}/rows` | `?action=create\|merge\|skip\|error&has_warnings=true&changed_since_preview=true&cursor&limit` (1 to 200, default 100) | `200 { items: [ { line, action, skip_reason, errors, warnings, matched_on, values, candidate_id, application_id, committed_action, changed_since_preview } ], next_cursor }`, by line | `404`, `409 import-state-conflict` (no preview yet) |
| `GET …/imports/{import_id}/errors.csv` | — | `200 text/csv; charset=utf-8` with a byte order mark: `line, field, column, code, message`, then the row's mapped values, for every `error` row (the commit's outcome once committed, the preview's before); messages in the caller's locale | `404`, `409 import-state-conflict` (no preview yet), `410 import-purged` |

- **No formula injection.** Every cell of the error report that starts with `=`, `+`, `-`, `@`, a tab, or a carriage return is prefixed with `'` (test with each character).
- **Line-level reporting.** Every error names the line, the field, and the column header; a file with an error in every field kind yields one entry per field (test per code of §6.3).
- `values` is `null` after purge; `errors.csv` is then `410`.

### 7.5 Inspection (CE, S1)

`imports.inspect` reads the stored file, detects the encoding and delimiter (unless overridden), counts the records, reads the headers and up to 5 samples per column, computes `suggested_mapping`, and moves the batch to `needs_mapping` (or `failed` with its `failure_code`). It is idempotent on retry: it overwrites the same columns, conditional on the batch still being `inspecting`.

### 7.6 Commit and stop (CE, S2)

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `POST …/imports/{import_id}/commit` | `{ expected_preview_revision }` | `202` batch in `committing`, `committed_by` the caller; `imports.commit` queued in the same transaction; `import.committed` in `audit_logs` with the preview counts | `409 import-state-conflict` (not `previewed`, or the revision is stale), `409 import-in-progress`, `403` (the caller lacks `candidates.manage` or `applications.manage`), `422 validation-failed` `import.nothing_to_commit` (no `create` or `merge` row) |

A second commit of the same batch, at any time, gets `409 import-state-conflict` and queues nothing (test with two concurrent requests: one `202`, one `409`, one job).

A cancel during `committing` sets `stop_requested_at`; the worker finishes the chunk in hand, then sets `cancelled`. Rows already committed stay: they are ordinary candidates and applications.

### 7.7 The commit worker (CE, S2)

`imports.commit` processes the rows in line order, in chunks of at most 200 rows (A1):

1. **Each chunk is one transaction** that checks the batch is still `committing` and that `committed_by` is an active user who still holds `imports.manage`, `candidates.manage`, and `applications.manage` in the unit. Otherwise it writes nothing more and sets `failed` with `permission_revoked` (or `cancelled` after a stop).
2. **Each row is decided again** with the planner (§6.4) against the state at that moment, so a candidate or application created since the preview (by a person, a Fast Apply, or another batch) is merged or skipped, not duplicated. Rows whose outcome differs from the preview get `changed_since_preview`.
3. **Each row is all or nothing** (a savepoint, A1): a row that fails at write time (for example a job closed since the preview, or a key that a concurrent write took, answered `409 candidate-key-held` by the unique-index backstop and recorded as `candidate.key_held` with its `conflicts`) rolls back alone and is recorded as `error` with its code; the rest of the chunk commits.
4. **Exactly once per row.** A row's `committed_action` is written in the same transaction as its effects, and the worker resumes after the last row with an outcome. A worker that stops mid-chunk (crash, deploy) redoes that chunk from its first unwritten row, and the result equals an uninterrupted run (test with a failure hook after each chunk boundary and after a row inside a chunk).
5. **Writes per row,** through the REST API's `ats-core` functions (§4): a created candidate as `POST …/candidates` creates it (with its identity keys, its `candidate.created` audit row and the other audit rows that function writes, and its privacy notice by the channel of consent spec §7.12); an application as `POST …/jobs/{job_id}/applications` creates it, in the job's first active stage, with `source = 'staff'` and `created_by` the committing user; and, when the row's stage is not that first stage, a move as `POST …/applications/{application_id}/move-stage` makes it. Locks follow ADR 0010 §5, ATS-005 A2, and ADR 0008 §3: the advisory lock on the email's proof-key digest when the row has an email, the holder candidate rows, the job `FOR SHARE`, the application, the stage, and, when the row gives a candidate a phone (created, or added on a merge), the number lock of ADR 0010 §5 as the last lock of its transaction (A1, A3). So a concurrent Fast Apply confirmation with the same email or phone resolves to one candidate, or to the row's `candidate.key_held` error.
6. **No automations.** The intake and the move run with a dispatch that writes no `stage_automation_runs` row and queues no `pipeline.stage_entry` job, and does not mark the application held or unconfirmed (A2). A migrated candidate never receives a stage email for a stage they entered in another system.
7. **Activity and retention.** A created candidate's `last_activity_at` is the commit time, as for the REST API, except a row without an application that maps `last_activity_on`: its candidate gets that date at the start of the day in the unit's time zone, so its retention runs from its real last activity (A3). An application is a hiring event (pipeline spec §4) and moves its candidate's activity as usual.
8. **Progress and completion.** Each chunk updates `processed_rows`. After the last row, the batch moves to `completed`, `summary.commit` gets `{ created, merged, skipped, error, changed_since_preview, candidates_created, applications_created, notices }` (`notices` as in §7.4, from the outcomes the create function recorded), and `audit_logs` gets `import.completed` with those counts; `purge_after` becomes 7 days later.
9. **Retries.** A transient failure retries the job (Underway, 5 attempts with backoff); after the last attempt the batch is `failed` with `job_failed`, and the rows already written stay.

Live board events (ATS-004 S6) for imported applications are recorded per job and chunk, not per row, once S6 is on `main` (A2).

### 7.8 Purge and expiry (CE, S1 for cancel and expiry, S2 for completion)

- **Purge** deletes the file (queued in `object_deletions` in the same transaction), clears `columns.samples`, sets every row's `values` to null, and sets `purged_at`. Row actions, codes, line numbers, and IDs stay as the record of what the import did.
- A batch is purged at once when it is cancelled before commit or fails, and at `purge_after` otherwise: 7 days after its last change while not committed (it becomes `expired`), and 7 days after `finished_at` once completed or stopped. `imports.purge`, a periodic Underway job, does it, and a test with the injectable clock proves each case.

### 7.9 Candidate data (CE, S2)

A provider of the candidate data registry (ATS-002 S7) claims `import_rows` by `candidate_id`: export lists, for each import row of the candidate, the batch ID, the line, the committed action, and the batch's `committed_at`; erasure sets the rows' `values` to null and keeps the IDs and codes. The schema test of unclaimed `candidate_id` tables passes. `audit_logs` rows of this epic carry IDs and counts only (canary test: a value from the file appears in no log line, Problem Details body, job payload, or `audit_logs` row).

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
| S1 Import batches, mapping, Country Pack validation, the planner, and the dry-run preview (the API contract) | 2,500 | ATS-002 I1 (the four identity keys, their normalizers, the tax ID digest, the per-key `409`, lookup by key); ATS-005 S2 (the upload path); ATS-004 S1 (`applications`, stages, the first active stage) | ADR: A4, A5 |
| S2 Commit worker, stop, purge on completion, candidate data, and the epic's verification gate | 2,000 | S1; ATS-004 S2 (stage-entry automations, which the commit must not run) | ADR: A1, A2, A3 |
| S3 Upload, column and value mapping, and preview pages | 2,000 | S1 (the contract it builds on); ATS-002 S9 (the candidates pages, on `main`) | — |
| S4 Commit, progress, result, and history pages, and the epic's journey | 1,300 | S2, S3 | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-004 S1 to S8; ATS-005; ATS-006; ATS-007; ATS-008; ATS-011; ATS-012; ATS-015 |
| :--- | :--- |
| S1 | Tables: `candidates` and `applications` (read only), `audit_logs` (new actions), `object_deletions`. Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004, ATS-005, ATS-008, ATS-011, ATS-012, ATS-015 add permissions), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the problem types (`crates/ats-api/src/error.rs`), the Country Pack directories (`crates/ats-core/src/country_packs/*/imports/`, new; ATS-005, ATS-008, ATS-011, ATS-012, ATS-015 add their own subdirectories), the identity normalizers and the lookup by key of ATS-002 I1 (`crates/ats-core/src/candidates/identity.rs`, `normalize_phone`, the tax ID digest; read only), the privacy profile combination (`crates/ats-core/src/country_packs/privacy.rs`; read only), `crates/ats-workers/src/lib.rs` (the `imports.*` jobs; ATS-004 S2, ATS-005, ATS-012, ATS-015 add jobs there), the multipart upload path of ATS-005 S2 (A4), the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`), the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `Cargo.toml` and `Cargo.lock` (the CSV parser and the Windows-1252 decoder, A4), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, `frontend/src/locales/en-US.json` and `pt-BR.json` (the error and warning messages), a new file in `migrations/`. |
| S2 | Tables: `candidates` (created; `last_activity_at`), `applications` and `stage_transitions` (created through the pipeline functions), `stage_automation_runs` (asserted untouched), `pipeline_events` once ATS-004 S6 is merged, `audit_logs`, `object_deletions`. Files: the pipeline intake and move functions in `crates/ats-core/src/pipeline/` (the new dispatch, A2; ATS-004 S2, S6, S7, ATS-005 S2, ATS-015 S2 change them), the candidate create function in `crates/ats-core/src/candidates.rs` (the activity date, A3; ATS-002 I1 and I3 and ATS-005 S2 change it), the provider list (`crates/ats-core/src/privacy/registry.rs`), `crates/ats-workers/src/lib.rs`, the edition parity transcript, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`. |
| S3 | Files: the router tree (`frontend/src/routes/_app/candidates/`; ATS-005 S5 changes the candidate page), the candidates list page (an "Import" action), the locale bundles, `frontend/e2e/fixtures/` (the import files). |
| S4 | Files: the router tree under `frontend/src/routes/_app/candidates/import/` (S3's), the locale bundles, `frontend/e2e/fixtures/`. |

### S1. Import batches, mapping, Country Pack validation, the planner, and the dry-run preview (backend; full gate)

Depends on: ATS-002 I1, ATS-005 S2, ATS-004 S1. Delivers the batch, mapping, and preview contract that S3 builds against.

1. Migration adds `import_batches` and `import_rows` per §5.1 and §5.2 (with S2's columns, nullable or defaulted, so S2 adds no migration), under forced row-level security, with `CHECK` constraints on every closed set, the partial unique index of one `committing` batch per unit, and composite foreign keys that never cascade from `candidates` or `applications`; the schema test covers both tables.
2. `imports.manage` in the role matrix, its snapshot, the multi-tenant spec §6.2 table, and `GET /v1/roles`; an API key never gets it (property test over every key scope).
3. The operations of §7.3 and §7.4 with their errors; the upload's size limit, binary refusal, and object handling (A4); `import-limit`; the cancel before commit, with the purge (§7.8).
4. Inspection (§6.1, §7.5): format, encoding, and delimiter detection (tests per format, encoding, and delimiter, including a Windows-1252 `;` file with `ç` and `ã`, a quoted field over three lines, a byte order mark), every `failure_code` (one test each), the header synonyms of the generic, `us`, `eu`, and `br` packs, and `suggested_mapping`.
5. The mapping rules of §6.2 (one test per `mapping.*` code, including a file with a phone column and no email column, which maps); an override of format, encoding, or delimiter re-inspects.
6. Row validation of §6.3 through the Country Pack rules and the identity normalizers (one test per code; `candidate.identity_required` for a row with every key empty; tax ID test vectors per pack; phone variants per pack; LinkedIn URL variants; each `date_format`).
7. The planner of §6.4 and its **deduplication proptest** (all six properties), plus example tests for each rule: an email in another case and with spaces merges; a phone-only, a tax-ID-only, and a LinkedIn-only row each create, and merge on a second file; a row whose email and phone belong to two candidates is `candidate.key_held` listing both; a row whose phone belongs to a candidate with another email is `candidate.key_mismatch`; a key the candidate lacks is added (`key_added`) and a later row of the file with only that key merges into the same candidate; two rows of the file with the same key and job; the visibility rule of rule 6 with a viewer who sees no key of the holder; `retention_expired` under each pack's profile.
8. The dry run of §7.4: one transaction, a stale run writes nothing (test: a mapping `PUT` during a dry run), nothing written outside `import_batches` and `import_rows` (test compares row counts of every other tenant table before and after), the error report with formula neutralization, and a 10,000-row file previewed in the test suite.
9. Status transitions as conditional updates, with the two-connection tests of §7.1 (mapping against cancel, cancel against dry-run completion).
10. Cross-tenant proptest over the new operations and tables; route coverage; the canary test of §7.9 for inspection and the dry run; the edition parity transcript gains an upload, a mapping, and a preview.

### S2. Commit worker, stop, purge on completion, candidate data, and the epic's verification gate (backend; full gate)

Depends on: S1, ATS-004 S2.

1. The commit operation of §7.6 with its permission checks, the single-commit race test, `import-in-progress`, and `import.nothing_to_commit`.
2. The worker of §7.7: chunks, the per-chunk permission check (test: the committing user's role is removed between two chunks → `failed` `permission_revoked`, rows of the first chunk stay), the re-decision of each row with `changed_since_preview` (tests: a candidate created by staff between preview and commit with the row's email is merged, not duplicated; one created with the row's phone and another email makes the row `candidate.key_mismatch`), the lock order of A1 and A3 for a row that gives a candidate a phone (test: a concurrent phone confirmation of the same number, neither transaction deadlocks, one candidate holds the number), the per-row savepoint (test: a job closed between preview and commit makes its rows `error` `job.not_open` and the others commit), and resumption (failure hooks after a chunk boundary and inside a chunk; the result equals an uninterrupted run).
3. **Chunk invariance:** the same file committed with chunk sizes 1, 7, and 200 gives the same graph (test through a test-only chunk size setting).
4. The dispatch of A2: a job whose stages have automations gets no `stage_automation_runs` row and no queued `pipeline.stage_entry` job from an import, and its imported applications are neither held nor `unconfirmed` (test). The privacy notice of §7.10: one email per created candidate with an email (Mailpit counts them); a created candidate with only a phone and no code channel gets `undelivered` `channel_unavailable`, one with only a tax ID or a LinkedIn URL gets `undelivered` `no_address`, each with its due date and audit row; `summary.commit.notices` matches; a merge that adds no key sends nothing; a merge that adds a phone to a candidate with an email writes `candidate.contact_key_changed` and sends the key change notice to that email (Mailpit), and the phone is not enrolled (tests).
5. Activity and retention of §7.7 rule 7 (tests with the injectable clock, a row with and without an application).
6. Stop during `committing` (§7.6), completion counts, `audit_logs` actions, purge on completion and expiry with the injectable clock (§7.8).
7. The candidate data provider of §7.9 (export lists import provenance; erasure nulls `values`); the canary test over the commit.
8. **Differential test (the epic's gate):** see §10.
9. **Idempotency test (the epic's gate):** see §10.
10. Cross-tenant proptest; route coverage; the edition parity transcript gains a commit and its result.

### S3. Upload, column and value mapping, and preview pages (frontend)

Depends on: S1. It runs in parallel with S2.

1. "Import candidates" on the candidates list, shown with `imports.manage`, opens `/candidates/import/new`: a drop zone and file picker for `.csv` and `.json` (25 MiB stated), upload progress, then the batch page.
2. `/candidates/import/$importId` is a stepper (Upload, Map columns, Map values, Preview, Import) that follows the batch status, polling while it is `inspecting` or `validating` (TanStack Query `refetchInterval`, stopped when the status settles; no `sleep` in tests).
3. **Map columns:** one row per file column with its header, up to 5 samples, and a target select (LinkedIn profile URL among the targets; the rule "Map at least one of email, phone, tax ID, or LinkedIn URL" shown until one is mapped); suggested targets are pre-selected and marked "Suggested"; the detected format, encoding, and delimiter with an override; defaults (country, locale, date format); the mapping rules' messages next to their controls; Continue sends the `PUT` with `expected_mapping_revision` and handles `409` by reloading.
4. **Map values:** for the job column, every distinct value with its row count and a select of the unit's jobs (open jobs first, others marked with their status) or "Import without an application"; for the stage column, the distinct values per mapped job with a select of its stages. A truncated list (more than 500 values) says so.
5. **Preview:** summary tiles (new candidates, merged into existing, new applications, skipped, errors, and privacy notices by email, by phone, and not deliverable, the last with "Staff must give these another way within 30 days"); tabs by action and a "With warnings" filter; a virtualized table (TanStack Table) of line, name, the row's keys (email, phone, LinkedIn URL, and "Tax ID" when present, never its value), job, stage, action, the keys a merge matched on, and the messages of each error and warning with the column header, a `candidate.key_held` or `candidate.key_mismatch` error linking each named candidate; "Download error report"; "Edit mapping" back to the mapping steps.
6. A failed inspection shows the reason in plain words and a way to upload another file; Cancel discards the batch after a confirmation.
7. Playwright E2E `frontend/e2e/import-preview.spec.ts`, in `en-US` and `pt-BR`, Light and Dark: a Windows-1252, semicolon-separated file with Portuguese headers is suggested its mapping; values mapped; the preview shows the expected counts for create (including a row with a phone and no email), merge (an existing candidate with the same email in another case), skip, and error, the notice counts by channel (the phone-only row counted as not deliverable, no code channel in the test organization), a line-level error with its column (an invalid CPF), and a row refused with `candidate.key_held` naming two candidates; the error report downloads. Axe checks on each step.

### S4. Commit, progress, result, and history pages, and the epic's journey (frontend)

Depends on: S2, S3.

1. **Import:** a confirmation dialog states what will happen (the counts; how many existing candidates get a key added and are told so; the privacy notices by channel, how many cannot be delivered and must be given another way within 30 days, and, when some go by phone, that they may be spread over several days; that error rows are skipped, that consents are not imported, and that stage emails are not sent), and commits with `expected_preview_revision`; `409` reloads the preview with a message.
2. **Progress:** a progress bar from `processed_rows` and `row_count`, polled while `committing`; "Stop import" with a confirmation explaining that imported rows stay.
3. **Result:** the commit counts, the notices by channel with the undelivered count stated as staff work (§7.10), rows changed since the preview (filter), links to the candidates list and to the job boards of the imported applications, the error report, and the purge date.
4. **History:** `/candidates/import` lists the unit's batches (file name, status, counts, created by, dates) with links; a purged batch shows its counts and says its file and values were deleted.
5. Playwright E2E `frontend/e2e/import-commit.spec.ts`, in `en-US` and `pt-BR`, Light and Dark: commit the S3 file, watch the progress to completion, find the new candidate in the candidates list and the imported application in its mapped stage on the job's board, see the merged candidate with the new application; **upload the same file again and see a preview with nothing to create or merge**. Axe checks.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. New dependencies (the CSV parser and the Windows-1252 decoder, A4) go to the CTO before they land, with their licenses on the `deny.toml` allow list.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- **Differential test (S2).** A proptest generates a business unit with open jobs and their stages (some with stage-entry automations disabled, so both sides compare equal), existing candidates (each with a random non-empty subset of the four identity keys, some without an email), existing applications, and a file of rows: emails repeated in other cases and with spaces, phone formatting variants, LinkedIn URL variants, rows with any subset of the four keys (rows with no email, and rows with no key), keys that point to two candidates, keys that contradict their holder, invalid values of every field, rows with and without a job and a stage. From the same starting database, run A imports the file and commits it; run B is a reference driver that, for each row in line order, calls the REST API as a person would: `POST …/candidates` with the row's keys; on `201` that is the row's candidate; on `409 candidate-key-held` whose `conflicts` name exactly one candidate, it reads that candidate (`GET …/candidates/{candidate_id}`) and uses it unless one of its keys differs from the row's (then the row is refused, as `candidate.key_mismatch`), adding the row's keys it lacks with `PATCH …/candidates/{candidate_id}`; with two or more, the row is refused; then `POST …/jobs/{job_id}/applications`, then `move-stage` when the row's stage is not the first. The driver does not use the planner. **The two databases hold the same `candidates` and `applications` graph:** the same candidates by their set of identity keys (name, email, phone, LinkedIn URL, tax ID kind and digest, country, locale, privacy notice outcome, anonymization), the same applications by candidate key set and job (current stage, source, `created_by`, and the ordered `stage_transitions` with their stages and `moved_by`), and the same `audit_logs` actions per candidate; and each row's committed action matches the driver's outcome (created, merged, skipped, or the refusal the REST call got). IDs and clock timestamps are excluded, nothing else; generated files do not map `last_activity_on`, which has its own test (S2 item 5).
- **Idempotency test (S2).** Import a file and commit it; upload the same bytes again as a new batch: its preview has no `create` or `merge` row, every other row is `skip` (`already_imported` or `no_change`) or the same `error`; committing is refused with `import.nothing_to_commit`, and the database is unchanged, timestamps included. Also: two concurrent commit requests of one batch give one `202` and one job; a commit interrupted and resumed gives the uninterrupted run's graph (S2 item 2).
- `proptest`: the deduplication planner (S1, §6.4); zero cross-tenant access (S1, S2); the differential test (S2).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: **upload, mapping, and dry-run preview with line-level errors** (S3); **commit, progress, result, and the re-import that changes nothing** (S4).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-023 S1 | Migration importer API: CSV and JSON upload and inspection (format, encoding, delimiter, columns), column and value mapping with header suggestions per Country Pack, Country Pack row validation, the deterministic deduplication planner over the four identity keys (rows without email accepted), the dry-run preview with line-level errors and a formula-safe error report, `imports.manage` | `cargo test -p ats-core -p ats-api -p ats-workers` (deduplication proptest, inspection per format and encoding, validation codes, dry run writes nothing, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-023 S2 | Import commit worker: chunked, resumable, exactly once per row through the REST API's core functions, re-decided at commit, no stage-entry automations, privacy notices by email, phone, or recorded as undelivered, stop, purge, candidate data provider; the differential and idempotency tests | `cargo test -p ats-core -p ats-api -p ats-workers` (differential proptest against REST submissions, idempotency on re-import, chunk invariance, resumption, permission revocation, Mailpit) | Full (existing E2E suite) |
| ATS-023 S3 | Import pages: upload, column mapping with suggestions, value mapping to jobs and stages, dry-run preview with counts, line-level errors, and the error report | `frontend/e2e/import-preview.spec.ts` | Full (UI) |
| ATS-023 S4 | Import pages: commit confirmation, progress and stop, result, history, and the re-import that changes nothing | `frontend/e2e/import-commit.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

None. Every acceptance criterion of the epic is in a slice. Revision 2 applies the Board's rule that a candidate's email is optional (ADR 0010): rows without an email import when they have another identity key, and their privacy notice goes by phone or is recorded as undelivered for staff to give another way, never skipped (§7.10). For the Board's information, reported on the epic issue: the guided connectors to Greenhouse, Lever, Gupy, and Compleo named in the epic's title, and the migration of historical stage timelines named in its license scope, are not in its deliverables or gate and are Phase 2 (§12); their CSV or JSON exports import through this epic. Jobs are not created by an import (they keep the approval gate), consents are never imported, and a person erased in Talvoro who is still in a legacy export would be imported again as a new candidate (an erasure suppression list is Phase 2, §12).

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The commit worker: chunk transactions and per-row savepoints, the resume position, exactly-once rows, the stop request, retries, and the principal the worker acts as. ADR 0008 lets only the three credential checks mint a `StaffPrincipal`, and no worker builds one today, so the worker needs its own principal for the committing user: who may mint it, what it may call, and how the permission re-check of every chunk is enforced. | Chunks of at most 200 rows in one guarded `TenantTx` each, a savepoint per row, the resume position derived from `committed_action IS NULL` in line order; **a row that gives a candidate a phone (created, or added on a merge) ends its chunk**, because the number lock of ADR 0010 §5 is held to commit and must be the last lock its transaction takes (so a phone-only file commits one row per transaction); an `ImportPrincipal` with a constructor private to `ats_core::imports`, minted per chunk only after the re-check of §7.7 rule 1 succeeds in that chunk's transaction, accepted by the candidate, intake, and move functions the commit calls, never a `StaffPrincipal`. | S2 |
| A2 | A third dispatch for the pipeline intake and move functions that writes no automation run, queues no job, and does not hold the application; and how a bulk import records live board events. | A `Suppress` variant beside `Enqueue` and `Hold` (pipeline spec §7.3), usable only by `ats_core::imports`; one live board event per job per chunk once ATS-004 S6 is on `main`. | S2 |
| A3 | The candidate create function's activity date for a candidate-only import row, and the lock order of a commit row with the identity locks of ATS-005 A2 and ADR 0010 §5. | An optional `last_activity_at` not after now, accepted only from `ats_core::imports`; retention computed from it by the existing function. Per row: the advisory lock on the email's proof-key digest when the row has an email (ATS-005 A2), the holder candidate rows, the job `FOR SHARE`, the application, the stage (ADR 0008 §3), and the number lock last when the row gives a candidate a phone, created or added on a merge (ADR 0010 §5), so the row's transaction takes no lock after it (A1). | S2 |
| A4 | The file path: the multipart upload route's 25 MiB limit and the object handling (as ATS-005 A5), streaming CSV and JSON parsing with the limits of §6.1, the CSV parser and the Windows-1252 decoder (dependencies or in-repo), and reading the stored file again for the values endpoint and the dry run. | The `csv` crate (MIT or Unlicense) and `encoding_rs` (MIT or Apache-2.0); `serde_json` with a streaming reader for the array; the object written before the transaction under a random key. | S1 |
| A5 | How the planner reads `existing` for a large unit without loading it whole: key lookups in batches, the read's isolation for the dry run, and the index that serves phone and tax ID lookups. | Batched lookups by the rows' normalized emails, phones, tax ID digests, and LinkedIn URLs, 1,000 keys per query, through the exact lookup by key of ATS-002 I1 and its per-key unique indexes (ADR 0010 §3, §8), in one `REPEATABLE READ` read-only transaction per dry run; no index of this epic's own. | S1, S2 |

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
| P9 | The file and the row values are deleted at most 7 days after the import finishes or is abandoned; the record of what was done (actions, codes, IDs) stays. Columns that are not mapped are never stored. |
| P10 | Jobs are mapped, not created; an application can be imported only into an open job, in any of its active stages. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| The four identity keys on `candidates` (email optional, `phone` unique per unit, `tax_id_kind` and `tax_id_digest`, `linkedin_url`), their normalizers in `ats_core::candidates::identity`, the per-key `409 candidate-key-held` with its visibility rule, the exact lookup by key, `candidate.identity_required`, and the privacy notice outcomes `no_address` and `channel_unavailable` (ADR 0010 §1 to §3, §7, §8; consent spec §7.1, §7.12) | ATS-002 I1 | S1, S2 |
| The advisory lock on the email's proof-key digest (career site spec A2) | ATS-005 S2 | S2 |
| The code channel, the `notice` lane, `privacy_notices`, and the number lock (ADR 0010 §5, §7) | ATS-002 I3 | S2 (not required: before I3 a phone-only notice is `channel_unavailable`, §7.10) |
| The multipart upload path and the orphan object outbox (its A5) | ATS-005 S2 | S1 |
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
- **Column mapping**: the choice of the Talvoro field each column of a file fills; columns mapped to nothing are never stored.
- **Value mapping**: the choice of the job, or the stage of a job, that each distinct value of the job or stage column stands for.
- **Header synonym**: a column header that a Country Pack recognizes as a Talvoro field, used to suggest a column mapping.
- **Import planner**: the pure function that decides, for each row and against the unit's existing records, whether the row creates, merges, skips, or is refused.
- **Dry-run preview**: the planner's result for every row of a batch, with counts and line-level errors, computed before anything is written.
- **Merge (import)**: a row whose identity keys point to one candidate (existing, or created by an earlier row) without contradicting any of its keys, and that adds an application, and any identity key the candidate lacks, without changing what the candidate holds.
- **Key mismatch (import)**: a row whose keys point to one candidate but disagree with one of that candidate's stored keys; it is refused, never merged.
- **Commit (import)**: the background run that writes a previewed batch, row by row, through the same core functions as the REST API, deciding each row again.
- **Changed since preview**: a committed row whose outcome differs from its preview because the unit's records changed in between.
- **Import purge**: the deletion of a batch's file and row values at most 7 days after it ends; the actions, codes, and IDs stay.
