# Application Integrity Signals: Cross-Stage Anti-Fraud Evidence with Zero Auto-Rejection

- **Status:** Draft (revision 17). Slices S1 to S6 start only after the spec merges and their prerequisites are met. S1 builds on ATS-004 S1 (applications), ATS-004 S3 (panel status and staff export audience), ATS-005 S2 (confirmed submissions), and ATS-002 I1 (the candidate identity model). S2 also builds on ATS-006 S1 (eligible documents and the extraction child process) and ATS-006 S2 (inbound document provenance), and S3 uses the parsed profile and consent purge from ATS-006 S1 and the panels from ATS-004 S3, checks export provenance from ATS-005 S2 and ATS-006 S2, and hooks into candidate key corrections from ATS-002 I1 (§11.4). The CTO answers the architecture decisions A1 to A7 (§11.2) before the affected slices start.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). The epic's Enterprise license scope names regional identity verification adapters (ID.me and CLEAR for the US, Gov.br and Serpro for Brazil, eIDAS for the EU). The deliverable is the opt-in adapter trait. So this epic ships the trait, the flow, and a deterministic in-repo test double. The real adapters move to Phase 2 (§12) and register through the trait. Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-021. Depends on:
  - ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADRs 0004 and 0010): candidate identity keys, consent purposes, the privacy portal, `audit_logs`, append-only tables, the candidate data registry;
  - ATS-005 (`docs/specs/career-site-and-fast-apply.md`): Fast Apply submissions, their confirmation, and documents;
  - ATS-006 + ATS-018 + ATS-019 (`docs/specs/resume-parsing-matching-and-explainability.md`, pull request #69): eligible documents, the extraction child process, the parsed profile;
  - ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008): applications, stages, panels, the application drawer;
  - ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003): tenancy, roles, Country Packs, the trusted proxy rule.

## 1. Why

Hiring teams now see resumes written by machines for people who do not exist, and interviews where the person on camera is not the person who applied. A fraud check that rejects candidates by itself makes things worse. A false alarm then silently costs a real person a job, and the law in the US, the EU, and Brazil gives that person rights against a decision taken by an automated system.

Talvoro collects **integrity signals**: small, deterministic, explainable facts about an application, each with its evidence. Examples:

- the email domain is on a list of disposable mail services;
- the phone number is a VoIP number, or the phone on a confirmed application matches another candidate's phone in the same unit;
- the PDF was written by someone whose name is not the candidate's, by a tool on a list of automated resume generators, or from the same document as the resumes of other candidates;
- the application came from a network in a country that is neither the candidate's nor the job's;
- what the candidate said in an interview about an employer, a title, dates, or a skill does not match the resume they submitted;
- an identity verification the candidate chose to take did not verify them.

None of these signals is a score. None moves, rejects, ranks, or hides an application. Each one waits in the **Integrity Signals panel** of the candidate drawer until a person marks it reviewed or dismisses it with a note. Talvoro keeps that decision in an append-only record. **Signals inform, humans decide.**

This epic delivers:

- the **signal store**: typed signals with their evidence, deterministic fingerprints, reconciliation, and the human review with its append-only record;
- **contact signals**: disposable email domains, VoIP phones, and duplicate phones on confirmed Fast Apply submissions;
- **document and network signals**: PDF author, generator, and template reuse, and the network country of a Fast Apply submission, from an IP address that is never stored;
- **cross-stage profile consistency**: the statements an interviewer records, compared field by field with the parsed resume, logging each exact mismatch;
- **opt-in identity verification**: a provider trait, the candidate's consent and portal flow, an authenticated provider completion, and a deterministic test provider;
- the **Integrity Signals panel** with evidence drill-down, "Mark reviewed", and "Dismiss with note", the interview statements form, and the verification pages;
- the **zero auto-rejection guarantee**: a source test and a property test proving that no signal ever changes an application's stage.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Signal collectors (CE).** Modular Rust collectors, each deterministic and versioned:
   - PDF metadata: author, generator tool, mass template reuse (§6.3, S2);
   - contact: disposable email domains, VoIP and shared phone numbers (§6.2, S1 and S2);
   - an anonymized IP geo signal (§6.4, S2);
   - cross-stage profile consistency (§6.5, S3);
   - the opt-in regional identity verification adapter trait (§6.6, S4).
2. **Cross-stage profile consistency (CE).** Employers, titles, dates, and skills stated in interviews, compared with the submitted resume, each mismatch logged with its exact field and values, never as a score (§6.5).
3. **Integrity Signals panel (CE).** In the candidate drawer, with evidence drill-down and a mandatory human "Mark reviewed" or "Dismiss with note", written to an immutable record (§7.3, S5).
4. **Zero auto-rejection (CE).** No signal, collector, review, or verification outcome ever moves an application, to `rejected` or anywhere else (§6.7).
5. **Verification gate (CE).** `proptest` with synthetic fraud fixtures proving deterministic emission and that no application ever moves to `rejected` automatically. Playwright E2E of panel review, dismiss with note, and the record's persistence (§10).
6. **Frontend (CE).** The panel, the interview statements form, the verification request, and the portal verification page, in `en-US` and `pt-BR`, Light and Dark (S5, S6).

## 3. Out of scope

- **Any automated decision.** No signal rejects, moves, holds, ranks, scores, hides, or filters an application or a candidate. No signal feeds the match score (ATS-006), the ranking, stage-entry automations (ATS-004), Autopilot (ATS-013), or any API that an API key can read (§6.7, §7.1).
- **Real identity verification adapters** (ID.me, CLEAR, Gov.br, Serpro, eIDAS). They are Enterprise adapters of the trait and move to Phase 2 (§12).
- **Statements from AI interview transcripts** (ATS-010). This epic's statements are recorded by people. A later epic may add a statement source through the same table (§12).
- **DOCX and image metadata.** The deliverable names PDF metadata (§12).
- **Bulk spam clustering** (SimHash and velocity, ATS-016).
- **A unit-wide review queue**, signal analytics, and custom lists per organization (§12).
- **Persisting raw IP addresses** or adding any IP-derived identifier for integrity beyond the network country (§6.4).
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core, multi-tenant, consent and privacy, job requisitions, pipeline, career site, and resume parsing specs applies:

- typed configuration, no PII in logs, the injectable clock, no `sleep`;
- tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext` (or a worker's system principal, as in ADR 0004), and the guarded `TenantTx` of ADR 0007 §1 for every write;
- the cross-tenant proptest extended in every slice that adds a tenant table or an operation;
- `404` for another organization's IDs, and `403` inside the caller's organization.

In addition:

- **Typed IDs.** `IntegritySignalId`, `IntegrityReviewId`, `InterviewStatementId`, and `IdentityVerificationId` are distinct newtypes over UUID.
- **Business-unit-owned.** Every table of this epic belongs to one business unit and filters on `(organization_id, business_unit_id)` (REL-01). Routes live under `/v1/business-units/{business_unit_id}` (`…` below).
- **Evidence is candidate PII.** It holds an email domain, a PDF author, a network country, statement text, or resume values. Evidence, statement text, review notes, and verification details never appear in logs, metric labels, Problem Details, `audit_logs` details, job payloads, or object keys. Job payloads carry IDs only.
- **Collectors are pure.** Each collector is a pure function from its inputs (the candidate's fields, the document metadata, the submission, the statements and the profile, the verification result) and its versioned reference data (the committed lists) to a set of signals. The store's reconciliation (§6.1) is the only writer of `integrity_signals`.
- **Shared reference data is committed and versioned.** The disposable domain list, automated generator list, and English generic author list live under `crates/ats-core/src/integrity/lists/`. Each list has a `# version:` header and a `# source:` header naming its origin and license. Each list's version enters the fingerprint of the signals it produces.
- **Country rules and localized data live in the packs** (REL-06, REL-09). Identity verification providers, country-specific company legal suffixes, and localized generic author placeholders live in `crates/ats-core/src/country_packs/<id>/integrity/`. Each pack's lists carry their own source, license, and version metadata in that directory. The versions of lists used enter the collector version and signal fingerprint.
- **JSON columns** (`evidence`, `mismatches`) are typed in Rust, one variant per signal kind, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `integrity-signal-already-reviewed` | 409 | A review of a signal that already has one. The body names the existing decision. |
| `verification-unavailable` | 409 | A verification request when no provider is registered for the candidate's effective Country Pack, or the live candidate has no email (§7.6). |
| `verification-in-progress` | 409 | A verification request while the candidate has one that is not finished. The body names its ID. |
| `verification-state-conflict` | 409 | A portal start, decline, or staff cancel of a verification that is not in a status that allows it. `detail` names the status. |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `candidate-anonymized`, `notice-changed`, `csrf-rejected`, `rate-limited`.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `integrity_signals` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `audit_ref` | uuid | A unique random reference independent of the signal ID, subject, and kind. Stored on the erasable signal row and never returned to clients. |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Composite foreign key to `candidates`; row-level security. Never cascades. |
| `application_id`, `document_id`, `submission_id`, `statement_id`, `verification_id` | uuid, nullable | The subject and source provenance of the signal, per kind (§6). Composite foreign keys never cascade. The erasure transaction clears nullable references before a referenced source row is deleted (§7.8). |
| `kind` | text | One of the kinds of §6 (`CHECK`). |
| `collector_version` | text | The collector's rule version and the versions of the lists it read, for example `contact.1+disposable.2026-11-30`. |
| `evidence` | jsonb, nullable | Typed per kind (§6). Candidate PII. Null once purged (§7.6, §7.8). |
| `fingerprint` | bytea, nullable | SHA-256 over a canonical encoding of `kind`, the subject IDs, `evidence`, and `collector_version` (A1). Required for every current signal. Null when its evidence is purged. |
| `current` | boolean | True while the collector still finds this exact evidence. |
| `superseded_at`, `superseded_reason` | timestamptz, text, nullable | Set together when `current` becomes false. Reasons: `evidence_changed`, `condition_cleared`, `statement_retracted`, `document_ineligible`, `consent_withdrawn`, `candidate_erased`. |
| `review_status` | text | `pending`, `reviewed`, or `dismissed`. Set once from `pending` by the review (§7.3), never by the system. |
| `consent_grant_id` | uuid, nullable | The exact `ai_scoring` grant for consistency evidence (S3, §6.5) or the exact `identity_verification` grant for a verification signal (S4, §7.6). |
| `evidence_purged_at` | timestamptz, nullable | When `evidence` and its fingerprint were cleared by consent withdrawal or erasure. |
| `created_at`, `reviewed_at` | timestamptz | `reviewed_at` nullable. |

- **One current signal per fingerprint:** a unique index on `(candidate_id, fingerprint) WHERE current`. Emitting the same evidence again inserts nothing (idempotency, §6.1). A database constraint requires a non-null fingerprint when `current` is true. Purging atomically clears evidence and fingerprint, marks the signal non-current, and sets `evidence_purged_at`, including for already superseded signals.
- **Pending means pending.** Count only visible signals that are pending and whose evidence has not been purged. Only a person can change a signal's review status. A visible superseded signal that is still `pending` stays in the panel, marked "No longer current", until a person reviews it (§7.3). Apply the evidence visibility rules of §6.2, §6.3 and §6.5 before counting.

### 5.2 `integrity_signal_reviews` (CE, S1, append-only)

The immutable record of each human decision. It accepts `INSERT` and `SELECT` only, with the `talvoro_append_only()` triggers, the revoked privileges, and the startup warning of ADR 0004 §3, like `audit_logs`. It holds no PII (consent spec decision B2). The same record shape applies to every signal kind. It carries only the unit-scoped opaque audit reference for the signal. There is no foreign key back to the signal. Candidate, application, signal and source IDs, classification, and result fields stay out of this record.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `audit_ref` | uuid | Row-level security. The scoped audit reference is unique: one decision per signal. |
| `decision` | text | `reviewed` or `dismissed`. |
| `reviewed_by` | uuid | The user. Users only. |
| `reviewed_at` | timestamptz | |
| `note_digest` | bytea, nullable | SHA-256 of the note's salt followed by the note's UTF-8 bytes (A2). Null when no note was given. |

### 5.3 `integrity_review_notes` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `review_id` | uuid | Primary key; foreign key to `integrity_signal_reviews`. |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Row-level security. |
| `note` | text | 1 to 2,000 characters after trimming. Staff free text (PII). |
| `salt` | bytea | 32 random bytes from the operating system's CSPRNG. |

Subject erasure or erasure of secondary evidence for a peer-based signal deletes the entire row, including the salt (§7.8). The digest in the append-only review then proves nothing about any text, so it holds no personal data (A2).

### 5.4 `document_integrity_metadata` (CE, S2)

One row per eligible PDF document (resume parsing spec §5.1a).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `document_id` | uuid | Primary key; composite foreign key to `candidate_documents`. |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Row-level security. |
| `status` | text | `extracted`, `unreadable` (encrypted, malformed, or past the limits of resume parsing A1), or `not_pdf`. |
| `author`, `creator`, `producer` | text, nullable | From the document information dictionary, else XMP (`dc:creator`, `xmp:CreatorTool`, `pdf:Producer`). At most 200 characters each, Unicode control and format characters removed. Candidate PII. |
| `created_on`, `modified_on` | timestamptz, nullable | The PDF's own dates, as written. |
| `template_fingerprint` | bytea, nullable | SHA-256 of the first present of: XMP `xmpMM:OriginalDocumentID`, XMP `xmpMM:DocumentID`, the first element of the trailer `/ID`. |
| `fingerprint_source` | text, nullable | `original_document_id`, `document_id`, or `trailer_id`. |
| `extractor_version` | text | |
| `extracted_at` | timestamptz | |

### 5.5 `application_submissions` addition (CE, S2)

- `network_country_code` (text, nullable): ISO 3166-1 alpha-2 country of the client IP address of the Fast Apply request, resolved before the intake transaction (§6.4). Null when no locator is configured or the address is unknown. The address itself is never stored, logged, or passed to a job.

### 5.6 `interview_statements` (CE, S3)

What a candidate said in an interview, as a person recorded it.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `candidate_id`, `application_id` | uuid | Composite foreign key to `applications`; row-level security. |
| `stage_id` | uuid, nullable | The stage of the interview. Composite foreign key to the application's job's `pipeline_stages`. |
| `kind` | text | `position` or `skill`. |
| `employer`, `title` | text, nullable | `position`: `employer` required, `title` optional; each 1 to 120 characters. |
| `start_month`, `end_month` | text, nullable | `position`: `YYYY-MM`, optional. |
| `is_current` | boolean, nullable | `position`: true when the candidate said they still hold it (then `end_month` is null). |
| `skill` | text, nullable | `skill`: required, 1 to 120 characters. |
| `last_used_month` | text, nullable | `skill`: `YYYY-MM`, optional. |
| `source` | text | `interviewer` in this epic (§12). |
| `recorded_by` | uuid | The user. |
| `recorded_at` | timestamptz | |
| `retracted_at`, `retracted_by` | timestamptz, uuid, nullable | Set together by a retraction (§7.5). A statement is never edited: a correction is a retraction and a new statement. |

`CHECK` constraints enforce the members of each kind. Statement text is candidate PII.

### 5.7 `identity_verifications` (CE, S4)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Row-level security. |
| `application_id` | uuid, nullable | The application it was requested from. A composite foreign key from `(organization_id, business_unit_id, candidate_id, application_id)` to the matching application key enforces the relationship when set. It never cascades a delete. |
| `provider` | text | The provider ID chosen at the request (§6.6). |
| `status` | text | `requested`, `started`, `verified`, `not_verified`, `inconclusive`, `declined`, `expired`, `cancelled`, `failed`, or `result_removed`. Terminal: all but `requested` and `started`. `result_removed` records that the result was purged. |
| `email_revision` | bigint, nullable | The candidate's mailbox revision recorded at request and checked against the proof at start or decline. Clear on terminal transitions. |
| `state_digest` | bytea, nullable | SHA-256 of the 32-byte callback state (A7). Set at start. Non-null digests are unique. Clear on every terminal transition. |
| `provider_reference` | text, nullable | The provider's opaque session reference, at most 128 characters. Present only during `started`. Clear on every terminal transition, including a committed result. |
| `assurance` | text, nullable | `low`, `substantial`, or `high` (the eIDAS levels; each adapter maps its own). |
| `name_match` | text, nullable | `match`, `partial`, `no_match`, or `not_checked`. |
| `consent_id` | uuid, nullable | Erasable reference to the existing `identity_verification` receipt. The verification row binds the receipt to this scoped attempt, its provider and its accepted notice (§6.6). |
| Accepted notice identity | pack, locale, version and digest, nullable | Set with the receipt reference at start and cleared with it on supersession, withdrawal or erasure (§7.6). The guarded checks compare it with the bound receipt. No notice text or proof token is stored here. |
| `requested_by` | uuid | The user. |
| `requested_at`, `expires_at`, `started_at`, `completed_at` | timestamptz | `expires_at` is 7 days after `requested_at`; the others nullable. |

- **At most one unfinished verification per candidate:** a partial unique index on `candidate_id WHERE status IN ('requested', 'started')`.
- Use the candidate's existing monotonic email revision if available. Otherwise S4 adds it to `candidates` with an initial value for existing rows. Every write that changes or clears the normalized email advances it under the candidate lock in the same transaction as proof revocation. Restoring a previous address advances it again.
- No document image, ID number, date of birth, address, or provider payload is ever stored. The trait cannot return one (§6.6).

## 6. Signals and collectors

### 6.1 The store and reconciliation (CE, S1)

- **Kinds.** Each kind belongs to one collector and has one evidence type:

| Kind | Collector | Subject | Evidence | Slice |
| :--- | :--- | :--- | :--- | :--- |
| `disposable_email_domain` | `contact` | candidate | `{ domain, list_version }` | S1 |
| `shared_phone` | `contact` | submission and application | `{ submission_id, other_candidate_id }` (§6.2, §7.2) | S1 |
| `voip_phone` | `phone_line` | candidate | `{ line_type: "voip", metadata_version }` | S2 |
| `pdf_author_mismatch` | `document` | document | `{ document_id, author }` | S2 |
| `pdf_generator_listed` | `document` | document | `{ document_id, generator, matched_entry, list_version }` | S2 |
| `pdf_template_reuse` | `document` | document | `{ document_id, fingerprint_source, other_candidate_ids (up to 20 authorized peers), other_count (authorized peers only), window_days } (§6.3)` | S2 |
| `network_country_mismatch` | `network` | submission and application | `{ submission_id, network_country, candidate_country, job_country }` | S2 |
| `profile_inconsistency` | `consistency` | statement and application | `{ statement_id, parse_id, statement, mismatches: [ Mismatch ] }` (§6.5) | S3 |
| `identity_not_verified` | `identity` | verification | `{ verification_id, provider, outcome, assurance, name_match }` | S4 |

- **S1 delivers the whole evidence contract.** The OpenAPI `IntegritySignal` schema is a `oneOf` on `kind` covering every kind of the table, so the panel (S5) renders each kind before its collector exists.
- **Reconciliation.** `integrity::store::reconcile(current: &[Signal], computed: &[NewSignal]) -> Plan { insert, supersede }` is a pure function over fingerprints, within one collector and one subject:
  - a computed signal whose fingerprint is current changes nothing;
  - a new fingerprint is inserted;
  - a current signal whose fingerprint is not computed any more is superseded, with `evidence_changed` when the collector computed another signal of the same kind for the same subject, and `condition_cleared` otherwise.
- **Collection runs in the background.** The Underway job `integrity.collect` with payload `{ organization_id, candidate_id, collector }` reads the inputs, computes, and applies the plan in one guarded transaction. That transaction locks the candidate row first, in the lock order of ADR 0008 §3. A candidate who is anonymized gets nothing. Each write path below enqueues the job in its own transaction (`enqueue_using`), so a committed change always has its collection queued:
  - S1: candidate creation and email or phone changes, Fast Apply confirmation, and the phone match changes and erasure of §6.2;
  - S2: a document becoming eligible, the confirmation of a submission;
  - S3: a statement recorded or retracted, a new scoring parse, a resume document selection, an `ai_scoring` grant, or a candidate email or phone correction that changes an application's effective scoring document (§6.5);
  - S4: a verification reaching a terminal status.
- **Neighbours.** A new or changed document template fingerprint (S2) may change evidence for other candidates. The job enqueues `integrity.collect` for candidates in the old and new template evidence. Phone match changes use §6.2.
- **Audit.** Every insert writes `integrity_signal.emitted` and every supersession writes `integrity_signal.superseded` to `audit_logs`. All signal kinds use the same envelope with a system actor: subject `{ kind: "integrity_signal", id: audit_ref }`, organization and unit, and empty details. Collection and review events use a fresh audit trace that is not shared with the underlying source or verification operation. Candidate, application, signal and source IDs, kind, collector, version, reason, fingerprint and evidence stay out of the immutable envelope and details. Staff audit reads resolve the reference within its organization and unit before counting, filtering or paginating. Only a resolvable, visible signal under §7.1 and §6.2 can supply the usual public signal ID as the subject. Unresolvable or hidden events, including their counts and references, are absent from staff audit and candidate export projections.
- **Properties (proptest, S1, extended by S2 to S4):**
  - each collector's output is deterministic and independent of the order of its inputs;
  - running `integrity.collect` twice, or any number of times in any order, gives the same current set as one run on the final state (idempotency);
  - reconciliation never inserts two current signals with one fingerprint.

### 6.2 Contact signals (CE, S1)

- **`disposable_email_domain`.** The domain of the candidate's stored email, lowercased and converted to its ASCII (IDNA) form, equals a domain of `lists/disposable_email_domains.txt` or is a subdomain of one. The list comes from a public-domain (CC0) source named in its header, and A4 records the update procedure.
- **`shared_phone`.** Use the same exact lookup as Fast Apply duplicate hints (§7.6 of the career site spec) for the normalized secondary phone on a submission confirmed by email. Emit on that submission's application if a different live candidate in the same organization and business unit holds the phone. The evidence holds the submission ID and the holder's candidate ID. The panel describes the matching submitted field as unverified. Only the applicant's application gets a signal. Neither candidate's keys change. Compare only against stored candidate keys. ADR 0010 §3 allows at most one live holder in the unit.
- **Reconciliation.** Confirmation queues the applicant's contact collector. Creating, changing, or clearing a stored phone queues applicants whose eligible same-unit submissions match the old or new number, using applicant IDs only in queued work. Erasure also clears any secondary evidence referencing the erased holder under §7.8. Reconciliation supersedes a cleared match and records a new one when the holder changes. The ADR defines the enqueue and lock order (A1).
- **Visibility.** Staff reads and reviews reuse Fast Apply's per-field visibility: require access to the source application, candidate read access to both candidates in the unit, and permission to see the submitted and held phones unmasked. Use the same gates for summaries, lists, individual signals, review endpoints and audit projections. Hidden matches contribute neither counts nor links. Audit storage carries no holder ID or phone. Exports omit third-party match evidence (§7.8).
- Empty candidate fields are handled independently. Disposable-domain detection uses a stored email when present. The duplicate-phone collector can use a confirmed submission's secondary phone even when the applicant's candidate record has no stored phone.

### 6.3 Document signals (CE, S2)

- **Which documents.** Only an eligible PDF resume (resume parsing spec §5.1a): staff uploads, accepted inbound email documents, and documents of **confirmed** Fast Apply submissions. A document of an unconfirmed submission could come from anyone who knows the candidate's email (career site spec §7.6). It is never read and never produces a signal. A document that stops being eligible supersedes its signals with `document_ineligible`.
- **Extraction.** The job `integrity.document_metadata` reads the document information dictionary, the XMP metadata stream, and the trailer `/ID`, in the extraction child process of resume parsing A1 with its limits (A5). It writes `document_integrity_metadata` and enqueues `integrity.collect` for the `document` collector. No consent is needed: no AI reads the file, and the privacy notice states the check (§7.7).
- **Live source eligibility for staff.** In the same transaction, under the subject candidate lock, resolve the original scoped source document and verify that it is still an eligible PDF resume and that the viewer can read it under §7.1 and the document access rules. Check current proof provenance for confirmed Fast Apply and accepted inbound email sources as in §7.8, including a match to the current mailbox proof for inbound email. A missing source or missing required provenance fails the check. Apply this to standalone PDF metadata and to all current and superseded PDF signals, before filtering, counting, paginating, projecting reviews or audit events, or writing a review. An ineligible document has null integrity metadata. Its signals, decisions, notes and related audit events are hidden and make no contribution to candidate or application counts. Direct detail and review return `404` with no writes. This takes effect when source eligibility changes, including while collection is held or failed and after supersession. Apply the template threshold below as an additional check. Complete exports apply §7.8, including its count-only provenance rules.
- **`pdf_author_mismatch`.** The author is present, is neither a shared generic author (for example `user`, `owner`, `admin`, or `Microsoft Office User`) nor a localized equivalent in the effective Country Pack (for example, the Brazilian Portuguese placeholder for “User”), and shares no name token with the candidate's `full_name`. Tokens are compared case-folded, accents removed, and only when at least 2 letters long.
- **`pdf_generator_listed`.** The creator or the producer contains, case-insensitively, an entry of `lists/automated_generators.tsv` (`pattern<TAB>label<TAB>source`). Each entry is a tool whose own public description says it generates resumes automatically, and its `source` column links that description. The evidence quotes the creator or producer as written.
- **`pdf_template_reuse`.** The document has a `template_fingerprint`, and eligible documents of at least `TEMPLATE_REUSE_MIN_CANDIDATES = 3` distinct non-anonymized candidates of the unit (this candidate included) carry it, received within `TEMPLATE_REUSE_WINDOW_DAYS = 180`. Each of those candidates gets a signal. Popular templates share an origin, and this is why the signal is only evidence: the panel says so (S5).
- **Template reuse visibility.** Establish the same three-candidate threshold separately for each audience before projecting the stored signal. Count the subject only with access to its candidate record and eligible source document. Count each recorded peer once only if the peer is live and in the same organization and unit, the viewer can read their unmasked candidate record and passes §7.1 for that peer, and at least one qualifying document is still eligible and readable by the viewer. Recheck the fingerprint and window criteria against those sources. Apply this gate to current and superseded signals before filters, counts or pagination, including candidate and application summaries, lists, detail, review writes and responses, shared audit, and staff export. Below the threshold suppress the signal and every related review, note and audit projection, and return `404` for detail or review without writing anything. When eligible, the staff evidence counts distinct authorized peers before taking up to 20 IDs in stable order. Keep peer IDs and counts out of immutable audit records and both exports. The candidate export cannot establish the threshold because it can access only the candidate's own sources (§7.8). Retain erasable provenance for all contributing peers, including those beyond the display cap and those in superseded evidence (A1).

### 6.4 Network country (CE, S2)

- **Integrity stores the country only.** The Fast Apply intake (career site spec §7.6, step 2) resolves the client IP with `IpGeoLocator::country(ip) -> Option<CountryCode>` and stores the country on the submission (§5.5). The client IP comes from the trusted proxy rule of ADR 0003. Raw IPs stay out of the database, logs, metrics and job payloads. Separately, Fast Apply A9 keeps its existing scoped, keyed counter digests for abuse prevention. Integrity neither reads those counters nor receives or copies their digests into evidence, fingerprints, audit records, exports or jobs.
- **Locators** (A6):
  - `MmdbIpGeoLocator` reads an operator-supplied database file in the MaxMind DB format (`IP_GEO_DATABASE_PATH`; for example the free DB-IP or GeoLite2 country databases, under their own licenses, never shipped in the repository);
  - `NoopIpGeoLocator` is used when the path is unset (no signal is ever produced);
  - `FixedIpGeoLocator`, the deterministic test double, maps the documentation ranges (`192.0.2.0/24` to `BR`, `198.51.100.0/24` to `US`, `203.0.113.0/24` to `PT`, `2001:db8::/32` to `DE`).
- **`network_country_mismatch`.** Computed when a submission is **confirmed**, never before, so a forged submission never marks the real person. Emitted when `network_country_code` is set and differs from the job's country and from the candidate's `country_code` (when set). VPNs, travel, and remote work explain most cases. The panel says so, and says that national origin is never a hiring criterion (S5).

### 6.5 Cross-stage profile consistency (CE, S3)

- **Inputs.** The application's current, non-retracted statements (§5.6) and the application's **scoring parse** (resume parsing spec §5.1: the latest succeeded parse of the application's eligible resume document, applying the source eligibility lookup in ATS-006 §5.1a). In the guarded collector transaction (§6.1), resolve the candidate's current active `ai_scoring` grant. Under ATS-006 §4, read and compare the profile only when the scoring parse's stored grant ID equals that active grant ID. With no active grant, report `no_consent`. With an active grant but no matching scoring parse, report `no_parse`, even if a succeeded parse from an earlier grant is still stored. Neither state yields mismatch evidence or a signal.
- **Key corrections.** Under the candidate lock in the correction transaction (ADR 0010 §6), compare the effective scoring document IDs before and after a change or clear of the candidate's email or phone, using the ATS-006 §5.1a lookup for each application of that candidate in its unit. If any ID changes, including a change to or from no eligible document, enqueue the candidate's consistency collector in the same transaction (§6.1). A fallback to an already-parsed eligible document requires no new parse or explicit selection. The collector resolves the effective source again under the candidate lock when it runs and applies the existing active-grant check before reading the parsed profile.
- **The comparison** is `integrity::consistency::compare(statements, profile) -> Vec<StatementResult>`, a pure function with no AI call:
  - **Names.** Employers and titles are normalized: Unicode NFKD, accents removed, case-folded, punctuation replaced by spaces, whitespace collapsed. Employers also lose trailing legal suffixes from the effective Country Pack's `integrity/legal_suffixes.txt` (for example, the US pack recognizes `llc`). The effective pack is the candidate's country, falling back to the unit's. Two names match when they are equal or the token sequence of one is a prefix of the other's (`google` and `google brasil`).
  - **Position statements.** The statement is matched to the resume positions whose employer matches. First prefer a position that matches every supplied field: employer and title under the name rule above, equal supplied months, and equal current status when stated. Evaluate the supplied title, months, and current status together against each employer-matched position. If no position matches exactly, prefer positions that individually yield zero mismatches under the rules below, including their date tolerances. If none yields zero mismatches, use all employer matches. Within the selected group, prefer date overlap, then the smallest absolute distance in months between known starts (an unknown distance follows all known distances). Break any remaining tie by the lexicographically smallest tuple of the original employer, title, start and end used in the evidence. Compare strings by UTF-8 byte order and optional fields with null before any value. If the tuples are identical, the positions have identical projected values, including current status, which the resume represents by a null end. Input order never breaks a tie. Report all position mismatches against that same selected position. Use its original values for the evidence. The position mismatch rules are:
    - `employer_not_on_resume`: no position matches;
    - `title_differs`: the statement has a title and it does not match the selected position's title;
    - `start_differs`, `end_differs`: both sides have the month and they differ by more than `DATE_TOLERANCE_MONTHS = 2`;
    - `current_differs`: one side says current (`is_current`, or an `end` of null on the resume) and the other gives an end month.
  - **Skill statements.** Skills are compared after the resume parsing spec's skill name normalization (§6.6 there):
    - `skill_not_on_resume`: no resume skill matches;
    - `skill_last_used_differs`: both sides have a month and they differ by more than `SKILL_RECENCY_TOLERANCE_MONTHS = 12`.
  - `Mismatch = { code, field, stated, on_resume, position: { title, employer, start, end } | null }`. `stated` and `on_resume` are the exact values from each side, before normalization, and `on_resume` is null for the `*_not_on_resume` codes. **There is no score, weight, or count of severity**: the type has no numeric member.
- **Signals.** One `profile_inconsistency` signal per statement with at least one mismatch, with `consent_grant_id` set to the grant of the scoring parse and `document_id` set to that parse's source document (§7.8). Retain provenance for the exact parse and comparison that produced each signal. Record the comparison's active statement set or an equivalent freshness marker (A1). The triggers in §6.1 recompute the current comparison and reconcile its signals. The old signal is superseded with `statement_retracted` or `evidence_changed`. During reconciliation, supersede any still-current signal of this collector whose grant fails the equality check with `consent_withdrawn` before using fingerprints to match current evidence. A current-grant parse may produce the same mismatch as an earlier grant. In that case create a signal under the current grant with its own review state.
- **Stored results and projections.** Stored comparison results must retain the source parse ID and its grant ID. A successful statement recording or retraction invalidates that application's stored current comparison in the statement write transaction, under the same candidate lock and before the change becomes visible. The collector reads the active statement set and commits the replacement comparison under that lock. This invalidation applies even if the parse and grant are unchanged and leaves signal history subject to its separate visibility rules. In the same transaction that projects or reviews the data, require that the stored result's or signal's grant ID equals the candidate's active `ai_scoring` grant. A missing grant on either side fails the check. Apply this to current and superseded signals, related reviews and notes, signal list and summary counts, direct detail reads and review actions, scoped audit projections, and both exports. Treat an ineligible signal as hidden. Apply the gate before filters, counts and pagination. For the consistency route, a missing active grant yields `no_consent` and an ineligible scoring parse yields `no_parse`. Return `checked` only when the stored comparison's parse ID matches the current scoring parse ID, its grant ID matches the active grant, and it is still valid for the active statement set. Perform those checks in the same guarded transaction as the read. With an eligible parse, return `pending` while collection is queued or running or until a valid comparison exists for all three inputs, including after failed recomputation. In that state omit the prior parse ID, check timestamp, and mismatches. Eligible superseded signals remain available as history under the separate signal visibility rules.
- **Mismatch signal visibility.** In the transaction that reads or reviews a signal or projects its audit events, hold the candidate lock and re-evaluate the signal's own document under ATS-006 §5.1a, including the current proof for inbound email and confirmed Fast Apply sources. A superseded signal may remain visible when its source is still eligible and its grant is still active, even after comparison inputs change. A current signal must also belong to the valid current comparison for the effective scoring parse, active grant and active statement set. Apply these checks to both summaries, lists, detail, review and shared audit before filters, counts or pagination. A hidden detail or review returns `404` and a hidden review writes no decision, note or audit event. Apply the same source and comparison checks in both exports using the omission order of §7.8.
- **Consent withdrawal.** Extend the ATS-006 S1 criterion 8 profile purge hook (resume parsing spec §7.11) to remove stored comparison results and clear evidence and fingerprints of all `profile_inconsistency` signals with a missing or inactive grant ID. Preserve stored results and signals under the current active grant. The visibility check above applies immediately, including while the purge is delayed. In the same purge transaction, set `evidence_purged_at` and supersede each affected signal with `consent_withdrawn` if it is still current. A purged signal leaves the pending count.
- **Properties (proptest, S3):**
  - `compare` is deterministic and independent of the order of statements and positions;
  - a statement built from a resume position or skill gives no mismatch;
  - with exactly one eligible resume position for a position statement, or one matching resume skill for a skill statement, moving one field of an otherwise matching statement beyond its tolerance gives exactly that field's code. Moving it within the tolerance gives none;
  - every `stated` and `on_resume` equals the input value byte for byte.

### 6.6 Opt-in identity verification (CE trait and test provider, S4)

- **The trait** (`ats_core::integrity::identity`):

```rust
#[async_trait]
pub trait IdentityVerifier: Send + Sync {
    fn provider(&self) -> ProviderId;
    async fn start(&self, req: VerificationStart) -> Result<VerificationRedirect, VerifierError>;
    async fn complete(&self, callback: VerifierCallback) -> Result<VerifierResult, VerifierError>;
}
// VerificationStart  { verification_id, state, callback_url, locale, country_code, claimed_name }
// VerificationRedirect { redirect_url, provider_reference }
// VerifierCallback   { expected_provider_reference, query: Vec<(String, String)> }
// The expected reference comes from the stored start result. The query excludes Talvoro's state.
// VerifierResult     { provider_reference, outcome: Verified | NotVerified | Inconclusive,
//                      assurance: Low | Substantial | High, name_match: Match | Partial | NoMatch | NotChecked }
```

  `VerifierResult` has no member for a document image, an ID number, a date of birth, or an address. An adapter discards whatever else its provider returns. A production adapter yields a successful result only after authenticating a provider completion and verifying that it belongs to the expected provider reference. Use a provider-authenticated server-to-server result or verified provider-signed completion data. The result reference comes from that authenticated response. State correlates the Talvoro request. Browser query values alone cannot authenticate an outcome or supply the expected reference. The deterministic test provider exercises this contract with independently controllable authenticated, unverified, and mismatched results.
- **Providers per country.** Each Country Pack lists its provider IDs in `integrity/identity_providers.toml`:
  - `us`: `idme`, `clear`;
  - `br`: `govbr`, `serpro`;
  - `eu`: `eidas`;
  - `generic`: none.

  `Extensions` holds the registered verifiers. The Community build registers none of these IDs; their adapters are Phase 2 (Enterprise, §12). Verification is **available** for a candidate when a verifier is registered for a provider of the candidate's effective pack (the candidate's country, else the unit's), the first listed winning. It is also available when the test provider is enabled.
- **The test provider.** `FakeIdentityVerifier` (`provider = "fake"`) is registered only when `IDENTITY_VERIFICATION_FAKE_ENABLED=true`. The API refuses to start with it when `APP_ENV=production` (A7):
  - `start` returns a redirect to `GET /v1/fake-identity-verifier/{verification_id}?state=…`;
  - that page redirects at once to the callback with an outcome chosen by a marker in `claimed_name`: `[idv:not_verified]`, `[idv:inconclusive]`, `[idv:name_partial]`, and `verified`, `high`, `match` otherwise.
- **A new consent purpose, `identity_verification`** (amends the consent and privacy spec §6.1). Each pack gets a notice per locale (`en-US`, `pt-BR`), which states:
  - the provider;
  - what the provider checks;
  - that only the outcome, the assurance level, and the name match are kept, and no document;
  - that declining has no effect on the application.

  The bound start action (§7.6) is the sole grant path. The shared consent writer accepts a grant for this purpose only from that guarded action. Use the existing append-only receipt fields for the accepted notice and the initiating email session's evidence ID. Store the attempt and provider association on the erasable verification row with its scoped receipt reference and the exact accepted notice identity (pack, locale, version and digest). Use the organization, unit, candidate and purpose to validate the receipt reference and bind each receipt to at most one attempt (A7). No new ledger columns or immutable event fields store this association. The owning candidate's receipt projects the attempt and provider only through that scoped association. After it is cleared, the ordinary receipt remains readable under the existing rules and carries neither field. The ordinary consent page offers no grant control for this purpose. On `PUT /v1/portal/consents/identity_verification`, a valid authenticated `grant` request returns `403 consent.verification_start_required` regardless of session tier or binding, with no ledger, audit, mail or verification writes. The existing receipt read and withdrawal paths stay available.
- **Outcomes.** `not_verified` and `inconclusive` emit `identity_not_verified`. `verified` emits no signal; the panel lists it under "Identity verification". **`declined`, `expired`, `cancelled`, and `failed` emit no signal.** The panel shows them neutrally as "Not completed", next to the fixed sentence that declining has no effect (P4). Show `result_removed` neutrally as "Result removed". It emits no signal.

### 6.7 The zero auto-rejection guarantee (CE, S1, extended by every backend slice)

- **No write path.** The integrity module (`crates/ats-core/src/integrity/`, its API handlers, and its jobs) calls no pipeline intake, move, bulk move, or release function. It writes nothing to `applications`, `stage_transitions`, `stage_automation_runs`, `application_fit_evaluations`, or `jobs`. The only email it sends is the verification request that a person asks for (§7.6).
- **No read path elsewhere.** The integrity tables (`integrity_signals`, `integrity_signal_reviews`, `integrity_review_notes`, `document_integrity_metadata`, `interview_statements`, `identity_verifications`) are referenced only by the integrity module, the candidate data provider, and their migrations. No scorer, ranking, automation, Autopilot, board query, or search reads them.
- **Not for API keys.** `integrity.read` and `integrity.review` are users-only permissions (§7.1). No external system can read signals and act on them automatically through Talvoro's API.
- **Source test (A3).** It scans every file under `crates/` and every migration, as the scorecard source test of ADR 0008 §4 does, and fails on any reference that breaks the two rules above. A fixture per rule proves that the test fails.
- **Property test (the epic's gate, §10).**

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `integrity.read` | unit | **new:** owner, admin, recruiter, hiring_manager. **Users only**, never an API key. Reads signals, reviews, statements, consistency results, and verifications. |
| `integrity.review` | unit | **new:** owner, admin, recruiter. **Users only.** Marks signals reviewed, dismisses them, requests and cancels verifications, and retracts any statement. |
| `interviews.feedback.write` | unit | unchanged grants. From S3, a user with it who is on a panel of the application (any stage, any status) records statements for that application and reads and retracts their own. |
| `applications.manage` | unit | unchanged grants. From S3, a staff user session with this permission may record statements. |

**Blind review for staff panelists.** Use a single server-side integrity visibility rule in `ats-core` for authenticated staff. In the transaction that reads or reviews the data or builds the export, read the caller's panel status through the status-only repository of ADR 0008 §4. Use its candidate lock order and the authenticated `StaffPrincipal`. If the caller has a `requested` scorecard at any stage of any application for the candidate in the current unit, withhold that candidate's integrity data, even when the caller holds `integrity.read`, `integrity.review`, or `privacy.manage`. The candidate-wide rule prevents an application filter or another application for the same candidate from revealing candidate-level signals. The lock ends when the caller has no remaining requested scorecard for that candidate in the unit. Normal permissions and masking still apply after unlock.

Apply the rule to candidate and application summaries, signal lists and detail, review requests and responses, staff audit projections, related evidence and peer links, and staff exports. Staff with a pending scorecard can still record and access their own interview statements through §7.5. Later slices apply the same rule to document integrity metadata, network country, consistency results, and staff verification operations. A candidate using a candidate portal session keeps the export rights of §7.8.

**Shared audit endpoint (S1, extended by S3 and S4).** `GET /v1/audit-logs` keeps its organization-level `privacy.read` requirement (consent spec §7.7). The shared integrity visibility rule covers `integrity_signal.*`, `interview_statement.*`, `identity_verification.*`, shared consent events for the `identity_verification` purpose (including `consent.granted` and `consent.withdrawn`), and shared portal link events that identify verification (including `portal.link_sent` and `portal.signed_in` when used for a verification link).

For these events, the caller also needs an authenticated staff user session, `integrity.read` in the event's business unit, access to the candidate and any associated application in that unit, and an unlocked view of that candidate under this section. Resolve the event's subject and scope in the same transaction. Suppress an event whose subject, candidate, unit, or associated application cannot be resolved or does not match the event scope. Signal events also follow §6.1 and the evidence visibility rules for their signal. Statement and verification events follow §7.5 and §7.6. Classify shared consent events by the stored purpose. For both shared consent and link events, record the candidate, business unit and any associated application from the event's authoritative scoped context. For shared link and sign-in events, also record the verification link kind at write time. Use the recorded purpose or kind to identify protected rows even after a link, session or consent source is removed. Unresolvable protected rows stay hidden.

Apply the live PDF source and template threshold checks in §6.3 and the live source and current evidence checks in §6.5 before projecting their signal events. Apply this visibility rule before user-supplied filters, counts, the cursor and page limit, and serialization. Hidden rows supply no items, identifiers, details, counts, cursor boundaries or extra pages. The own-statement exception applies only on the statement routes in §7.5. The shared audit endpoint hides that panelist's own statement events while locked, along with peer events. API keys with `privacy.read` can still read ordinary compliance events, including consent events for other purposes and ordinary portal events, under the existing rules. Apply this rule in the read projection and keep the audit log append-only.

S1 adds both new permissions to the role matrix, its snapshot, the multi-tenant spec §6.2 table, and `GET /v1/roles`. The permission-matrix property test asserts that no API key grant ever holds either one.

### 7.2 Signals (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/candidates/{candidate_id}/integrity-signals` | `integrity.read` | `?application_id&review_status=pending\|reviewed\|dismissed&include_superseded=true` | `200 { summary: { pending, reviewed, dismissed }, items: [ IntegritySignal ] }`: newest first. With `application_id`, the candidate-level signals and that application's. Superseded signals that are still `pending` are always included. | `404` |
| `GET …/integrity-signals/{signal_id}` | `integrity.read` | — | `200 IntegritySignal` | `404` |

- `IntegritySignal` = `{ id, candidate_id, application_id, kind, collector, collector_version, evidence, current, superseded_at, superseded_reason, review_status, review: { id, decision, note, reviewed_by: { id, display_name }, reviewed_at } | null, evidence_purged, created_at }`. `evidence` is the `oneOf` of §6.1, null when purged.
- **Summary on reads staff already make.** The candidate response and the application response (pipeline spec §7.3) gain `integrity: { pending } | null`, null for a caller without `integrity.read` or with the §7.1 blind lock. While locked, the list and detail endpoints return `404`, including lists filtered to another application for the same candidate. Counts and signal reads apply the evidence visibility rules of §6.2, §6.3 and §6.5. A direct read of a hidden signal returns `404`. The board card is unchanged: no integrity value enters the board read.
- Masking: a `client_reviewer` (EE) never holds `integrity.read`.

### 7.3 Review (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/integrity-signals/{signal_id}/review` | `integrity.review` | `{ decision: "reviewed" \| "dismissed", note? }` | `200 IntegritySignal` | `404`, `409 integrity-signal-already-reviewed`, `410 candidate-anonymized`, `422 validation-failed` (`note.required` for `dismissed` without a note; `note.too_long` over 2,000 characters) |

- **One transaction.** The review locks the candidate row `FOR SHARE`, then the signal `FOR UPDATE`, then applies the blind lock and applicable signal visibility checks (§7.1, §6.2, §6.3, §6.5, §7.6) before inspecting review state. A hidden signal returns `404` with no write or review projection. A visible, pending signal proceeds as follows:
  1. inserts the `integrity_signal_reviews` row and, with a note, the `integrity_review_notes` row and its digest;
  2. sets the signal's `review_status` and `reviewed_at`;
  3. writes `integrity_signal.reviewed` or `integrity_signal.dismissed` to `audit_logs` with the opaque subject and audit trace rules of §6.1 and only the review ID in the details. Apply the same actions and shape across all signal kinds. The API projects the decision through its authorized signal, using the public signal ID. A review with no resolvable signal is unavailable in staff and candidate projections (§5.2, §7.8).

  Two concurrent reviews of one signal give one `200` and one `409` (test).
- **A decision is final.** No operation changes or deletes a review. "Mark reviewed" takes an optional note. "Dismiss" requires one: dismissing says the signal is wrong or irrelevant, and the reason must be on record.
- **A review decides nothing else.** It changes no application, stage, score, or candidate field. That is the guarantee of §6.7, tested in §10.

### 7.4 Document metadata and network country (CE, S2)

- The candidate document list (career site spec §7.9) gains `integrity_metadata: { status, author, creator, producer, created_on, modified_on, fingerprint_source } | null` for a caller with `integrity.read` whose document passes the live source gate in §6.3. Return null while §7.1 locks the viewer or when either gate fails.
- The application response's `intake.submissions[]` (career site spec §7.6) gains `network_country`, null for a caller without `integrity.read` or while §7.1 locks the viewer.

### 7.5 Interview statements and consistency (CE, S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/applications/{application_id}/interview-statements` | staff user session with `applications.manage`, or with `interviews.feedback.write` and a panel row on the application | `{ stage_id?, statements: [ { kind: "position", employer, title?, start?, end?, current? } \| { kind: "skill", skill, last_used? } ] }`, 1 to 30 | `201 { items: [ InterviewStatement ] }` | `403`, `404`, `410 candidate-anonymized`, `422` (members, lengths, months not after today, `start` after `end`, `current` with `end`, a stage of another job) |
| `GET …/applications/{application_id}/interview-statements` | `integrity.read` (all), or the recording permission above (own only) | `?include_retracted=true` | `200 { items }`, newest first | `404` |
| `POST …/interview-statements/{statement_id}/retract` | staff user session of its author or with `integrity.review` | — | `200 InterviewStatement` | `403`, `404`, `409` (already retracted) |
| `GET …/applications/{application_id}/consistency` | `integrity.read` | — | `200 { status: "checked" \| "pending" \| "no_consent" \| "no_parse", parse_id, checked_at, statements: [ { statement_id, mismatches: [ Mismatch ] } ] }` | `404` |

- All four operations require an authenticated staff user session. An API key receives `403 forbidden` on either write and `404` on either read, even with `applications.manage`. A denied write changes no statement, audit event or collector job.
- While §7.1 locks the viewer, consistency returns `404`, statements are limited to the caller's own under the recording permission, and retraction is limited to the author.
- `InterviewStatement` = the columns of §5.6, with `recorded_by: { id, display_name }`. A statement write and a retraction lock the candidate row first, check `anonymized_at`, and write `interview_statement.recorded` or `interview_statement.retracted` to `audit_logs` (IDs only). Use the actual session user's ID for authorship or retraction and for the audit actor. Project both actions through the shared audit visibility rule of §7.1.
- Apply the grant eligibility and status rules in §6.5 even when an `integrity.collect` job is queued or running.

### 7.6 Identity verification (CE, S4)

**Staff:**

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/candidates/{candidate_id}/identity-verification-availability` | `integrity.read` | — | `200 { available, provider, unavailable_reason }` | `404` |
| `POST …/candidates/{candidate_id}/identity-verifications` | `integrity.review` | `{ application_id? }` | `201 IdentityVerification` in `requested`; the request email queued in the same transaction | `404`, `409 erasure-scheduled`, `409 verification-unavailable`, `409 verification-in-progress`, `410 candidate-anonymized`, `429 rate-limited` (3 requests per candidate per 30 days) |
| `GET …/candidates/{candidate_id}/identity-verifications` | `integrity.read` | — | `200 { items }`, newest first | `404` |
| `POST …/identity-verifications/{verification_id}/cancel` | `integrity.review` | — | `200` in `cancelled` | `404`, `409 verification-state-conflict` |

- The staff operations return `404` while §7.1 locks the viewer. Check the lock before reserving a slot, queuing mail, or cancelling a request.
- **Availability and creation.** This flow uses email delivery and proof of the current mailbox. For a live candidate with a scheduled erasure, availability returns `{ available: false, provider: null, unavailable_reason: "erasure_scheduled" }`, even with a provider enabled. For any other live candidate without email, availability returns `{ available: false, provider: null, unavailable_reason: "no_email" }` even with a provider enabled. Otherwise, an unregistered provider gives `no_provider` with the same false/null values. When available, return the provider and a null reason. The response never returns a mailbox address. An anonymized candidate gets `404` on availability. After authorization, create takes the candidate lock and checks liveness, then the current erasure request. If erasure is scheduled, return `409 erasure-scheduled` before checking the remaining availability conditions, charging the rate limit, reserving an unfinished slot, creating a verification or portal link, or queuing email. Keep the lock through request creation so it serializes with erasure scheduling even when an earlier availability read returned true. No email gives `409 verification-unavailable` with `reason: "no_email"`; an anonymized candidate gives `410 candidate-anonymized`. A refused request leaves the verification rows, unfinished slot, link and outbox records, audit, signal data and rate-limit usage unchanged.

- **Optional application.** If supplied, resolve the application in the same create transaction after locking the candidate and before any charge or write. Require that it belongs to that candidate in the same organization and business unit, that the staff caller can read it under the existing application permissions, and that §7.1 allows the request. Otherwise return `404` with the same absence of side effects as other refusals. Apply the composite storage constraint of §5.7. Omission creates a candidate-level attempt with a null application ID. Where the registry deletes an application, detach its reference on the verification before the delete in the same erasure transaction.
- **The request email** goes to the candidate's stored email through `EmailSender`, in the candidate's locale. It names the organization and the purpose, says that verification is optional and that declining has no effect on any application, and holds one portal link of the new kind `identity_verification` (consent spec §7.3), bound to the verification and the current email's proof key (ADR 0010 §6), single-use, valid until `expires_at`. Store the candidate's current email revision on the request under that same candidate lock. Queue one verification delivery bound to the scoped attempt and link in the create transaction. Queue payloads carry only scoped identifiers. A7 defines how the authorized worker obtains the token for delivery while preserving the portal's digest-only token storage. Keep the raw mailbox, token and rendered message out of persisted delivery records. Clear the material used to prepare the message on authorization or cancellation.
- **Pending delivery and authorization.** When a verification link or attempt is invalidated, cancel its pending verification delivery and clear its send material in the same transaction. This includes mailbox correction, cancellation, expiry, purpose withdrawal, and immediate or scheduled erasure. A rollback preserves the pending delivery and all corresponding attempt and link state. Leave ordinary portal deliveries under their existing rules. A worker may authorize a handoff only in a tenant transaction using explicit organization, unit, candidate, attempt and link scope. Lock candidate, then attempt, then link and delivery, and read the clock under those locks. Require a live candidate with no scheduled erasure and a current mailbox and proof revision, an unexpired attempt still in `requested`, the still-valid, unused verification link bound to that attempt and mailbox proof, and its pending delivery. Cancel a stale pending delivery in its own confirmed scope with no send or link-sent event. A job with mismatched scope cannot change a delivery. Record a single-use handoff authorization with those checks in the transaction. A worker must commit it before sending outside the transaction.
- **Already authorized delivery.** A handoff authorized before invalidation may already have reached the mail provider. Treat that handoff as in flight: invalidation revokes the link and prevents any new handoff or retry under the old authorization, including after an uncertain provider result. Never reactivate the link on delivery acknowledgment. Record link-sent only for a confirmed send using the existing scoped verification event rules, never for a cancelled pending delivery or an uncertain result.

**Candidate (privacy portal):**

| Operation | Principal | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET /v1/portal/identity-verifications` | portal session | — | `200 { items: [ { id, organization_name, provider, status, expires_at, notice: { version, sha256, text } } ] }`: the candidate's verifications in `requested` or `started` visible only to a current-mailbox email-link session bound to that verification | `401` |
| `POST /v1/portal/identity-verifications/{verification_id}/start` | portal session | `{ notice_version, notice_sha256 }` | `200 { redirect_url }` | `401`, `403 csrf-rejected`, `404`, `409 notice-changed`, `409 erasure-scheduled`, `409 verification-state-conflict` |
| `POST /v1/portal/identity-verifications/{verification_id}/decline` | current-mailbox email-link session bound to this verification | — | `200` in `declined` | `401`, `403 csrf-rejected`, `404`, `409 verification-state-conflict` |

- **Start** opens a guarded write transaction:
  1. use `PortalContext::begin(Write)` to lock the candidate and check the initiating session under ADR 0010 §6. Lock the verification and check it is `requested` and unexpired, the candidate is live, and that the session proves the current mailbox, is bound to this verification, and proves the revision stored at request;
  2. check the shown notice and scheduled erasure guard, then append a fresh `identity_verification` grant using the existing notice and session evidence fields. Append it even when an earlier grant for the same purpose and notice is active. The locked transition out of `requested` prevents a second grant for the same attempt;
  3. generate the 32-byte state and store its digest;
  4. set `started` and bind the new receipt on the scoped verification row with `consent_id` and the exact accepted notice identity (§6.6);
  5. verify that the receipt named by `consent_id` is the active ledger grant for the organization, unit, candidate and purpose, and that the erasable binding matches this attempt, its provider and the accepted notice. Apply the replacement purge below to earlier attempts in the same scope, then commit. A failure rolls back the grant, the binding and the purge together.

  Check the same bound receipt before sending candidate data to the verifier, when committing its start response or failure, on both sides of the callback provider call, and when the identity collector reads the result. A missing, inactive or mismatched receipt cannot authorize processing.

  Then it calls the verifier's `start` outside any transaction. Re-enter through `PortalContext::begin(Write)` (ADR 0010 §6) with the initiating session. The guarded transaction locks the candidate and checks that the session still exists, is current, and proves the candidate's current email. Then lock the verification and recheck the session's binding to that verification, the candidate's liveness, the same started attempt and its email revision, expiry, and the exact active bound receipt from the first transaction. Persist the provider reference and return the redirect only after this transaction commits. Apply the same guarded transaction and checks before recording a provider start failure. If the session or proof key is no longer current, return `401`. If another state check fails, return `409 verification-state-conflict`. In either case discard the provider response. Leave the verification unchanged and return no redirect.

- **Decline** uses `PortalContext::begin(Write)` and the same candidate-first lock order, current-mailbox proof, verification binding and revision check as start. Apply organization, unit, candidate and verification predicates to both guarded writes. Apply the portal CSRF check. A phone-tier session gets `401` and a current email session without the matching verification binding gets `404`. With valid proof, only an unexpired `requested` verification can be declined. A stale state returns `409 verification-state-conflict`. Read the expiry clock after taking both locks. A successful decline writes its operational audit event, releases the unfinished slot and invalidates that request's link and binding. It writes no consent grant and emits no signal.

**Callback:**

| Operation | Principal | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/identity-verification/callback/{provider}?state=…` | state and authenticated provider completion | `303` to the portal's verification page with `?result=completed` | `303` with `?result=invalid` for an unknown, used, or expired state, a provider or provider reference that does not match, an unauthenticated completion, or a verification that fails the final checks below |

- **Callback discovery.** Under ADR 0003 §1, the named `ats-core` operation `resolve_verification_callback_scope` opens a read-only `SystemTx` and looks up the provider and digest of the supplied state. Return only the organization, business unit, candidate and verification IDs. End discovery before opening `TenantTx`. Derive scope solely from this lookup. An unknown or ambiguous match returns the same `invalid` response without calling the provider.
- **Callback before the provider call.** Open `TenantTx` for the discovered organization. Read the candidate and verification with explicit organization and business-unit predicates and the discovered IDs. Lock the candidate first and the verification second. Check that the candidate is live and still has email, the attempt's email revision is current, the verification is `started`, the provider matches, the state is unused and unexpired, the persisted provider reference is present, and the exact grant named by `consent_id` passes the bound receipt check above. Check expiry against a clock read after taking both locks. Release the transaction before calling the named provider's `complete` with that persisted reference. An unverified completion, a provider error, or a result for another reference returns `invalid` without consuming state or recording an outcome.
- **Callback before persisting.** In a new `TenantTx` for the same organization and unit, lock the candidate first and the verification second. Repeat every check. Require the same email revision and active grant read before the provider call. Require the same persisted reference that was read before the call and authenticated by the result. A withdrawal followed by a new grant fails this check. If a check fails, discard the provider result and return `invalid`. Write no result, completion audit or collection job in that path. On success, clear the state digest, provider reference and mailbox revision atomically with writing the terminal outcome status, assurance, name match, and completion time. Write the completion audit and enqueue the identity collector in the same transaction. At most one concurrent callback can commit a result. Keep the outcome and candidate PII out of the return URL.
- **Mailbox correction.** In the email-change transaction, under the candidate lock, cancel every unfinished verification bound to the prior revision, including a request whose provider start is still in flight or whose reference is already stored. Clear its callback digest and provider reference, invalidate its verification link and session binding, and write a cancellation event. The committed cancellation releases the unfinished slot so staff can request verification for the corrected address under the existing rate limit. If the old address is restored, its old links, sessions and attempts stay invalid. A provider response arriving after cancellation causes no result, completion audit or collection job.
- **Replacement grant.** The latest ledger row determines the purpose's consent state (consent spec §5.3). Use the shared active-consent guard (consent spec §7.2), including its refusal during scheduled erasure. A new bound grant retires all earlier verification results and receipt bindings for the same organization, business unit and candidate in the start transaction, even when the provider and notice are unchanged. It does this before calling the provider. Merely requesting or declining another verification leaves earlier evidence in place. A failed provider start leaves the earlier evidence removed, and a later grant never revives it.
- **Purpose withdrawal and erasure.** Portal and staff withdrawal use the same candidate-locked, scoped purge for every verification attempt and identity signal for this purpose, including earlier or superseded attempts and records with no usable receipt reference. Cancel unfinished requests, invalidate their verification links and session bindings, and clear callback state and provider references. The purge is idempotent and runs in the withdrawal transaction even if the purpose is already inactive. Immediate erasure and the scheduled erasure sweeper invoke the same purge as part of the registry transaction (§7.8).
- **Erasure scheduled under a legal hold.** When the erasure request is scheduled, run the same purpose-wide verification purge under the candidate lock in the transaction that records the request and withdraws consent (consent spec §7.6, ADR 0004 §7). This also covers attempts with no usable receipt or no active grant. Completed results become `result_removed`. Unfinished attempts become cancelled and lose their verification link, session binding, callback state, and provider reference. Do not wait for the sweeper to remove results, receipt associations, signals, or audit and review links. The consent guard refuses processing during the hold. A late provider result fails the final callback checks and cannot write a result, completion audit event or collection job. Until the sweeper runs, preserve the candidate record, ordinary portal access, and other candidate data subject to registry erasure, applying each purpose's own withdrawal rules. Neutral verification rows and allowed immutable receipts, audit events and decisions follow their existing retention rules. When the hold ends and erasure runs, apply the full registry erasure and ordinary portal revocation, repeating the verification purge idempotently.
- **Result and receipt purge.** On replacement, withdrawal or erasure, set affected verifications that stored results to `result_removed` and clear assurance and name match. Clear affected receipt references and accepted notice identities, and discard any erasable verification-link association from the receipt's session evidence to that attempt. Preserve the ordinary append-only receipts and operational audit records as written. Delete the affected current and superseded identity signals and their erasable review notes and salts in the same transaction. Deleting each signal removes its classification, evidence, fingerprint, result provenance, and the only stored mapping from its opaque audit reference to its subject and source. Keep no identity-signal tombstone, purge marker, or replacement link. The append-only decisions and generic audit events survive without the mapping. Apply the active bound receipt check to result-bearing staff views, signal and review projections, shared audit projections of signals, and both exports under the candidate lock. A retired result appears only as the neutral `result_removed` state. The identity collector checks candidate liveness and the exact active bound receipt before emitting, so queued work cannot restore retired evidence. Preserve other candidates' and units' records. Replacement and standalone withdrawal leave this candidate's other-purpose grants, non-verification evidence and eligible projections intact. Scheduling erasure withdraws all purposes under the consent spec. Other providers apply their own withdrawal and registry erasure rules.
- **Expiry.** The periodic job `integrity.expire_verifications` calls the named `ats-core` operation `discover_expired_verifications` (ADR 0003 §1). Its read-only `SystemTx` returns bounded batches of organization, business unit, candidate and verification IDs for unfinished rows due for expiry. Page in expiry and verification ID order at a fixed sweep cutoff so a skipped entry cannot prevent later entries from being checked. Close discovery before processing. For each entry, open `TenantTx` for its organization and read and write with explicit organization and unit predicates and those IDs. Lock the candidate first and the verification second, then recheck status and expiry against the current clock. Expire only a still-unfinished, due row, clear its callback digest and provider reference, invalidate its link and binding, and audit the transition once. Skip a missing, changed-scope or terminal row. The API and worker obtain discovery through these two core operations.
- **Audit.** `audit_logs` keeps the operational events `identity_verification.requested`, `.started`, `.declined`, `.cancelled`, `.expired`, `.failed`, and `.completed` with the standard audit envelope and details limited to the verification ID, candidate ID, optional application ID and provider ID. Every completion uses the same action and details shape. Outcome, assurance, name match, provider reference and proof data stay out of this immutable record. The result lives in erasable verification storage. Signal collection, supersession and human decisions use the result-neutral immutable records of §5.2, §6.1 and §7.3. The shared audit visibility rule of §7.1 applies to all verification actions listed here and to shared consent and link events that identify verification, regardless of who initiated the transition. Shared events retain only the existing audit fields and the scoped identifiers and classification needed by §7.1. Keep verification results, provider references and proof data out of these events.

### 7.7 Privacy notice (CE, S1)

Each pack's privacy notice (consent spec §6.2) gets a new version in `en-US` and `pt-BR` with one paragraph. It says that Talvoro checks applications for integrity signals (contact details, document metadata, the network country of an online application, and consistency between interviews and the resume), that a person reviews every signal, and that no signal decides an application by itself. The notice coverage test passes.

### 7.8 Candidate data (CE, each slice for its tables)

A provider of the candidate data registry (ATS-002 S7) claims every table of this epic. The schema test of unclaimed `candidate_id` tables passes.

- **Export, to the candidate and to staff:** include eligible signals with their kind, evidence, status, and dates; their reviews' decisions, dates, and notes; statements; eligible document metadata; and verifications with their outcome. Omit reviewer identity in the candidate's own export (as the pipeline spec's P5 does for scorecards). Omit duplicate-phone holder IDs and match evidence, and PDF-template peer IDs and peer counts, in both exports. Exclude free-text review notes and their salts for `shared_phone` and `pdf_template_reuse` from both exports, including when an otherwise eligible decision is exported. Export PDF metadata without the raw template fingerprint.
- **Template reuse eligibility in both exports.** Apply §6.3 to the staff viewer's authorized sources. The candidate audience can access only its own sources. Below the threshold omit the signal, decision, note and projected audit records without any omission count or reason. Independently eligible subject PDF metadata stays visible.
- **Consistency eligibility in both exports.** Apply §6.5 to stored comparisons and current and superseded consistency signals. Before counting provenance omissions, use the ATS-006 §5.1a scoring lookup under the registry's candidate lock. Export a comparison only if its parse ID and grant ID match the current eligible scoring parse and active grant and the comparison is still valid for the active statement set. A comparison that fails any of these checks is omitted without a count. This includes a comparison whose inbound email source the scoring lookup excludes after a mailbox correction. Omit stale-grant signals, related reviews and notes, and their projected audit references without a count. For signals under the active grant, check source provenance below before checking current comparison freshness. This preserves the existing count-only omission for a previous-address source even if the signal's comparison is stale. Hide a signal whose source fails live eligibility for another reason, or whose current evidence fails the comparison check, without adding an omission count. Eligible superseded signals remain exportable. Evaluate standalone interview statements independently.
- **Staff blind-review projection.** Use the authenticated staff audience from ADR 0008 §4 and enforce §7.1 in the export transaction. While locked, omit the integrity provider's sections, including all signals, reviews, notes, statements, document integrity metadata and verifications. Mark the export partial with `blind_review_pending`. Use a single omission entry for the integrity provider, independent of which sections contain data, with no item count or identifiers. The candidate portal export keeps its existing eligibility rules.
- **Previous-address provenance in both export paths.** Apply the Fast Apply §5.7 check under the registry's candidate lock with the proof-key digests of the candidate's current email and phone. For every comparison that passes the consistency eligibility checks above and for every otherwise eligible signal derived from a submission or a document, resolve the subject's contributing Fast Apply submissions directly or through the document or scoring parse. Keep the provenance for superseded signals. A submission-backed item is exportable only when each source submission was confirmed and its proof-key digest matches the current key of that kind. For every inbound email source, apply ATS-006 §4 and §5.1a under the same candidate lock and require an accepted document. Load the source document's stored sender proof digest (`candidate_documents.sender_key_digest`) and compare it with the digest of the candidate's current email proof key. An accepted inbound document from a previous address is ineligible even while the scoring grant remains active. An absent current email fails the match. Missing sender provenance is unverifiable. Resolve provenance through the actual source document (including through a comparison's parse). Sharing an object key with an eligible document does not change that provenance. Standalone PDF metadata uses the same document provenance checks. Staff uploads with no Fast Apply or inbound email source use the existing export rules. If either required provenance check fails, omit the affected metadata, comparison, or signal, and any associated review and note. For previous-address omissions reuse Fast Apply's `status: "partial"` and `omitted` entries, with `reason: "confirmed_under_previous_address"` and one count per affected section, including `integrity_signals` and `document_integrity_metadata`. Count each omitted top-level item once in its section. Linked reviews, notes, and projected audit records do not add separate counts. The omission includes no identifier, evidence, content, date, link, or filename. Omit unverifiable provenance as count-only partial data as well, with `reason: "source_provenance_unavailable"`. Standalone interview statements are evaluated independently of signals derived by comparing them to a document.
- **Projected audit records in both exports.** Suppress every audit record projected through a signal omitted by the evidence eligibility or provenance checks, including emission, supersession and review decisions (§6.1, §7.3). Apply the same provenance decision under the candidate lock before projecting any subject ID, event date or review linkage. These records add no omission counts. Leave immutable audit storage intact.
- **Erasure (one registry transaction):**
  - keep the signal row, kind, and review status for non-verification signals. Delete verification signals and their note and audit linkage as specified in §7.6. Before providers delete source submissions, documents, or statements, clear the corresponding nullable references on retained signals, including already superseded rows. Clear any other nullable subject reference whose source is deleted in the same transaction. This ordering applies across registry providers.
  - In the same transaction clear evidence and its fingerprint, set `evidence_purged_at`, and make affected signals non-current with reason `candidate_erased`. Delete notes, statements, document metadata, and subject provenance that is no longer needed. Erasing a matched phone holder or PDF-template peer clears secondary evidence and its fingerprint on other candidates' affected signals, including superseded signals and peer contributions beyond the display cap. Clear the matching peer provenance and delete the affected note rows, including salts, in that same transaction, for current and superseded signals. Preserve each append-only decision and its digest byte-for-byte. Apply current visibility rules to retained records. Queue recomputation from remaining eligible inputs where applicable. A1 specifies how secondary evidence writes serialize with this purge so in-flight collectors cannot restore erased evidence.
  - Verifications follow §7.6. Unfinished requests become cancelled, callback state and links are invalidated, and provider details are cleared.
  - The append-only reviews stay as they are. Resolve their opaque references through surviving eligible signals before projection (A2). Omit detached decisions without an omission count in both exports.
- **Canary test (S1, extended per slice):** a unique canary in the candidate's name, email, and phone, in a PDF author, in a statement, in a note, and as the client IP finds none of them in any row of `audit_logs` or `integrity_signal_reviews`, in any log line, or in any job payload. The raw client IP is found nowhere in the database. Fast Apply's A9 counter digests remain confined to its rate-limit storage (§6.4).

## 8. Edition split

| Part | Edition |
| :--- | :--- |
| Signal store, review, collectors, consistency, the identity trait, the flow, and the test provider | CE |
| Panel, statements form, verification pages | CE |
| Regional identity verification adapters (ID.me, CLEAR, Gov.br, Serpro, eIDAS) | Phase 2 (§12; EE when built) |

Nothing in this epic imports from `ats-ee`. The edition parity transcript gains a signal list and a review (S1), a statement and a consistency read (S3), and a verification request with the test provider off (`409 verification-unavailable`, S4).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → (S2, S3, S4, S5) → S6**. Backend engineers take S1 to S4. S2, S3, and S4 run in parallel once S1 is merged. The frontend engineer takes S5 as soon as S1 is merged, and S6 after S3, S4, and S5. S1 delivers the signal and review contract, the evidence schema of every kind included, that S5 builds on.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Size (changed lines, estimate) | Depends on | Waits for |
| :--- | :--- | :--- | :--- |
| S1 Signal store, human review with its append-only record, contact signals, and the zero auto-rejection guarantee (the API contract) | 2,400 | ATS-004 S1 (applications); ATS-004 S3 (panel status and staff export audience); ATS-005 S2 (confirmed submissions and duplicate hints); ATS-002 I1 (identity keys and field visibility) | ADR: A1, A2, A3, A4 |
| S2 PDF metadata, phone line type, and network country signals | 2,200 | S1; ATS-005 S2 (submissions, confirmation and A9); ATS-006 S1 (eligible documents and extraction); ATS-006 S2 (inbound document provenance); ATS-002 I1 (normalized phone keys) | ADR: A4, A5, A6 |
| S3 Interview statements and cross-stage profile consistency | 2,000 | S1; ATS-006 S1 (the parsed profile, the scoring parse, the consent purge); ATS-004 S3 (panels); ATS-005 S2 (Fast Apply export provenance); ATS-006 S2 (inbound document provenance); ATS-002 I1 (candidate key corrections) | — |
| S4 Opt-in identity verification: the trait, consent, portal flow, callback, and test provider | 2,300 | S1; ATS-002 I1 (optional email and proof-key binding) | ADR: A7 |
| S5 Integrity Signals panel: evidence drill-down, Mark reviewed, Dismiss with note, review record | 1,800 | S1 (the contract it builds on); ATS-004 S4 (the drawer); ATS-005 S2 (confirmed submission fixture); ATS-002 I1 (key uniqueness and visibility) | — |
| S6 Interview statements form, consistency evidence, verification request and portal pages, and the epic's journey | 2,000 | S3, S4, S5; ATS-004 S5 (the scorecard drawer); ATS-002 S8 (portal pages); ATS-002 I1 (live candidate with no email) | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time. Each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-002; ATS-004; ATS-005; ATS-006; ATS-007; ATS-008; ATS-011; ATS-012; ATS-015; ATS-023 |
| :--- | :--- |
| S1 | Tables: `application_submissions` (confirmed phone, ATS-005 S2), `candidates` (identity keys from ATS-002 I1; the response gains `integrity`), `applications` (read; the response gains `integrity`), `audit_logs` (new actions). Files: the status-only scorecard repository and staff export audience (ATS-004 S3), the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004, ATS-005, ATS-008, ATS-011, ATS-012, ATS-015, ATS-023 add permissions), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`) and the shared audit endpoint (`crates/ats-api/src/routes/audit_logs.rs`, ATS-002 S3), the problem types (`crates/ats-api/src/error.rs`), the candidate create and update functions (`crates/ats-core/src/candidates.rs`, the enqueue; ATS-002 I1, ATS-005 S2 and ATS-023 S2 change them), Fast Apply confirmation, exact key lookup and phone masking (ATS-005 S2 and ATS-002 I1), the application response (`crates/ats-core/src/pipeline/`; ATS-004 S2, S6, S7, ATS-005 S2, ATS-006 S1 change it), the privacy notices (`crates/ats-core/src/country_packs/*/notices/`; ATS-008, ATS-012 add purposes), the provider list (`crates/ats-core/src/privacy/registry.rs`), the append-only schema test and `docs/deployment/database.md` (the new table's grants), `crates/ats-workers/src/lib.rs` (the `integrity.*` jobs; ATS-004 S2, ATS-005, ATS-012, ATS-015, ATS-023 add jobs), the cross-tenant proptest harness, the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Tables: `application_submissions` (new column; ATS-005 S2 creates it), `candidate_documents` (read; the list response and ATS-006 S2 sender proof provenance), `document_integrity_metadata` (new). Files: the Fast Apply intake and the confirmation transaction (`crates/ats-core/src/career_site/` or where ATS-005 S2 puts them; ATS-006 S1 changes the confirmation), the extraction child process (`crates/ats-workers/`, ATS-006 S1), normalized phones (ATS-002 I1), the A9 rate-limit path (ATS-005 S2; reused), the trusted proxy client IP (`crates/ats-api/src/`; read only), configuration (`IP_GEO_DATABASE_PATH`), `Cargo.toml` and `Cargo.lock` (A6), `crates/ats-workers/src/lib.rs`, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S3 | Tables: `interview_statements` (new), `audit_logs` (statement events), `resume_parses` (read only), `candidate_documents` (ATS-006 S2 sender proof provenance, read only), `scorecard_submissions` (panel rows, read only through the status repository of ATS-004 S3). Files: the shared audit endpoint visibility contract from S1 (ATS-002 S3 endpoint), the candidate key correction path (ATS-002 I1, the enqueue), the consent purge of ATS-006 (`crates/ats-core/src/resumes/`; the purge transaction gains the signal purge), the parse success and resume document selection paths (ATS-006 S1, the enqueue), the skill name normalization (ATS-006 S3; read only), the Country Pack directories (`integrity/legal_suffixes.txt`, new), `crates/ats-workers/src/lib.rs`, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S4 | Tables: `identity_verifications` (new), verification delivery outbox, `applications` (scoped candidate/application key; ATS-004 S1), `candidates` (email revision and correction; ATS-002 I1), `audit_logs` (operational events), `privacy_consents` (a new purpose value), `portal_links` (a new `kind`; ATS-005 S2 adds `application_confirmation`). Files: application access and erasure integration (ATS-004 S1), the existing email adapter and worker registration (ATS-000 S6), the shared audit endpoint visibility contract from S1 (ATS-002 S3 endpoint), the candidate email correction path (`crates/ats-core/src/candidates.rs`), the shared erasure scheduling transaction (`crates/ats-core/src/privacy/erasure.rs`; ATS-002 S7), the consent purposes and notices (`crates/ats-core/src/privacy/`, `country_packs/*/notices/`; ATS-008, ATS-012 add purposes), portal routes, proof-bound links and `PortalMe` (`crates/ats-core/src/portal/`; ATS-002 I1, ATS-005 S2, ATS-006 S4), `Extensions` (`crates/ats-core/src/extensions.rs`; ATS-022 registers Enterprise modules), configuration, `crates/ats-workers/src/lib.rs`, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S5 | Files: the application drawer (ATS-004 S4; ATS-004 S5, ATS-005 S5, ATS-006 S5 add sections), the candidate page (`frontend/src/routes/_app/candidates/$candidateId.tsx`; ATS-005 S5, ATS-006 S5, ATS-023 S3 change it), the locale bundles, `frontend/e2e/fixtures/`. |
| S6 | Files: the scorecard drawer (ATS-004 S5), the application drawer and candidate page (S5's), the portal routes (`frontend/src/routes/privacy/`; ATS-002 S8, ATS-005 S5, ATS-006 S6 add pages), the locale bundles, `frontend/e2e/fixtures/`. |

### S1. Signal store, human review with its append-only record, contact signals, and the zero auto-rejection guarantee (backend; full gate)

Depends on: ATS-004 S1, ATS-004 S3, ATS-005 S2, ATS-002 I1. Delivers the signal and review contract that S5 builds against.

1. Migration adds `integrity_signals`, `integrity_signal_reviews`, and `integrity_review_notes` per §5.1 to §5.3, under forced row-level security, with `CHECK` constraints on every closed set (every kind of §6.1, S2 to S4's included), the partial unique index of one current signal per fingerprint, the unique review per scoped opaque audit reference, and composite source foreign keys that never cascade. The schema test covers the three tables, rejects a current signal without a fingerprint, and confirms that no immutable row has a foreign key to a signal.
2. `integrity_signal_reviews` is append-only, as consent spec S3 criteria 1 and 11 require: the triggers, the revoked privileges in the migration, the startup warning, and `docs/deployment/database.md`. Tests: `UPDATE`, `DELETE`, and `TRUNCATE` fail with SQLSTATE `55000`, and the grant test covers it.
3. `integrity.read` and `integrity.review` in the role matrix, its snapshot, the multi-tenant spec §6.2 table, and `GET /v1/roles`. An API key never gets either one (property test over every key scope).
4. The operations of §7.2 and §7.3 with their errors. The `IntegritySignal` schema is a `oneOf` with the evidence type of **every** kind of §6.1. The `integrity` summary is on the candidate and application responses, null without `integrity.read`. Review tests: the concurrent review race (one `200`, one `409`), `note.required`, `note.too_long`, a review of an anonymized candidate's signal (`410`), the note digest recomputed from the stored salt and note. Exercise a staff admin who also has a requested scorecard. Across the candidate and application summaries, both candidate-level and application-filtered lists (including a second application for the same candidate), detail, review POST, audit reads, and the staff export, check serialized responses for absence of signal IDs, notes, evidence and counts. Direct reads and review return `404` and write nothing. The partial staff export lists only the section-level blind omission. Without a pending scorecard, confirm ordinary authorized reads, a review returning its projection, and staff export work. The candidate portal export continues to include eligible data.
5. The audit regression checks that stored signal events and reviews use only the opaque reference, with no subject identifiers or source trace. An authorized audit read projects the public signal ID, never the opaque reference. An unresolvable reference yields no event or count. Add the shared audit rule of §7.1 and the pagination regression fixture that S3 and S4 extend. Interleave ordinary compliance events and scoped signal events, and page with a limit of one. For a `privacy.read` API key and a locked staff panelist, assert that unfiltered pages and cursors match the ordinary-event-only baseline, and action and subject filters on hidden events return an empty page with a null next cursor. An unlocked staff session with the required unit, candidate and application access sees its scoped events. Reconciliation (§6.1): `reconcile` and its proptest (determinism, idempotency, one current per fingerprint), the `integrity.collect` job with the candidate lock, the enqueue in the `ats-core` candidate create and update functions, in the writer's transaction, so candidate creation and email or phone changes collect. Confirmation, old/new phone matches and erasure queue the affected applicants (§6.2). `audit_logs` actions `integrity_signal.emitted`, `.superseded`, `.reviewed`, `.dismissed`.
6. Contact signals (§6.2): `disposable_email_domain` with the committed list (tests: an exact domain, a subdomain, an IDNA domain, a domain that only ends with a listed one's text and is not a subdomain), `shared_phone` (tests: Fast Apply submits a different candidate's stored phone as the secondary key. No signal before email confirmation, then one signal on the applicant's application. Both candidate keys stay unchanged. Writing the same stored phone to both candidates in the unit still gives `409 candidate-key-held`. A changed holder phone supersedes the signal. Holder erasure clears the match evidence. An anonymized holder, self-match, or a holder in another unit or organization never emits a signal. Masked phone access or missing candidate/application access exposes neither the row, count, audit projection nor review path. Exports contain no third-party match evidence).
7. The privacy notice versions of §7.7 in every pack and locale.
8. **Zero auto-rejection (§6.7):** the source test with a failing fixture per rule. The **never-rejects proptest** harness of §10 runs with the contact collectors and reviews. S2 to S4 extend it.
9. The candidate data provider for the three tables (§7.8): export, with no reviewer identity in the portal export (serialized check), and erasure. In both export paths assert previous-address phone signals and their reviews are absent with count-only omissions. Erase an applicant with current and superseded signals and confirm its submission row is deleted after the reference is cleared. In a separate case put a holder-identifying canary in current and superseded shared-phone review notes. Assert both complete serialized exports omit the canary and note fields. Erase the holder and assert the canary and corresponding note and salt rows are absent from retained data, the signals lose evidence and fingerprints, and the immutable decisions stay byte-for-byte unchanged. The canary test of §7.8 covers this slice's fields.
10. Cross-tenant proptest over the new operations and tables, route coverage, and the edition parity transcript.

### S2. PDF metadata, phone line type, and network country signals (backend; full gate)

Depends on: S1, ATS-005 S2, ATS-006 S1 and S2, ATS-002 I1.

1. Migration adds `document_integrity_metadata` (§5.4) and `application_submissions.network_country_code` (§5.5). The schema test covers both.
2. `integrity.document_metadata` (§6.3) in the extraction child process with resume parsing A1's limits (A5). **Committed synthetic fixtures, one per case:**
   - the information dictionary only, XMP only, and both disagreeing (the dictionary wins);
   - `OriginalDocumentID`, `DocumentID`, and trailer `/ID` each as the fingerprint source;
   - an encrypted file, a malformed file, and a file past the limits, each `unreadable`;
   - a DOCX, which is `not_pdf`.
3. The document signals of §6.3 with the committed generator and generic author lists:
   - `pdf_author_mismatch`: tests with a matching author, an author with an accent difference, a shared generic author, a localized placeholder in the effective pack, and another person's name;
   - `pdf_generator_listed`: a creator and a producer each matching an entry;
   - `pdf_template_reuse`: two, three, and four candidates sharing a fingerprint; a document outside the window; an anonymized candidate not counted. For staff projections test the authorized peer set and count with mixed permissions, including an inaccessible document, inaccessible candidate, and peer in another unit. Count before the 20-link cap and exercise list, detail and the review response. Give a viewer access to the subject and one qualifying peer while a hidden peer brings the unit to three. Assert no signal, candidate or application count contribution, decision, note or related audit event before filtering or pagination. Detail and review return `404` with no writes. In both complete exports assert absence of the signal, decisions and audit rows, without an omission marker or count. Let a staff viewer see a second qualifying peer and verify signal, review and audit visibility and the authorized peer count where allowed. Their staff export includes the signal and decision without peer IDs, counts or notes. The candidate export still omits the signal. Independently eligible subject PDF metadata stays visible.

   A document of an unconfirmed submission is never read (test: its job is never queued, and confirming the submission queues it). A document made ineligible supersedes its signals. Accept an inbound PDF with metadata, a current author mismatch and a superseded generator signal, and record related review and audit history. Correct the mailbox while holding collection, with the scoring grant left active. Repeat the staff checks after collection fails and after successful supersession: the prior document's integrity metadata is null, neither signal or its associated review is visible in list or detail, candidate and application counts exclude both, and direct review of either returns `404` with no writes. With action and subject filters and page size one, shared audit matches a baseline without those events, including cursor boundaries. Verify the stored audit is unchanged. An eligible document accepted under the current mailbox appears with its metadata, signal, count, review and audit projections for the authorized staff user.
4. `voip_phone` (§6.1) through the line-type data chosen by this spec's A4, using ATS-002 I1's normalized E.164 value. Tests: a VoIP number of the `us` and `br` metadata, a mobile number, and a fixed-line number.
5. The network country (§6.4): `IpGeoLocator` with `MmdbIpGeoLocator` (a test database built in the test from the documentation ranges), `NoopIpGeoLocator`, and `FixedIpGeoLocator`. Integrity stores only the country. Fast Apply A9's keyed counters and limits still operate when geolocation is disabled. `network_country_mismatch` is computed at confirmation, with tests for the job's country, the candidate's country, an unset candidate country, and an unconfirmed submission (no signal). **Canary:** the client IP, sent through `X-Forwarded-For` from a trusted proxy, is found in no table column, log line, metric label or job payload. Exercise A9 in the same test: its existing limits still apply, and its IP-derived digests appear only in its counter storage, with none in integrity records, fingerprints, audit, exports or jobs.
6. The responses of §7.4, null without `integrity.read` or while §7.1 locks the viewer. Exercise the same lock in staff export for document metadata and network country evidence.
7. The never-rejects proptest and the determinism proptest gain these collectors and fixtures. The candidate data provider and the canary cover the new table. In portal and staff exports exercise a corrected email and a corrected phone on confirmed submissions, across network-country signals, PDF signals and standalone PDF metadata. Assert the exact section counts in both complete exports. A template hidden by the audience threshold contributes zero to provenance omissions even when its source also fails the current-proof check. In an isolated fixture with one previous-address PDF, one listed-generator signal and one threshold-hidden template signal, both exports have exactly one previous-address omission in `integrity_signals` and one in `document_integrity_metadata`, with no other integrity omissions. Include current-key and staff-upload controls, a missing-provenance omission, and no peer IDs or counts in either export. In both exports, keep the scoring grant active while correcting the email after an inbound email PDF was accepted and its signal reviewed. Verify that its standalone metadata, current and superseded signals, and linked reviews and notes are omitted with count-only partial data. An accepted inbound PDF matching the current email remains eligible. Erasure deletes the submission and document sources after detaching their signal references and clears fingerprints. Put a third-party canary in review notes for current and superseded template signals. Both complete serialized exports omit the canary, including when staff can establish the threshold and export the decision. Erasing a peer, including a contributor outside the display cap, purges evidence, fingerprint, peer provenance, notes and salts from affected current and superseded signals. Assert the canary and note and salt rows are gone from retained data and decisions stay byte-for-byte unchanged.
8. Cross-tenant proptest, route coverage, parity transcript.

### S3. Interview statements and cross-stage profile consistency (backend; full gate)

Depends on: S1, ATS-006 S1 and S2, ATS-004 S3, ATS-005 S2, ATS-002 I1.

1. Migration adds `interview_statements` (§5.6) with its `CHECK` constraints. The schema test covers it.
2. The operations of §7.5 with their permissions:
   - a panelist (requested or submitted) records statements;
   - an interviewer on no panel of the application gets `403`;
   - a panelist without `integrity.read` reads only their own statements and no consistency result. Exercise the same limits for a staff panelist with `integrity.read` and `integrity.review` while §7.1 is locked, including staff export and denial of peer retraction;
   - only the author or `integrity.review` retracts;
   - an API key with `applications.manage` made by an authorized user gets `403` for recording and retraction, with no statement change, audit write or collector job, and `404` for both reads. An authorized staff session records and retracts successfully. Verify that each row and audit actor uses the acting session user's ID and that the statement response names its actual author;
   - extend the S1 shared audit regression with recorded and retracted events for the panelist's own and a peer's statements. A `privacy.read` API key and a locked staff panelist with `privacy.read` and `integrity.read` see neither set, including under action and subject filters and across pages. Ordinary compliance events remain visible, and the authorized unlocked session sees the statement events in its scope.
3. `integrity::consistency::compare` (§6.5) with the committed legal suffixes of the `us`, `eu`, `br`, and `generic` packs, including each pack list's source and version metadata, and its proptest (all four properties). Example tests, one per mismatch code. Further cases:
   - `Google LLC` matches `google`, and `Example Holdings Ltda.` matches `example holdings` using the BR pack;
   - two positions at one employer pick the one whose dates overlap;
   - for tied overlap and start distance, where only one position matches the supplied end month or current status, both input orders produce zero mismatches and no signal;
   - with both starts at January 2020 and a stated end of December 2022, compare matching employers and titles whose positions end in September and October 2022. Both overlap and have tied start distances. Neither is exact, and only October is within the two-month tolerance. Both input orders yield zero mismatches and no signal;
   - record a statement for an Analyst role from January 2020 to December 2022. At the same employer, the resume gives an Analyst role from January 2016 to December 2018 and an Engineer role from January 2020 to December 2022. Both input orders select the Engineer role by date overlap, emit exactly `title_differs` with the Engineer position and the original titles as evidence, and produce the same signal fingerprint;
   - in a separate tie where both positions produce a mismatch, reversing the positions produces byte-identical mismatch evidence and the same fingerprint;
   - a tolerance boundary at exactly 2 and 3 months;
   - `current` against an end month.
4. The triggers of §6.1 for the `consistency` collector, with consistency `status` `pending`, `no_consent`, and `no_parse`. Tests:
   - a new scoring parse recomputes and supersedes with `evidence_changed`. Under the same active grant, replace parse A with succeeded parse B and make comparison recomputation fail, leaving A's stored comparison in place. The route returns `pending` without A's parse ID, check timestamp, or mismatches, and neither export includes A's comparison. While recomputation is failed, hide A's still-current signals from staff and both exports even when A's source document remains eligible. Eligible superseded signals from A remain visible in history. On successful retry, the route returns `checked` for B and both exports include B's result;
   - start with a checked comparison for two active statements, one with a mismatch. Retract the mismatching statement and force recomputation to fail with the same scoring parse and grant. Verify the write invalidates the previous comparison, the route returns `pending` without its parse ID, check timestamp, or mismatches, and neither export includes the previous comparison, with no provenance omission for it. Retry successfully. The route returns `checked` and both exports include the replacement comparison with only the remaining statement. The retracted statement's signal is superseded with `statement_retracted` and remains in eligible signal history. Then record a new statement with collection held. Assert the route returns `pending` and both exports omit the previous comparison before collection runs;
   - While the scoring grant stays active, start with a checked comparison for an explicitly selected, accepted inbound email document and an older eligible staff-uploaded document with an existing succeeded parse under the same grant. Hold collection and correct the mailbox. The real ATS-006 §5.1a lookup excludes the selected document and chooses the newest eligible fallback. The correction commits a consistency job. The route reports `pending` and both exports omit the old comparison. With collection held and again after it fails, check staff list, detail, both summaries, review and shared audit. The prior signal contributes no pending counts or data, detail and review return `404` with no writes, and audit results with action and subject filters and page size one match a baseline without the hidden events, including cursors and page boundaries. Keep unrelated events as controls and confirm the stored audit is unchanged. Retry without an explicit selection or a new parse. The route returns `checked` for the fallback's existing parse and both exports include its comparison. Assert the replacement uses the fallback's evidence, its mismatch signal (when emitted) is reviewable, and the prior signal is superseded and stays hidden;
   - the consent withdrawal purge clears evidence and fingerprints on current and superseded signals and sets `evidence_purged_at` in the purge's transaction, and the signal leaves the pending count;
   - a grant recomputes;
   - create a succeeded scoring parse, a stored comparison result, and current and superseded mismatch signals under grant A. Withdraw A, grant B, and hold the ATS-006 purge job. With A's rows still stored, run a queued collector and verify it emits no mismatch. Consistency returns `no_parse` without A's result or metadata even when collection is pending. The signal list, detail, candidate and application counts, review action, and scoped audit projection conceal A's signals and related reviews. Verify the review action writes nothing. Both staff and candidate portal exports omit A's comparisons, signals, and related reviews and notes. Verify standalone statements remain eligible under their existing rules;
   - while purge is still held, store a succeeded parse under B yielding the same mismatch and run the collector. The consistency result and the new signal use B, with a fresh review state. Run the purge twice. Verify A's comparison is removed and A's signal evidence and fingerprints are cleared. B's result and evidence stay visible to eligible readers in both exports and the staff projections.
5. Statements and consistency results in the candidate data provider (export and erasure), and the canary for statement text. Both exports omit a signal derived from a previous-address Fast Apply resume, with a count-only omission. In a separate fixture with no other integrity omissions, use an accepted inbound email resume to store one current comparison, one current and one superseded mismatch signal, with linked reviews and notes. Hold collection and correct the candidate's email while keeping the scoring grant active and leaving the old parse, comparison and signals stored. Verify that the real ATS-006 §5.1a lookup excludes the old document as a scoring source. Use a portal session authenticated under the corrected mailbox and an authorized unlocked staff session for the two exports. Both omit the old comparison without a count and omit the two signals with their reviews, notes, and related projected audit records. Before correction, verify the complete exports project available emission, supersession, and review decision events through the signals. After correction, verify neither complete export projects any such event for either omitted signal, including its subject ID, event date, or review linkage. A current-address signal and its eligible audit records remain visible, and the stored audit rows are unchanged. For this provider, both exports contribute exactly one omission entry, `{ section: "integrity_signals", count: 2, reason: "confirmed_under_previous_address" }`, and set `status: "partial"`. There is no omission entry for comparisons, reviews, notes, audit records, statements, or document integrity metadata (which this fixture does not create), and no source detail. Standalone statements and an eligible comparison for a separate application with a current-email source remain exportable. Erasure detaches the source document and statement references before deleting those rows, clears fingerprints on the affected signals, and preserves immutable decisions.
6. The never-rejects proptest gains statements, retractions, and parses. The determinism proptest gains the collector.
7. Cross-tenant proptest, route coverage, parity transcript.

### S4. Opt-in identity verification: the trait, consent, portal flow, callback, and test provider (backend; full gate)

Depends on: S1, ATS-002 I1, ATS-004 S1.

1. Migration adds `identity_verifications` (§5.7) with the unfinished and live state uniqueness constraints, the candidate mailbox revision if needed, the `identity_verification` purpose in the consent ledger's `CHECK`, and the `identity_verification` portal link kind. The schema test covers them and the scoped, erasable receipt association, including receipt uniqueness and refusal of mismatched scope or purpose. The existing ledger columns and append-only guards remain in place.
2. The trait of §6.6, the providers per pack (`integrity/identity_providers.toml` in `us`, `br`, `eu`, `generic`), the registry in `Extensions`, availability, and `FakeIdentityVerifier` with its markers. Startup refuses the test provider when `APP_ENV=production` (test).
3. The `identity_verification` notices of every pack in `en-US` and `pt-BR`. The notice coverage test passes.
4. The staff operations of §7.6 with the request email (Mailpit: one message, the link, the sentence that declining has no effect), `verification-unavailable` (provider off, and provider on for a live phone-only candidate), `verification-in-progress`, the rate limit, and cancel. For the phone-only case assert availability is false with `no_email`, create returns the same reason, and no verification, link, mail, signal or rate-limit charge is created. A live candidate with email can request verification with the provider enabled.
   - Supply an application belonging to another candidate in the same unit even though the caller can read it. Repeat with an inaccessible application of the target candidate, a cross-unit and a cross-organization application, and an unknown ID. Each returns the same `404` and leaves quota, unfinished slots, verification and link rows, outbox and job queue, Mailpit, audit, and signals unchanged. Verify a valid associated request stores the exact scoped tuple and omission stores null. The schema test rejects any incoherent tuple even when all component IDs exist.
   - Hold invitation delivery after create. Roll back erasure scheduling under a legal hold and prove the delivery stays pending, the attempt and link stay usable and the ordinary portal delivery is untouched. In a fresh case, commit scheduling before releasing delivery. Check cancellation and removal of send material in the scheduling transaction, then run the stale job twice and assert no verification mail or link-sent event. Ordinary portal mail still arrives. Repeat stale-job refusal for mailbox correction, including a correction back to the old address, and for withdrawal, direct erasure, staff cancellation and expiry. Exercise wrong scope, a different attempt's link and an expired or used link. Pause a send after handoff authorization, commit invalidation and release the sender. An already authorized send can finish once, but its link is unusable, and replay, worker retry and an uncertain send result cannot create another handoff. Verify link-sent audit only for a confirmed send.
5. The portal operations and the callback (§7.6). Tests:
   - ordinary email, enrolled phone and verification-bound sessions get `403 consent.verification_start_required` on a generic grant, with no ledger, audit, notification or verification writes. Existing receipt and withdrawal routes still work;
   - a valid bound start with an earlier active grant for the same purpose and notice appends exactly one fresh receipt using only the existing ledger fields and binds it to this attempt, provider and notice on the erasable verification row. The prior ledger row is unchanged. A repeat writes no grant or binding. Test a missing binding, wrong scope and an otherwise active receipt bound to another attempt, provider or notice at start, callback and collection. They authorize no provider processing, result or signal. A valid bound receipt returns the test provider URL and permits completion;
   - pause the provider after the first start transaction, correct the candidate's email, then release the provider. The stale request returns `401`, with no redirect or stored provider reference. Exercise both a successful start response and a provider failure. The attempt stays cancelled and neither response writes a stale state transition or audit event. Verify that a fresh request for the corrected address can use the released slot;
   - correct the email after the provider reference is stored, both before callback discovery and while completion is in flight. The old digest and reference are cleared and the old callback returns `invalid`, with no result, completion audit, collection job or signal. A fresh request can start and complete on the corrected address within the existing rate limit. In a separate run, restore the prior address before releasing the in-flight completion. The original link, session and callback remain invalid;
   - decline succeeds once for the bound current-mailbox session. Every phone tier, an unbound current email session, a session bound to a different verification, a revoked mailbox session, and a cross-candidate or cross-unit request are refused without changing consent, verification state or audit;
   - a changed notice gets `409 notice-changed`;
   - the callback stores each outcome of the test provider's markers after authenticating the completion for the stored provider reference. Assert that the committed row has a null provider reference and state digest for every outcome;
   - while the local state is valid, test an unverified completion, an authenticated completion for a different reference, and a callback arriving before the provider reference is stored. Each returns `invalid` and leaves the verification row, digest, audit log, and collection queue unchanged;
   - a replayed callback, a callback with an unknown state, an expired state, and another provider's path all redirect with `invalid` and change nothing;
   - a valid callback resolves only its own scope despite overlapping provider reference values in another tenant or unit. Unknown state never calls the provider. Guarded reads and writes refuse mismatched organization and unit IDs. Expiry discovers due rows across two organizations and two units, touches only their scoped rows, and rechecks a row that becomes terminal between discovery and processing. Re-running expiry records no duplicate event. Decline and expiry give no signal;
   - extend the S1 shared audit regression to all seven verification actions, `consent.granted` and `consent.withdrawn` for `identity_verification`, and each shared portal event written for verification links, including link sent and sign-in when written. Interleave ordinary compliance, other-purpose grants and withdrawals, and ordinary portal events. For a `privacy.read` API key and a locked staff panelist with `privacy.read` and `integrity.read`, compare rows and cursors at page size one to the ordinary-event-only baseline. Action and subject filters preserve matching ordinary rows and disclose no verification rows, counts or page boundaries. An authorized unlocked session sees only scoped verification events. Exercise a verification link and session after source removal and verify the protected rows never fall through to ordinary visibility. Compare persisted audit records before and after projection to verify that the reads leave the append-only records intact;
   - run withdrawal and erasure separately after each completed outcome. For negative and inconclusive outcomes, exercise current and superseded signals, pending signals and both human decisions, with a dismissal note containing the result. Inspect retained verification and signal data together with the stored audit events, immutable review rows, staff audit and signal/review projections, and both exports. The completion event and immutable decisions survive byte-for-byte with their allowed fields. No retained field or join resolves the old opaque reference to its candidate, application, signal or verification, or recovers the classification, outcome, note, fingerprint or result metadata. Neither export nor staff audit surfaces detached evidence, reviews, identifiers, counts or markers. Direct lookup by the old public signal ID returns `404`. An unrelated visible contact signal and its audit and review projections still resolve in the withdrawal case.
   - complete attempt A with a result-bearing signal and dismissal note; request B for the same provider and notice and confirm A still appears before B starts. Start B with a fresh grant and check A immediately shows only `result_removed` to authorized staff and in both complete exports. Neither export, staff detail, review or audit projection, nor retained data exposes A's result, signal classification, note, salt or audit mapping. Complete B with a negative result and review note, then withdraw the purpose. Run separately through portal and staff withdrawal. Verify both attempts stay purged, their receipt associations are absent, the ordinary receipts and authorized result-neutral operational events remain, and the immutable ledger and decisions are byte-for-byte unchanged apart from the appended withdrawal. Include an earlier result with no usable receipt in the withdrawal fixture so a latest-grant-only purge fails. Re-run withdrawal and queued collection to check idempotency. Assert that other-purpose consent, a visible non-verification signal with its review and audit projection, and an independent scoped candidate's verification evidence remain unchanged;
   - under a legal hold, complete attempt A with a negative result, signal and review note, then request B without starting it. Schedule erasure through the existing erasure operation. Before advancing the clock, assert the request is scheduled, all grants are withdrawn, A is `result_removed`, B is cancelled, and stored results, receipt associations, verification links and bindings, callback state, provider references, signals, notes, salts and audit mappings are cleared. Check staff detail, signal, review and shared audit projections and both complete export paths. Only neutral attempt states and eligible result-neutral activity remain. Ordinary portal access and an otherwise eligible unrelated contact signal remain during the hold. With the verifier enabled, retain a successful availability response from before scheduling, then assert that a new availability read returns false with a null provider and `erasure_scheduled`. Attempt creation based on the earlier response. Verify `409 erasure-scheduled` and no change from the post-scheduling baseline in verification rows, unfinished slots, portal links, email outbox, Mailpit messages, audit events, signals or rate-limit usage. Use the existing ordinary portal session again and verify it still has access. In a second case, start an attempt and pause the provider after the callback's first check, then schedule erasure and release the provider. Assert `invalid` for the late completion and a retry, with no result, completion event, collection enqueue or signal. Advance the clock past the effective hold and run the sweeper. In both cases verify erasure completes, ordinary portal sessions are revoked, verification evidence and receipt associations stay absent, and stored immutable receipts, events and decisions survive under their existing rules. Repeat staff reads and both export requests. The former portal session gets `401`, the staff export gets `410`, and no integrity projection or callback exposes the erased verification evidence;
   - pause the deterministic provider after the callback's first check, then withdraw, withdraw and grant again, or erase in separate cases. Release the provider and assert `invalid`, with no stored result, completion audit, collection enqueue or new signal. Race two callbacks and assert one completion and one enqueue;
   - run collection queued before withdrawal or erasure and assert it cannot restore a signal, note or audit linkage.
6. `identity_not_verified` for `not_verified` and `inconclusive`. Nothing is emitted for `verified`, `declined`, `expired`, `cancelled`, `failed`, or `result_removed` (test per status).
7. A staff panelist under the §7.1 lock cannot read availability or verifications, create a request, or cancel one. Assert no mail or state change. The staff export withholds the verification section. The never-rejects proptest gains verifications with every outcome. The candidate data provider and the canary cover the table.
8. Cross-tenant proptest, route coverage, parity transcript (test provider off).

### S5. Integrity Signals panel: evidence drill-down, Mark reviewed, Dismiss with note, review record (frontend)

Depends on: S1, ATS-004 S4, ATS-005 S2, ATS-002 I1. It runs in parallel with S2 to S4.

1. **Integrity Signals** section in the application drawer and on the candidate page, shown with `integrity.read`:
   - a header with the pending count, and a badge on the drawer's tab;
   - one row per signal with its kind's translated title, its category (contact, document, network, consistency, identity), its date, and its status;
   - pending signals first, then reviewed and dismissed;
   - "No longer current" for a superseded signal, and "Evidence deleted at the candidate's request" for a purged one.
2. **Evidence drill-down:** each row expands to a view per kind, built from S1's `oneOf` for every kind of §6.1, so S2 to S4's signals render when they arrive:
   - `disposable_email_domain`: the domain;
   - `shared_phone`: the submission and a link to the authorized holder. Explain that the submitted secondary phone matches the holder's phone and was not verified;
   - `pdf_*`: the author, generator, and fingerprint source, plus a link that downloads the document. The panel renders template reuse only when the server includes the signal under §6.3;
   - `network_country_mismatch`: the three countries by name, with the fixed text about VPNs, travel, and remote work, and that national origin is never a hiring criterion;
   - `profile_inconsistency`: a table of field, stated value, and resume value per mismatch, with the matched position;
   - `identity_not_verified`: the outcome, assurance, and name match.

   Each kind has a one-sentence "What this means" text saying the signal is evidence for a person to weigh, never a decision.
3. **Mark reviewed** (optional note) and **Dismiss with note** (note required, 2,000 characters with a counter), each in a confirmation dialog saying the decision is final and recorded. A `409` reloads the signal with a message, and the API's validation codes show on the note field. After the decision, the row shows the decision, the note, who decided, and when.
4. Users without `integrity.read` and staff with the §7.1 blind lock see no section and no badge. Users with it but without `integrity.review` see no action buttons.
5. Playwright E2E `frontend/e2e/integrity-signals.spec.ts`, in `en-US` and `pt-BR`, Light and Dark. Seeded through the API: a staff-created phone holder and a distinct applicant with a disposable email domain. The applicant confirms a Fast Apply submission by email with the holder's phone as a secondary key. Both records meet ADR 0010 §3. The resulting application is on the job's board.
   - A recruiter opens the drawer and sees both signals pending, with their evidence.
   - In a separate staff API response fixture, the authorized template projection shows the row, count and links for peers whose sources meet §6.3. An audience for which hidden peers alone meet the threshold sees no template row, badge contribution, links or review actions. This fixture runs without S2.
   - They mark one reviewed with a note, and dismiss the other with a note; dismissing without a note is refused on the field.
   - They reload and see both decisions with notes, author, and time.
   - The test reads `GET /v1/audit-logs` and finds `integrity_signal.reviewed` and `integrity_signal.dismissed` for the two signal IDs, and the application is still in its stage.
   - An interviewer sees no integrity section. An admin with a requested scorecard for that candidate sees neither the section nor its badge on the candidate page or application drawer. After submission of their final pending scorecard for the candidate, both reappear on refetch. A masked client reviewer in the Enterprise build sees neither the duplicate-phone row, its count nor its holder link. S1 covers the per-field check independently of the integrity role gate.
   - Axe checks.

### S6. Interview statements form, consistency evidence, verification request and portal pages, and the epic's journey (frontend)

Depends on: S3, S4, S5, ATS-004 S5, ATS-002 S8, ATS-002 I1.

1. **Statements form** in the scorecard drawer (ATS-004 S5) and in the application drawer: "What the candidate said", with rows of position (employer, title, start and end month, "current") or skill (skill, last used), and add and remove rows. It saves through `POST …/interview-statements` and lists the author's own statements with "Retract". An interviewer sees no consistency result and no signal. Exercise a staff panelist under the §7.1 lock: their own statements remain accessible, while consistency and identity verification stay hidden.
2. **Consistency view** in the Integrity Signals section: the consistency `status` with its explanation (`no_consent`: "The candidate has not consented to AI processing of their resume, so it cannot be compared"; `no_parse`; `pending`), and every statement with its mismatches or "Matches the resume".
3. **Identity verification** in the Integrity Signals section: "Request identity verification", shown when available, with a confirmation that names the provider and says that it is optional for the candidate. Show a localized "Identity verification requires an email address" message in place of the action when availability gives `no_email`. Show the same state if create returns `no_email` after email removal. For `no_provider`, show that identity verification is unavailable. For `erasure_scheduled` or a create response of `409 erasure-scheduled` after a stale availability read, replace the action with a localized message that identity verification is unavailable while erasure is scheduled. The list of verifications with their status, "Not completed" for `declined`, `expired`, `cancelled`, and `failed`, "Result removed" for `result_removed`, and "Cancel" for an unfinished one.
4. **Portal page** `/privacy/{organization_slug}/identity-verification` in the portal layout (ATS-002 S8):
   - the pending verification authorized by the bound email-link session, with the notice text;
   - "Verify my identity", which records consent through the bound start and goes to the provider. The ordinary consent page offers no grant control for this purpose.
   - "No thanks" on an authorized pending request, with the sentence that declining has no effect;
   - the return page reading `?result=completed` or `invalid`.
5. Playwright E2E `frontend/e2e/integrity-consistency-and-verification.spec.ts`, in `en-US` and `pt-BR`, Light and Dark, with the fake LLM provider, the test identity provider, and Mailpit:
   - an interviewer on the Interview panel records a position whose employer is on the resume with other dates, and a skill that is not on it;
   - a recruiter sees the `profile_inconsistency` signal with the exact stated and resume values;
   - the recruiter dismisses it with a note;
   - the recruiter requests a verification for a candidate whose name carries `[idv:not_verified]`;
   - through an ordinary portal sign-in the candidate finds no generic grant control for verification. The candidate opens the verification link from Mailpit, reads its notice, starts, and returns through the test provider. Check that the receipt is for this attempt, provider and displayed notice;
   - the recruiter sees `identity_not_verified` and marks it reviewed;
   - a second candidate declines, and the recruiter sees "Not completed" and no signal;
   - with the verifier enabled, a recruiter opens a live phone-only candidate and sees the email-required message and no request action. Mailpit receives no verification request for that candidate and the application has no identity signal;
   - under a legal hold, schedule erasure for the candidate who declined. With the verifier still enabled, the recruiter sees that verification is unavailable during scheduled erasure and has no request action. The candidate can still open the ordinary privacy portal;
   - all three applications stay in their stages.

   Axe checks.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. New dependencies (the MaxMind DB reader, A6; the phone line type metadata if not already present, A4) go to the CTO before they land, with their licenses on the `deny.toml` allow list.

Gate mode: every slice runs the full gate. A backend slice without pages still changes `frontend/` through the regenerated API types.

- **Never-rejects proptest (S1, extended by S2 to S4; the epic's gate).** A proptest generates a business unit with jobs whose pipelines have stages of every category, including `rejected` stages with stage-entry automations, and applications in random stages. It draws from **synthetic fraud fixtures**:
  - disposable domains, matching secondary phones on confirmed submissions, and VoIP phones;
  - PDFs with every metadata pattern of §6.3;
  - confirmed submissions from every documentation range of §6.4;
  - statements that mismatch a fake provider's parsed profile in every field;
  - verifications with every outcome.

  It runs a random interleaving of collections, reviews, dismissals, statement writes and retractions, parse results, consent withdrawals and grants, and verification steps. **After every step:**
  - every application's `current_stage_id`, `stage_entered_at`, and `stage_transitions` are unchanged;
  - no application is in a `rejected` stage that it was not in at the start;
  - no `stage_automation_runs` row and no `pipeline.stage_entry` job was written;
  - every `application_fit_evaluations` row is unchanged;
  - no email went out except the verification requests the sequence asked for.
- **Deterministic emission (same proptest).** At the end, the current signal set equals the set that one run of every collector computes on the final state, fingerprints included. A second full run inserts and supersedes nothing. Two runs of the same sequence from the same seed give identical signal rows, IDs and timestamps excluded.
- **Source test (S1):** the rules of §6.7, a failing fixture each.
- `proptest`: reconciliation (S1), `compare` (S3), zero cross-tenant access (every slice).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: **panel review, dismiss with note, and the persisted record** (S5); **statements, consistency evidence, and opt-in verification** (S6).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-021 S1 | Integrity signal store and review API: typed signals with deterministic fingerprints and reconciliation, the evidence contract of every signal kind, Mark reviewed and Dismiss with note with the append-only review record and erasable notes, disposable email domain and shared phone signals, `integrity.read` and `integrity.review` (users only), the privacy notice paragraph, the zero auto-rejection source test and never-rejects proptest | `cargo test -p ats-core -p ats-api -p ats-workers` (never-rejects proptest, reconciliation proptest, source test, append-only review table, review race, duplicate-phone visibility, provenance-filtered exports, source deletion and fingerprint purge, shared-phone note export and holder-erasure canary, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-021 S2 | PDF metadata signals (author mismatch, listed generator, template reuse) from eligible documents only, VoIP phone signal, network country signal from a never-stored IP address with pluggable locators | `cargo test -p ats-core -p ats-api -p ats-workers` (synthetic PDF fixtures, live PDF visibility during held or failed collection and after supersession, audience-scoped template threshold on signal, review, audit and exports with exact omission counts, peer-note export and erasure canary, Fast Apply and inbound-email export provenance, locator tests, raw-IP canary and A9 counter isolation, never-rejects proptest) | Full (existing E2E suite) |
| ATS-021 S3 | Interview statements and cross-stage profile consistency: exact field mismatches against the scoring parse, no score, consent-bound evidence | `cargo test -p ats-core -p ats-api -p ats-workers` (consistency proptest, exact-match precedence, staff-session attribution, mismatch codes, Fast Apply and inbound-email export provenance and audit suppression, key-correction fallback and held or failed collection visibility on staff review and audit pages, same-grant parse replacement, statement-change invalidation and retry, replacement-grant visibility, consent and erasure purge, panel permissions, never-rejects proptest) | Full (existing E2E suite) |
| ATS-021 S4 | Opt-in identity verification: the verifier trait, providers per Country Pack, the `identity_verification` consent, the portal start and decline, the single-use callback, the test provider, no signal for a decline | `cargo test -p ats-core -p ats-api -p ats-workers` (no-email availability, bound-start-only grant and erasable receipt checks, replacement and purpose-wide withdrawal across attempts, legal-hold scheduling, refusal of new invitations without side effects, due erasure, stale portal proof, authenticated callback reference, replay and consent or erasure races, result and audit-link purge, scoped optional application and side-effect-free denial, Mailpit pending cancellation, rollback and authorized handoff, outcomes, never-rejects proptest) | Full (existing E2E suite) |
| ATS-021 S5 | Integrity Signals panel in the candidate drawer: evidence drill-down with duplicate-phone and PDF-peer visibility, Mark reviewed, Dismiss with note, and the persisted review record | `frontend/e2e/integrity-signals.spec.ts` (template reuse threshold projection) | Full (UI) |
| ATS-021 S6 | Interview statements form, consistency evidence, identity verification availability and request, and the portal verification page | `frontend/e2e/integrity-consistency-and-verification.spec.ts` (bound verification start, scheduled-erasure unavailability with ordinary portal access) | Full (UI) |

## 11. Decisions

### 11.1 Board questions

None. Every acceptance criterion of the epic is in a slice. For the Board's information, reported on the epic issue:

- The real identity verification adapters named in the epic's Enterprise license scope (ID.me, CLEAR, Gov.br, Serpro, eIDAS) are not in its deliverables or gate, which name the adapter trait. They are Phase 2 (§12). Until one is built, verification is available only with the test provider, which production refuses.
- "Stated in interviews" means statements that a person records, during or after an interview. The AI interviewer (ATS-010) can later feed the same table.
- The network country signal is informational, and the panel warns that national origin is never a hiring criterion.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The signal store: the canonical fingerprint encoding, the partial unique index, the `integrity.collect` job (one per candidate and collector, its lock, its deduplication while queued), the enqueue points on other epics' write paths, including the S3 key correction trigger, the neighbour rule, phone match re-collection, erasable source and peer provenance, live source and audience eligibility, comparison freshness, and the lock order with the candidate row. | A versioned canonical JSON encoding hashed with SHA-256; the job locks the candidate `FOR UPDATE` first; Underway's job key deduplicates `(candidate, collector)` while queued; every enqueue is `enqueue_using` on the writer's transaction. | S1, S2, S3, S4 |
| A2 | The immutable review record: `integrity_signal_reviews` as an append-only table under ADR 0004 §3, the erasable note with a salted digest, duplicate-phone visibility and erasure across candidates, the result-neutral immutable audit shape and erasable audit linkage shared by every signal kind, the shared audit endpoint projection for integrity, statement and verification activity, including protected consent and link events (§7.1), and the B2 canary coverage. | The `talvoro_append_only()` triggers and revoked privileges; `note_digest = SHA-256(salt ‖ note)` with a 32-byte salt deleted with the note at subject or secondary evidence erasure, so the digest no longer identifies any text. Resolve the immutable opaque reference through the scoped signal row and enforce visibility before projection (§5.2, §6.1). Reuse the endpoint's existing `privacy.read` gate and apply the additional scoped staff-session rule before query filters or pagination (§7.1). | S1, S2, S3, S4 |
| A3 | The isolation guarantee: the source test's forbidden references, both directions, the shared never-rejects proptest harness that S2 to S4 extend, and the server-side blind visibility boundary for integrity reads, writes, audit pages and exports (§7.1). | The scorecard source test's method (ADR 0008 §4), with a reviewed allowlist of the files that may name integrity tables; the harness as a test-support module in `ats-core` with a fixture registry per collector. | S1, S2, S3, S4 |
| A4 | Reference data: the disposable domain list's source, license, and update procedure, and a versioned, redistributable source of phone line-type data that supports VoIP. | A CC0 public list vendored with its version. ADR 0010 §2 normalizes phone shape and supplies no line-type metadata. A4 chooses deterministic classification data for normalized phone numbers. Unknown line types produce no VoIP signal. | S1, S2 |
| A5 | PDF metadata extraction: reading the information dictionary, the XMP stream, and the trailer `/ID` inside resume parsing A1's child process and limits. | `lopdf` and `quick-xml` from resume parsing A1, no new dependency; the same process, limits, and failure codes. | S2 |
| A6 | IP geolocation: the MaxMind DB reader crate and its license, the configuration, the client IP under ADR 0003's trusted proxy rule, and proof that raw IPs are never persisted and Fast Apply A9 alone owns its keyed abuse counters. | `maxminddb` (ISC) reading `IP_GEO_DATABASE_PATH` at startup; resolution before the intake transaction; the canary test of S2. | S2 |
| A7 | Identity verification: the trait's shape, the callback's security (a 32-byte state stored as a digest, single use, the expiry, the provider in the path, no open redirect, guarded start and decline, mailbox revision binding and cancellation, read-only system discovery for callback and expiry, organization and unit checks in tenant transactions, provider authentication and reference binding, exact-grant and liveness checks at commit, atomic provider-reference cleanup, and atomic purge of result-bearing signals, notes and their link to immutable decisions and audit records, and scoped staff-only projection of verification activity, including protected consent and link events, through the shared audit endpoint), the registry in `Extensions` and the Enterprise boundary, the test provider's gating, and the sole bound start grant path, the scoped erasable receipt association using existing ledger fields, replacement-grant retirement and purpose-wide withdrawal across attempts, including automatic withdrawal when erasure is scheduled under a legal hold and refusal of new invitations while it is scheduled, transactional cancellation and candidate-locked authorization of verification mail with single-use handoff, the optional application scope and composite storage constraint, and the new consent purpose and portal link kind under ADR 0004. | As §6.6 and §7.6; Enterprise adapters register by provider ID through `Extensions`; the test provider exists in both editions and is refused at startup in production. | S4 |

This spec is security-sensitive: it adds an append-only record, a new consent purpose, a public callback, an IP address path, and the guarantee against automated rejection. Its pull request gets the one adversarial pass before any code.

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | Signals inform, humans decide: no signal, review, or verification outcome changes an application, a score, a rank, or an automation, and none is readable by an API key. |
| P2 | A signal is a fact with its evidence, never a score. Consistency logs each exact field mismatch with both values. |
| P3 | Every signal waits for a person: "Mark reviewed" or "Dismiss with note". A dismissal needs its reason. The decision is final and kept in an append-only record. |
| P4 | Identity verification is opt-in for the candidate. Declining, letting it expire, or a failure produces no signal and is shown neutrally. |
| P5 | The candidate's export includes eligible signals, decisions, and notes under §7.8. Omit reviewer identity, protected intake evidence, and third-party match data. |
| P6 | Data that anyone could plant under a person's email (an unconfirmed Fast Apply submission or its document) never produces a signal. |
| P7 | Integrity retains the resolved country. Fast Apply A9 owns its keyed abuse counters. Neither stores the raw IP. |
| P8 | Consistency reads the parsed resume only while the candidate's `ai_scoring` consent is active, and its evidence is purged with that consent. |
| P9 | Interviewers can record their own statements. A pending scorecard locks a staff panelist out of the candidate's integrity data, including exports and shared audit pages, until their final pending scorecard for the candidate is resolved (§7.1). |
| P10 | Reference lists are committed, versioned, and sourced. A list change re-evaluates signals through their fingerprints, never silently. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `applications`, the application response, `pipeline_stages` with the `rejected` category, the move functions and their lock order | ATS-004 S1 | S1 to S4 |
| The application scope and access check and the application registry erasure path | ATS-004 S1 | S4 |
| Stage-entry automations and `stage_automation_runs` (asserted untouched) | ATS-004 S2 | the never-rejects proptest once merged |
| Panel membership and submission status, the status-only repository, `StaffPrincipal`, and the staff export audience (ADR 0008 §4) | ATS-004 S3 | S1, S3 |
| The application drawer | ATS-004 S4 | S5 |
| The scorecard drawer | ATS-004 S5 | S6 |
| Optional email, `anonymized_at`, exact identity-key lookup, normalized E.164 keys, one live holder per unit, per-key visibility, and guarded key corrections and proof binding to the current email (ADR 0010 §1–4, §6, §8) | ATS-002 I1 | S1 to S6 |
| Confirmed submissions' normalized secondary phone, duplicate-hint visibility and confirmation (career site spec §5.7, §7.6) | ATS-005 S2 | S1, S5 |
| Fast Apply intake, confirmation and A9 counters, `application_submissions`, `candidate_documents` and the document list | ATS-005 S2 | S2 |
| Fast Apply §5.7 source provenance, current proof-key digests in the registry export, and count-only partial export | ATS-005 S2 | S1, S2, S3 |
| Eligible documents (§5.1a), the extraction child process (its A1), `resume_parses` and the scoring parse with its stored grant (§4), the profile purge hook (S1 criterion 8, §7.11) | ATS-006 S1 | S2, S3 |
| Accepted inbound email document provenance (§4 and §5.1a): the stored sender proof digest, its equality check against the current email proof digest under the candidate lock, the scoring lookup that excludes documents from a previous address and falls back to the newest eligible document, and the previous-address export eligibility predicate used for live staff PDF evidence and both exports | ATS-006 S2 | S2, S3 |
| `application_fit_evaluations` (asserted untouched) | ATS-006 S3 | the never-rejects proptest once merged |
| The skill name normalization (§6.6 there) | ATS-006 S3 | S3 (until then the parsed profile's own normalized names) |
| The portal pages' layout | ATS-002 S8 | S6 |

Already on `main`: tenancy, `AuthContext`, `TenantTx`, roles, the trusted proxy rule, and the cross-tenant proptest harness (ATS-001); Country Packs; candidates, the consent ledger and its writer, consent purposes and notices, the portal backend and portal links, append-only tables with `talvoro_append_only()`, `audit_logs` and `GET /v1/audit-logs`, export, erasure scheduling with automatic withdrawal under a legal hold, and the candidate data registry (ATS-002 S1 to S7); email with the Mailpit harness (ATS-000 S6); the Underway worker; ADR 0008 (lock order, the source test method).

## 12. Phase 2

Beyond the epic's acceptance criteria; no ticket in this epic.

- **Regional identity verification adapters (EE):** ID.me and CLEAR (US), Gov.br and Serpro (BR), and eIDAS wallets and nodes (EU), each behind the trait of §6.6.
- Statements extracted from AI interview transcripts (ATS-010) as a second statement source.
- Metadata signals for DOCX (core properties) and images (EXIF).
- A unit-wide queue of pending signals, filters on the board, and signal analytics.
- Organization-specific lists (extra disposable domains, trusted generators).
- Anonymizing networks (VPN, Tor, hosting ranges) as a signal.
- A re-review or appeal of a decision.
- Bulk spam clustering (ATS-016) shown in the same panel.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Application integrity" section.

- **Integrity signal**: a deterministic fact about a candidate or an application that may point to fraud, stored with its evidence for a person to review; never a score and never a decision.
- **Signal collector**: a pure, versioned function that computes one family of integrity signals from its inputs and committed reference lists.
- **Signal fingerprint**: the hash of a signal's kind, subject, evidence, and collector version; required and unique per candidate among current signals. Evidence purge clears it.
- **Superseded signal**: a signal whose evidence no longer holds, kept and still awaiting review when it was never reviewed.
- **Integrity review**: a person's final "Mark reviewed" or "Dismiss with note" on one signal, kept in an append-only record.
- **Interview statement**: a fact about a past position or a skill that a candidate stated in an interview, as a person recorded it.
- **Profile consistency check**: the comparison of interview statements with the application's parsed resume, field by field, logging each exact mismatch.
- **Network country**: the country inferred from the network used for a Fast Apply submission.
- **Identity verifier**: the pluggable adapter of a regional identity verification provider, chosen per Country Pack and used only when the candidate opts in.
- **Zero auto-rejection**: the guarantee, proven by a source test and a property test, that no integrity signal, review, or verification ever changes an application's stage.
