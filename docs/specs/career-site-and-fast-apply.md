# Career Site Builder, Fast Apply, Job Feeds, and Candidate Deduplication

- **Status:** Draft (revision 9: the portal export re-checks its session under the export's candidate lock and answers `401` with nothing written when the session is gone or was issued to another address (§5.7, §7.6); the staff export applies the same current-address rule as the portal export (§5.7); the first confirmation's audit row records the credited `source` and `referral_link_id` (§7.6, §7.7); the export test asserts the exact answer shape (S2 criterion 15). Revision 8: the portal export includes a submission, and the signed URL of its document, only when the submission was made under the candidate's current address, read under the candidate lock (§5.5, §5.7); `identity_mismatch` reaches only a viewer who sees the candidate unmasked (§5.7, §7.6); the export of a submission holds each question and the answer given, never which answer was disqualifying or a knockout flag (§5.7); a public application's source and referral attribution come from its first confirmed submission, so the referral count follows confirmed submissions only (§5.6, §5.7, §7.7, §7.10). Revision 7: a candidate's name, phone, and country set by a public submission are provisional until its first confirmed submission sets them, and staff values win (§5.4, §7.8); portal links, sessions, and submissions carry the digest of the address they were issued or made under, so a correction of the candidate's email ends them, and a confirmation is checked under the candidate lock (§5.9, §7.6); duplicate hints reach only a viewer who sees the candidate unmasked, and the export names no other candidate (§5.7, §7.6); the form carries a keyed `form_revision` of its questions, and a submission against a changed question set gets `409 form-changed` (§7.6); a confirmed submission to an application created by staff changes nothing at application level (§5.6, §7.6). Revision 6: a confirmation that comes after its application left the first stage marks the application `confirmed_after_move`, shown on the card and in the drawer, recorded on the `application.submission_confirmed` audit row, and announced to open boards, so the owner's confirmed application is never left unnoticed in a stage that a forged submission put it in (§5.6, §7.6); S2 serves `unconfirmed` and `confirmed_after_move` on the pipeline card, the application response, and the candidate's application list, whose shape the merged pipeline spec §7.3 already defines (§11.4). Revision 5: "held" and "unconfirmed" apply to an application of the public intake only; an application created by staff, including an added talent rediscovery suggestion, is never held (§7.6); the per-email intake limits count every stored submission, a resubmission of a resume the candidate already has included (§7.6); a document of an unconfirmed submission is marked `confirmed: false` for staff and in the export, and no parsing, OCR, or AI read takes it (§5.5, §7.9); `file_name` loses Unicode format characters as well as control characters (§5.5). Revision 4: a confirmation link no longer confirms by itself: each submission has a reference shown on the `202` page and in its email, and the person confirms a submission explicitly after seeing its content (§7.6); a staff move of an unconfirmed application sends no candidate email (§7.6, pipeline spec §7.4); referral counts include confirmed applications only (§7.10); every intake email goes to the normalized address that the match uses (§7.8); aligned to ADR 0008 as frozen at `062834248faf4fe0d7503b34f4a88c04f896b6b0`. Revision 3: the Board decided Q1, option A, email only (§11.1); the CTO's review of revision 2 bound each confirmation link to its own submission, held a public application's first-stage automations until it is confirmed, and made dropped submissions visible to the person and to staff. Revision 2 amended identity resolution, consent from the form, the per-submission intake records, activity and retention, orphan objects, the logo URL, and the intake limits). Slices S1 to S5 are ready to file once this spec is merged. S1 builds on ATS-003 S3 and S4 (public job reads and the fake provider's marker fixtures, not yet on `main`); S2 builds on ATS-004 S1 (the `applications` table) and ATS-002 S7 (the erasure outbox), neither on `main` yet (§11.4). Every backend slice builds on the architecture decisions A1 to A10 (§11.2), which the CTO answers in an ADR before that slice's own code starts.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement (§8). The Enterprise items of the epic's license scope (custom white-label domains, multi-locale sync) are not acceptance criteria of the epic and move to Phase 2 (§12), as the Board already decided for custom domains in ATS-001 (Q4). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-005. Depends on ATS-004 (`docs/specs/pipeline-and-scorecards.md`), ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004), ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003), and ATS-000 (`docs/specs/shared-core-infrastructure.md`).

## 1. Why

A job that is approved and open still has to be found and applied to. Most companies have a career site that a web agency built once and nobody can change, or none at all, and an application form that asks for an account, a password, and the same work history the resume already holds. Candidates on a phone give up. Recruiters then find the same person three times in their database, once per job, with three different resumes.

Talvoro gives every business unit, including each client of an RPO agency, a career site it describes in plain language ("a warm, modern page for a Lisbon fintech, with our benefits and an FAQ") and refines the same way ("Move open roles right below the hero"). The AI never writes HTML or JavaScript: it writes a typed document of known blocks, which the server validates and Talvoro's own components render, so a prompt cannot inject a script or break the layout. A person previews it on desktop and mobile, publishes it with an explicit click, and can return to any earlier version in one click.

Every open job is published to search engines (Google for Jobs structured data) and to job boards (an XML feed), and applying takes less than a minute: a name, a contact, a resume (a PDF, a Word file, or a photo taken with the phone), the job's knockout questions, and the consent choices of the candidate's Country Pack. Behind the form, Talvoro recognizes a returning candidate by email and adds the new application to the existing record, so the team sees one person with every application and every resume. A candidate with the same tax ID or phone but another email is shown to staff as a possible duplicate instead, because a public form cannot prove who owns a tax ID or a phone number.

This epic delivers:

- the **career site builder**: block documents generated and refined by the LLM gateway, validated theme tokens with an automatic contrast fix, revisions, publish, and rollback;
- the **public career site** at `/careers/{organization_slug}/{career_site_slug}`, with an open roles board wired to the unit's open jobs;
- **Fast Apply**: a public application form and endpoint that stores the resume, records the knockout answers and the consent choices, and creates the application in the job's pipeline;
- **identity resolution**: `upsert_candidate_identity`, which attaches an application to the unit's candidate with the same email and flags candidates with the same tax ID or phone as possible duplicates, without losing a prior resume;
- **job distribution**: `JobPosting` JSON-LD on every public job page, an XML job feed, and source attribution;
- **referral links** for employees.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Career site revisions (CE).** `career_site_revisions` per business unit with `draft`, `published`, and `archived` revisions, the prompt history, and the block document; one published revision per unit.
2. **Block document (CE).** A strict, typed JSON document of eight block types (`hero`, `stats_strip`, `culture_values`, `benefits_grid`, `team_testimonials`, `open_roles_board`, `faq_accordion`, `cta_banner`) and theme tokens (`theme_mode`, `brand_primary_color`, `font_pair`, `logo_url`), with no HTML, script, or URL field outside the vetted ones, validated on every write.
3. **Contrast resolver (CE).** A pure function that turns any brand color into colors that meet WCAG AA (at least 4.5:1) against the site's surfaces.
4. **AI generation and refinement (CE).** The LLM gateway (BYOK, ATS-000 and ATS-001 S9) writes the next block document from a person's prompt and the current revision; the server validates it and stores it as a new draft revision.
5. **Publish and rollback (CE).** An explicit publish by a person; publishing an earlier revision is the one-click rollback.
6. **Public career site and open roles board (CE).** The published revision at a public address, and the unit's open jobs with country and department filters.
7. **Fast Apply (CE).** The public application form contract and the application endpoint: name, email, optional phone, a resume (PDF, DOCX, JPEG, or PNG, checked by magic bytes), knockout answers, the Country Pack consent bar (its choices granted when the person confirms the submission), and an optional tax ID where the pack offers it.
8. **Identity resolution (CE).** `upsert_candidate_identity` with the epic's three normalized keys (tax ID, email, E.164 phone): an email match attaches the application to the existing candidate; a tax ID or phone match with another email is recorded as a duplicate hint for staff (P10, §11.1 Q1). Prior resumes are kept as candidate documents, each with the submission that sent it.
9. **Job distribution (CE).** `JobPosting` JSON-LD on public job pages and `GET /v1/public/organizations/{organization_slug}/feeds/jobs.xml`, the source of each application (`career_site`, `job_board`, `referral`).
10. **Referral links (CE).** A personal link per employee and job (`?ref=…`) that attributes the application to the referrer.
11. **Frontend (CE).** The split-screen builder with chat, live desktop and mobile preview, theme controls, publish, and revision history; the public career site; the themed public job page with JSON-LD; the apply form; the department field in the job editor; the intake details in the application drawer; the referral links page. In `en-US` and `pt-BR`, Light and Dark for the app pages (the public site uses its own `theme_mode`, §5.3).

## 3. Out of scope

- **Resume parsing, OCR of photo resumes, and any AI reading of an application (ATS-006+018+019).** This epic stores the file and never sends candidate data to an LLM. The career site builder sends only staff prompts and the site's own content (§7.4).
- **Rejecting or ranking on knockout answers.** A disqualifying answer flags the application for a person; it never moves, hides, or rejects it (decision P5; positioning: integrity signals never auto-reject).
- **Pushing jobs to job board APIs.** Job boards pull the XML feed; posting through a board's own API, with accounts and credentials, is Phase 2 (§12).
- **Merging or splitting candidates by hand, and deduplication across business units.** Each unit may be a different controller (consent and privacy spec §5.1), so identity resolution works inside one unit only.
- **Candidate accounts, saved applications, and application status pages.** The candidate gets a confirmation email and the existing privacy portal.
- **Free HTML, custom CSS, custom scripts, analytics tags, and uploaded fonts on the career site.**
- **The Enterprise items of the epic's license scope:** custom white-label domains per business unit and automatic multi-locale sync per Country Pack (§12).
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, the job requisitions spec, and the pipeline spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext`, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `CareerSiteRevisionId`, `CandidateDocumentId`, `ApplicationSubmissionId`, and `ReferralLinkId` are distinct newtypes over UUID.
- **Business-unit-owned.** Career site revisions, candidate documents, and referral links belong to one business unit and live under `/v1/business-units/{business_unit_id}/…` (`…` below). Repository functions take `(&mut TenantTx, BusinessUnitId, …)` and filter on both columns (REL-01).
- **Public routes.** Every route under `/v1/public/` takes no `AuthContext`, joins the allowlist and its route coverage test, and calls one `ats-core` function per operation that resolves the organization slug through a named system-scope lookup returning the ID only (ADR 0005 §2). Reads run in the read-only public transaction of ADR 0005 §2. The one public write of this epic, the application intake, runs in its own narrow transaction type (A1). Every unknown slug, unknown site, unpublished site, job that is not `open`, and another organization's ID gets the same `404 not-found` body. Responses carry `Cache-Control: no-store`, except the feed (§7.7).
- **Staff free text** (prompts, block texts) and **candidate PII** (consent and privacy spec §4, which includes every resume file and its file name) never appear in logs, metric labels, Problem Details, `audit_logs` details, job payloads, or object keys.
- **JSON columns** (`career_site_schema_json`, `prompt_history_json`, `knockout_answers`, `submitted_contact`, `duplicate_hints`, `pending_consents`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Candidate-facing texts** (the application confirmation email) live with the portal emails in `crates/ats-core/src/country_packs/<id>/emails/`, in `en-US` and `pt-BR` (`CLAUDE.md` §1).
- **Hiring events are candidate activity** (pipeline spec §4), with one exception: a public application proves nothing about who sent it, so it moves an existing candidate's `last_activity_at` and `retention_until` only when its submission is confirmed by the person (§7.6). Until then it is treated like a portal action, which never moves them (consent spec §5.1). A staff move of the application counts as usual. A candidate that the application creates gets `last_activity_at` at creation, as every candidate does.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `tax-id-held` | 409 | A staff write of a tax ID that another non-anonymized candidate of the unit holds with `source = 'staff'` (§5.4). The body names that candidate's ID only. |
| `career-site-conflict` | 409 | A publish names an `expected_published_revision_id` that is no longer the published one (another person published first); a slug change after the first publish; a publish without a slug. `detail` names the rule. |
| `unsupported-file` | 422 | The resume's magic bytes are not PDF, DOCX, JPEG, or PNG, or it is larger than 10 MiB. `detail` names the rule, never the file name. |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `notice-changed` (a consent choice names a notice that is no longer current), `rate-limited`, `csrf-rejected`, `payload-too-large`, `enterprise-feature`, and the AI error mapping of the job requisitions spec §7.7 (`ai-not-configured`, budget and provider errors).

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `career_site_revisions` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id` | uuid | Foreign keys; row-level security. |
| `status` | text | `draft`, `published`, or `archived`. At most one `published` row per unit (a partial unique index). |
| `parent_revision_id` | uuid, nullable | The revision this one was made from. Composite foreign key to the same unit's revisions. |
| `language` | text | `en-US` or `pt-BR`: the language of the site's texts. |
| `career_site_schema_json` | jsonb | The block document (§6). Never changes after insert. |
| `prompt_history_json` | jsonb | `[ { kind: "generate" \| "refine", prompt, author_user_id, at } ]`: the parent's history plus this revision's prompt, at most the last 50 entries. Empty for a revision saved by hand from an empty base. Never changes after insert. |
| `created_by` | uuid | The user who made it. Composite foreign key to `users`. |
| `created_at` | timestamptz | |
| `published_at` | timestamptz, nullable | The last time this revision became `published`. Null exactly while it has never been published (`draft`). |

- **Immutable content.** Every generation, refinement, and manual save inserts a new `draft` revision. Only `status` and `published_at` ever change, and only through the publish function (§7.5).
- **Status rule.** `draft` is a revision that has never been published; `published` is the live one; `archived` is a revision that was published and was replaced. Publishing any revision, `draft` or `archived`, makes it `published` and the previous `published` one `archived`, in one transaction.

### 5.2 Business unit and job additions (CE, S1)

- `business_units.career_site_slug` (text, nullable): `[a-z0-9-]`, 3 to 63 characters, not starting or ending with `-`, not `jobs`, unique per organization. Set by `PATCH …/career-site` (§7.3); required before the first publish; fixed after it (`409 career-site-conflict`).
- `jobs.department` (text, nullable): 1 to 80 characters after trimming. A content field of the job (job requisitions spec §5.1): editable only while the job is `draft`, read by the guardrail like the title, and shown on public job pages and in the open roles board filter.

### 5.3 Block document (CE, S1)

Stored in `career_site_schema_json`; the full contract is §6.

### 5.4 `candidates` additions (CE, S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `tax_id_kind` | text, nullable | A person tax ID kind of the Country Packs (for example `cpf`, `ssn`). Set together with `tax_id_digest`. |
| `tax_id_digest` | bytea, nullable | A keyed digest of the normalized tax ID (A3). The tax ID itself is never stored. Unique per unit among non-anonymized candidates. Null after anonymization. |
| `tax_id_source` | text, nullable | `staff` or `application` (unproven: given on a public form). Set together with `tax_id_digest`. |
| `provisional_fields` | text[] | `NOT NULL DEFAULT '{}'`. The profile fields of a candidate that a public submission created and that nobody has proven yet, among `full_name`, `phone`, and `country_code` (§7.8). Empty for a candidate created by staff. |

- **A profile a public submission created is provisional.** The intake that creates a candidate sets `provisional_fields` to the fields it filled from the submission. Somebody who applies first under a person's address therefore sets that person's name, phone, and country only until the address is proven:
  - **The first confirmed submission sets them.** The first confirmation of any submission of the candidate (§7.6, Confirming step 4) sets each field still listed from that submission's own `submitted_contact` (a field that submission left empty becomes null), then empties `provisional_fields`. Later submissions never change them (§7.8).
  - **Staff values win.** A staff `POST` or `PATCH …/candidates` that sets a field removes it from `provisional_fields` (the field is staff-set), so a confirmation never overwrites what staff entered.
  - The candidate response gains `provisional_fields`, so staff see which values are unproven.

- `created_by` also accepts `{ kind: "candidate", id }`, the candidate's own ID, for a candidate created by a public application (the `CHECK` changes).
- Staff set the tax ID with `POST` and `PATCH …/candidates` (`tax_id: { country_code, value }`, validated by the Country Pack's person tax ID rule; `422 tax_id.*` otherwise). The candidate response gains `tax_id: { kind, on_file: true, source } | null`, never the value or the digest.
- **A staff-set tax ID has priority.** In a staff `POST` or `PATCH` whose tax ID another non-anonymized candidate of the unit holds:
  - when the holder's tax ID came from a public application (`source = 'application'`, unproven), the same transaction clears it from the holder (`candidate.tax_id_cleared` in `audit_logs`, IDs only) and sets it on the target with `source = 'staff'`; the response is the usual `200` or `201`;
  - when the holder's tax ID was set by staff (`source = 'staff'`), the write gets `409 tax-id-held` with the holder's ID (staff read it with `candidates.read`), never the value, and changes nothing.

  Staff can also clear any tax ID with `PATCH …/candidates/{candidate_id}` `{ tax_id: null }` (`candidates.manage`, `candidate.tax_id_cleared`).
- **A public application stores a tax ID only after confirmation.** The submission keeps the digest (§5.7). Confirming a submission that created its candidate sets the candidate's tax ID (`source = 'application'`) when the candidate has none and no other non-anonymized candidate of the unit holds the digest; otherwise nothing is stored, and the submission's duplicate hint names the holder (§7.8). An unconfirmed submission never stores a tax ID on any candidate, so a throwaway address never takes a person's tax ID.
- The candidate data provider of ATS-002 S2 erases the three tax ID columns and empties `provisional_fields`.

### 5.5 `candidate_documents` (CE, S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Composite foreign key to `candidates`; row-level security. |
| `application_id` | uuid, nullable | The application it came with. Composite foreign key to `applications`. |
| `kind` | text | `resume`. |
| `object_key` | text | The `ObjectStore` key. No PII (A5). |
| `content_kind` | text | `pdf`, `docx`, `jpeg`, or `png`, from the magic bytes. |
| `size_bytes` | bigint | |
| `sha256` | text | |
| `file_name` | text, nullable | The name the candidate's browser sent, at most 255 characters, with control characters (Unicode category Cc) and format characters (category Cf, such as U+202E RIGHT-TO-LEFT OVERRIDE and U+200B ZERO WIDTH SPACE) removed, so a name cannot display as another extension. Candidate PII. Every page shows it as plain text. |
| `created_at` | timestamptz | |

- A candidate keeps every document. A resume whose `sha256` equals one the candidate already has is not stored again: the new application links to the existing object through a new row with the same `object_key` (P7), and the object the intake wrote for this submission is queued in `object_deletions` in the same transaction (§7.6, A5).
- **A document is confirmed when its submission is.** Each row comes from one submission (`application_submissions.document_id` is unique), and the row is **confirmed** exactly when that submission's `confirmed_at` is set. A file that somebody else planted under a person's address therefore never looks like the person's own document: the document list (§7.9), the candidate page (S5), and the export mark it `confirmed: false`.
- **No processing of an unconfirmed document.** No parsing, OCR, or AI operation reads a document that is not confirmed (ATS-006 depends on this). `ats-core` has one function that lists the documents of a candidate for processing, `candidate_documents::for_processing`, and it returns confirmed rows only; staff download (§7.9) is the only other read of the object, and it shows the confirmation state.
- A provider of the candidate data registry (ATS-002 S7) claims the table: export lists each document with a one-hour signed URL in `files`, its `confirmed` state, and its submission's `submission_confirmed_at`, under the old-mailbox rule of §5.7 for every export, portal and staff (a document whose submission is left out is left out with its URL); erasure deletes the rows and queues each distinct `object_key` in the `object_deletions` outbox.

### 5.6 `applications` additions (CE, S2 and S3)

ATS-004 S1 creates `applications` with `source = 'staff'`. This epic adds:

| Column | Type | Rules |
| :--- | :--- | :--- |
| `source` | text | Now `staff`, `career_site`, `job_board`, or `referral`. |
| `source_detail` | text, nullable | For `job_board`, the `utm_source` value of the job page URL when it matches `[a-z0-9_-]{1,40}`; null otherwise. |
| `knockout_flagged` | boolean | For an application of the public intake (below), true when any **confirmed** submission of the application had a disqualifying answer (§7.6). Default false. Set only by confirming a submission, never by an unconfirmed one. Always false for an application created by staff, whose submissions carry their own flags. |
| `confirmed_at` | timestamptz, nullable | For an application of the public intake, when its first submission was confirmed. Null while every submission is unconfirmed: staff see the application as **unconfirmed** (§7.6). Always null for an application created by staff, which needs no confirmation and is never unconfirmed or held (§7.6), even after a submission to it is confirmed. |
| `confirmed_after_move` | boolean | `NOT NULL DEFAULT false`. Set true, in the same transaction, by the confirmation that sets `confirmed_at` (§7.6) when the application has already left its first stage (its creation transition is no longer its latest transition). Never cleared. Always false for an application created by staff. |
| `referral_link_id` | uuid, nullable | S3. Composite foreign key to `referral_links`. Set exactly when `source = 'referral'`. |

**Attribution of an application of the public intake comes from its first confirmed submission.** Each submission records its own attribution (§5.7: `source`, `source_detail`, `referral_link_id`). The intake creates the application with the attribution of the submission that created it, and the confirmation that sets the application's `confirmed_at` (§7.6, Confirming step 3) sets the application's `source`, `source_detail`, and `referral_link_id` from the submission it confirms, in the same transaction. After that they never change. So a submission nobody confirms, made under a person's address with somebody's referral code, never attributes the person's application to that referrer (§7.10). An application created by staff keeps its own `source` (`staff` or `talent_rediscovery`) whatever submission is confirmed against it.

`created_by` and the creating `stage_transitions.moved_by` are `{ kind: "candidate", id }` for a public application (the pipeline spec's `CHECK` gains the kind).

**Only an application of the public intake** has these application-level confirmation fields. An application of the public intake is one that the public intake of §7.6 created: its `source` is `career_site`, `job_board`, or `referral`, it was created with dispatch `Hold` (pipeline spec §7.3), and its `automations_held` was true at creation. On every other application (created by staff, `source` `staff` or `talent_rediscovery`) a confirmation never sets `knockout_flagged`, `confirmed_at`, or `confirmed_after_move` and releases nothing, even when a public submission was added to it later (§7.6): they stay `false`, null, and `false`.

What each public submission sent (the contact, the answers, the notice, the identity checks) is in `application_submissions` (§5.7), one row per submission. A document that a later submission adds to an existing application is therefore attributed to the submission that sent it, never to the first one.

### 5.7 `application_submissions` (CE, S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `candidate_id`, `application_id` | uuid | Composite foreign keys to `candidates` and `applications`; row-level security. |
| `document_id` | uuid | The resume this submission sent. Composite foreign key to `candidate_documents`; unique. |
| `kind` | text | `initial` (it created the application) or `resubmission`. |
| `reference` | text | The submission reference (§7.6): 8 characters of the Crockford base-32 alphabet from the operating system's CSPRNG, shown as `XXXX-XXXX`. Not unique, not a secret, and never a lookup key: it only lets the person recognize their own submission. |
| `knockout_answers` | jsonb | `[ { question_id, question, answer: "yes" \| "no", disqualifying } ]`: the job's questions as shown, the answers, and whether each answer was the disqualifying one. |
| `knockout_flagged` | boolean | True when at least one answer was disqualifying. |
| `privacy_notice` | jsonb | `{ pack, version, locale, sha256 }` of the privacy notice the form showed. |
| `submitted_contact` | jsonb, nullable | `{ full_name, email, phone, country_code }` as the form sent them (normalized; `country_code` as in §7.8). Candidate PII, erased by the provider. |
| `email_sha256` | text | SHA-256 of the candidate's `email` read under the candidate lock at intake: the address this submission was made under (§7.6, **Proof of the mailbox**). Null after erasure. |
| `form_revision` | text | The `form_revision` of the job's question set that the submission was validated against (§7.6). |
| `source`, `source_detail` | text, text nullable | The submission's own attribution (§7.7): `career_site`, `job_board`, or `referral`, and the `utm_source` for `job_board`. |
| `referral_link_id` | uuid, nullable | S3. Composite foreign key to `referral_links`. Set exactly when this submission's `source = 'referral'`. |
| `tax_id_kind`, `tax_id_digest` | text, bytea, nullable | The tax ID the form sent, as kind and keyed digest (A3), never the value. Stored on the candidate only at confirmation, under the rules of §5.4. Null after erasure. |
| `identity_mismatch` | text[] | The submitted fields that differ from the candidate's stored values: `full_name`, `phone`, `tax_id` (§7.8). Empty when the submission created the candidate. Returned only to a viewer who sees the candidate unmasked (§7.6, **Intake details for staff**). |
| `duplicate_hints` | jsonb | `[ { candidate_id, keys: ["tax_id" \| "phone"] } ]`: the other non-anonymized candidates of the unit that share the submitted tax ID or phone (§7.8). Empty when none. IDs only. |
| `pending_consents` | jsonb | `[ { purpose, notice_pack_id, notice_version, notice_sha256, locale } ]`: the purposes ticked on the form and not yet granted. Emptied when the submission is confirmed. |
| `confirmed_at` | timestamptz, nullable | When the person explicitly confirmed this submission in a portal session (§7.6). |
| `created_at` | timestamptz | |

- **At most 5 confirmed submissions per application.** Only confirmed submissions count, so forged submissions that nobody confirms never fill an application. Once an application has 5 confirmed submissions, a further submission to it is dropped (`cap`, §7.6). Unconfirmed submissions are bounded by the intake limits of §7.6.
- **Pending choices are never granted after 48 hours.** A submission can be confirmed only while it is at most 48 hours old; after that its pending choices are never granted, and the portal offers its purposes like any other purpose (unticked).
- A provider of the candidate data registry (ATS-002 S7) claims the table: export lists each submission with its own values (reference, job, times, submitted contact, answers, privacy notice, purposes, confirmation state) and **never another candidate's ID or key**: it leaves out `duplicate_hints`, which name other candidates, and the digests `tax_id_digest` and `email_sha256`; erasure deletes the candidate's rows.
  - **Every export and the old mailbox.** The registry's export already reads the candidate under its lock (consent spec §7.6); S2 passes the digest of the locked candidate's current `email` to each provider's `export`. In the portal export and the staff export alike, this provider lists a submission, and the provider of §5.5 its document and the signed URL of that document, only when the submission's `email_sha256` equals that digest: the same rule as the submission list and the confirmation (§7.6, **Proof of the mailbox**) and as ATS-011. So after staff correct an address, no export carries what was submitted under the old one, confirmed or not, because a staff-initiated export also goes to the candidate. The drawer (§7.6, **Intake details for staff**) still lists every submission for staff, and erasure still deletes every row.
  - **The portal export and its session.** A portal session is authenticated in its own transaction, which commits before the export route opens its own, so a session issued to a mailbox that staff have just corrected away could pass authentication and then be read against the replacement mailbox. So the portal route passes its session's ID to the registry's export, and under the export's candidate lock, before it writes the request or audit row, the export re-reads that session: it must still exist and its `email_sha256` (§5.9) must equal the locked candidate's digest. Otherwise the export answers `401`, the same as an invalid token, with no data, no signed URL, no `privacy_requests` row, and no `export.generated` audit row.
  - **Knockout shape in the export.** Each submission's answers are exported as `[ { question, answer } ]` only: no per-answer `disqualifying`, no submission `knockout_flagged`, and no application `knockout_flagged` (§5.6), in the portal export and the staff export alike, because the export goes to the candidate and the form never shows which answer disqualifies. A duplicate hint on another candidate's submission that names an erased candidate keeps the ID only, and the drawer shows it as anonymized.

### 5.8 `referral_links` (CE, S3)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`; row-level security. |
| `referrer_user_id` | uuid | Composite foreign key to `users`. Unique per (job, referrer). |
| `code` | text | 22 random base-62 characters from the operating system's CSPRNG; unique. |
| `created_at` | timestamptz | |

### 5.9 `portal_links` addition (CE, S2)

- `kind` (text, default `sign_in`): `sign_in` for the portal's own links (consent spec §7.3), `application_confirmation` for the link of the confirmation email (§7.6). Both open a portal session.
- `application_submission_id` (uuid, nullable): composite foreign key to `application_submissions`, set exactly when `kind = 'application_confirmation'` (`CHECK`). Redeeming such a link opens a portal session on that one submission's content; it confirms nothing by itself (§7.6).
- **The mailbox a link and a session prove.** `portal_links` and `portal_sessions` carry `email_sha256`, the SHA-256 of the candidate's `email` the link was issued to (a session copies its link's). Redeeming a link and authenticating a session read the candidate `FOR SHARE` and refuse with the same `401` as an invalid token when the candidate's current `email` has another digest, and the candidate update that changes the email deletes the candidate's open links and sessions in its own transaction. The column, the check, and the deletion are the ATS-002 follow-up `talvoro-gil`; whichever of it and S2 merges second reuses them (§11.4). S2 adds the same check to the submission routes and to the confirmation (§7.6).

### 5.10 `job_intake_drops` (CE, S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`; row-level security. |
| `reason` | text | `limit` (over an intake limit of §7.6) or `cap` (a submission to an application that already has 5 confirmed submissions). Primary key with `job_id`. |
| `dropped_count` | bigint | Incremented by every dropped submission. |
| `last_dropped_at` | timestamptz | |

No PII and no candidate reference: it tells staff that submissions to a job were dropped, never whose (§7.6).

## 6. Block document (CE, S1)

### 6.1 Shape

```text
CareerSiteDocument = {
  version: 1,
  theme: { theme_mode, brand_primary_color, font_pair, logo_url },
  blocks: [ Block ]                      // 2 to 8
}
```

- **Block** is one of the eight types below, each `{ type, id, … }`, where `id` is a UUID the server assigns when it is missing. Each type appears at most once; `hero` and `open_roles_board` appear exactly once. Their order is the page order.
- Every member not listed is rejected, and every list and text has the limits given. Text is plain text: one line unless the table says "paragraphs", where line breaks separate paragraphs.

| `type` | Members (text limits in characters) |
| :--- | :--- |
| `hero` | `headline` (1–120), `subheadline` (0–300), `cta_label` (1–40; scrolls to the open roles board) |
| `stats_strip` | `items`: 2–4 of `{ value` (1–16), `label` (1–60) `}` |
| `culture_values` | `title` (1–80), `items`: 2–6 of `{ title` (1–60), `description` (1–300), `icon` `}` |
| `benefits_grid` | `title` (1–80), `items`: 2–12 of `{ title` (1–60), `description` (1–300), `icon` `}` |
| `team_testimonials` | `title` (1–80), `items`: 1–6 of `{ quote` (1–500, paragraphs), `author_name` (1–80), `author_role` (0–80) `}` |
| `open_roles_board` | `title` (1–80), `filters`: `{ country: bool, department: bool }` |
| `faq_accordion` | `title` (1–80), `items`: 1–12 of `{ question` (1–200), `answer` (1–1,000, paragraphs) `}` |
| `cta_banner` | `headline` (1–120), `button_label` (1–40; scrolls to the open roles board) |

- **`icon`** is one name of a closed set of 24 icons the frontend bundles (the list is in `ats-core` and the frontend's icon map; a test keeps them equal).
- **No link targets.** No block has a URL or an action other than scrolling to the open roles board or opening a job page of the board. A site can therefore never send a visitor elsewhere.

### 6.2 Theme tokens

| Token | Values |
| :--- | :--- |
| `theme_mode` | `light` or `dark`: the site's look for every visitor. |
| `brand_primary_color` | `#RRGGBB`, as the person or the model chose it. |
| `font_pair` | `talvoro` (the app's bundled fonts), `system_sans`, or `system_serif` (serif headings on the system sans body). No font is loaded from outside the app. |
| `logo_url` | Null, or an absolute `https://` URL of at most 2,048 characters, without user information, rendered only as an `<img src>` with `referrerpolicy="no-referrer"`. Set only by a person, in a manual save; generation and refinement copy it from the parent (§7.4). The logo's host sees the IP address of every visitor of the site; the theme control says so, and A10 decides the image sources the content security policy allows. |

The resolved palette (§6.4) is not stored; every response computes it from the tokens.

### 6.3 Validation (`career_site::document::validate`)

One function validates every document, whoever wrote it (the model, a person, or a test), on every write. It enforces §6.1 and §6.2 and, as defence in depth behind a renderer that only ever writes text:

- no text member contains `<` or `>`, a control character other than a line break where paragraphs are allowed, or, after removing whitespace and control characters and lowercasing, the sequences `javascript:`, `vbscript:`, `data:`, or `on<letters>=`;
- `logo_url` parses as a URL whose scheme is exactly `https`, and its serialization contains none of the forbidden sequences above.

A failure returns every violation as `validation-failed` with a JSON pointer and a code (`career_site.<rule>`), as other validations do.

**Proptest (S1):** for arbitrary documents and arbitrary insertions of `<script`, `</script>`, `onerror=`, `OnLoad =`, `javascript:` (in any case, with inserted whitespace, tabs, newlines, and NUL characters), `vbscript:`, and `data:` into any text member or `logo_url`, the validator refuses the document; for arbitrary documents built only from allowed characters within the limits, it accepts them, and serializing and parsing an accepted document returns an equal document.

### 6.4 Contrast resolver (`career_site::theme::resolve`)

`resolve(brand_primary_color, theme_mode) -> ResolvedPalette { primary, on_primary, adjusted }` is pure.

- **Surfaces.** Each `theme_mode` has a fixed surface color and body text color, defined once in `ats-core` and served to the frontend; the body text meets at least 7:1 on its surface.
- **Rule.** `primary` is the brand color when its WCAG 2.x contrast ratio against the surface is at least 4.5:1; otherwise it is the closest color of the same hue (lightness changed in steps of 1% in OKLCH, darker on `light`, lighter on `dark`) that reaches 4.5:1. `on_primary` is the surface color, so a button label on `primary` has the same ratio. `adjusted` says whether `primary` differs from the input.
- **Ratios** use the exact sRGB relative luminance of WCAG 2.x, computed in `f64` and compared without rounding up.

**Proptest (S1):** for every brand color (arbitrary 24-bit values plus every value whose channels are in `{0, 1, 127, 128, 254, 255}`) and both modes: `contrast(primary, surface) >= 4.5` and `contrast(on_primary, primary) >= 4.5`; `resolve` of a resolved `primary` returns it unchanged (idempotent); a compliant input comes back unchanged with `adjusted: false`.

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `career_site.manage` | unit | **new:** owner, admin, recruiter. Users only, never an API key: generation spends the unit's LLM budget and publishing is a person's decision. Reads, generates, edits, and publishes the unit's career site. |
| `referrals.create` | unit | **new:** owner, admin, recruiter, hiring_manager, interviewer. Users only: a referral link belongs to a person. Creates and lists the caller's own referral links. |
| `candidates.read` | unit | unchanged grants. Now also lists a candidate's documents and gets their download URLs (masked for `client_reviewer`, §8). |
| `applications.read` | unit | unchanged grants (pipeline spec §7.1). Now also reads an application's intake details (§7.6). |

S1 adds `career_site.manage`; S3 adds `referrals.create`. Each slice updates the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot. A unit permission that no API key ever gets is a rule of the role matrix that ATS-004 S3 also needs (`scorecards.read_all`); whichever slice lands first adds it, and the permission-matrix property test asserts it for every such permission.

### 7.2 Public career site and open roles (CE, S1)

| Operation | Success | Errors |
| :--- | :--- | :--- |
| `GET /v1/public/organizations/{organization_slug}/career-sites` | `200 { items: [ { career_site_slug, display_name } ] }`: the units with a published site, by display name | `404` |
| `GET /v1/public/organizations/{organization_slug}/career-sites/{career_site_slug}` | `200 PublicCareerSite` | `404` |
| `GET /v1/public/organizations/{organization_slug}/jobs` | ATS-003 §7.6, plus the query `?career_site&country_code&department` and, when `career_site` is given, `facets: { countries: [..], departments: [..] }` of that unit's open jobs | `404` |

- `PublicCareerSite` = `{ career_site_slug, display_name, language, theme: { theme_mode, font_pair, logo_url, palette: ResolvedPalette, surfaces }, blocks, published_at }`. Only the `published` revision is ever served; drafts, archived revisions, and prompt history never are.
- `display_name` is the unit's `branding_config.display_name`, else the organization's name (ATS-003 §7.6).
- `PublicJobSummary` and `PublicJob` gain `department` and `career_site_slug` (the job's unit's slug when its site is published, else null), so a job page can take its site's theme.
- The organization page `/careers/{organization_slug}` (ATS-003 S6) lists the published sites above its jobs.

### 7.3 Career site settings and revisions (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/career-site` | `career_site.manage` | — | `200 { career_site_slug, public_url, published_revision_id, latest_revision_id, surfaces }` | |
| `PATCH …/career-site` | `career_site.manage` | `{ career_site_slug }` | `200` | `409 career-site-conflict` (after the first publish), `409 conflict` (slug taken), `422` |
| `GET …/career-site/revisions` | `career_site.manage` | `?cursor&limit` (max 100, default 50) | `200 { items, next_cursor }`, newest first, without documents | |
| `GET …/career-site/revisions/{revision_id}` | `career_site.manage` | — | `200 Revision` | `404` |
| `POST …/career-site/revisions` | `career_site.manage` | `{ parent_revision_id?, language, document }` | `201 Revision` (a manual save) | `422` |

- `Revision` = `{ id, status, parent_revision_id, language, document, palette, prompt_history, created_by, created_at, published_at }`. List items omit `document` and `prompt_history` and add the prompt of the revision's own entry, so the history panel shows what each step asked for.
- `audit_logs`: `career_site.revision_created` with `subject: { kind: "business_unit", id }`, the revision ID, and `kind` (`manual`, `generate`, `refine`); never a prompt or a text.

### 7.4 AI generation and refinement (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/career-site/revisions/generate` | `career_site.manage` | `{ prompt, language, parent_revision_id? }` | `201 Revision` | `422`, the AI errors of the job requisitions spec §7.7 |

- **No parent: generation.** The model writes a whole document from the prompt, the unit's display name, and the language. **With a parent: refinement.** The model gets the parent's document and the prompt and writes the whole next document. `prompt` is 1 to 2,000 characters.
- **The call.** `LlmGateway::complete` with purpose `career_site.generate`, the prompt as untrusted input (shared core §5.5), and the block document's JSON Schema without `logo_url` as the structured output schema. No candidate data exists in any input, so the consent guard does not apply (ADR 0005 §3). The trusted instructions name the language (`Output language: <language>`) and the mode (`Mode: generate` or `Mode: refine`), tell the model to keep every block and text of the parent that the prompt does not ask to change, and tell it not to invent numbers, names, or quotes it was not given.
- **Then the server** assigns missing block IDs, keeps the IDs of blocks the parent had, sets `theme.logo_url` to the parent's (null without a parent) and ignores any `logo_url` the model returned, so only a manual save (§7.3) ever changes the logo URL, runs §6.3, and stores a new `draft` revision whose parent is `parent_revision_id`. A document that fails §6.3 after the gateway's one repair attempt gets the gateway's schema error mapping and stores nothing. Nothing is ever published by this operation.
- **No transaction across the call** (ADR 0005 §3): read the parent and commit, call the gateway, then insert the revision and its audit row in a new transaction. `audit_logs`: `career_site.ai_generated` with `{ llm_purpose, provider, model, usage_record_id, outcome }`, written also when the gateway failed after it was reached.
- **Deterministic answers in E2E** (ADR 0005 §5): fixtures in `crates/ats-core/src/career_site/fixtures/`, one per (mode, language). The `generate` fixture puts `open_roles_board` last; the `refine` fixture is the same document with `open_roles_board` right after `hero`. They are selected by the `Mode:` and `Output language:` markers of the trusted instructions, never by the prompt.

### 7.5 Publish and rollback (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/career-site/revisions/{revision_id}/publish` | `career_site.manage` | `{ expected_published_revision_id: uuid \| null }` | `200 Revision` | `409 career-site-conflict`, `404` |

- **One transaction** (A7): lock the unit's career site, check that the published revision is `expected_published_revision_id` (else `409`, with the current one in the body), set the target `published` with `published_at` now and the previous one `archived`. Publishing the revision that is already published is idempotent.
- **Rollback is publishing an earlier revision.** The history panel offers "Publish this version" on every revision, and "Roll back" on the previous published one. The public site changes at the commit.
- `audit_logs`: `career_site.published` with the revision ID and the previous published revision ID.

### 7.6 Fast Apply (CE, S2)

| Operation | Success | Errors |
| :--- | :--- | :--- |
| `GET /v1/public/organizations/{organization_slug}/jobs/{job_id}/application-form` | `200 ApplicationForm` | `404` |
| `POST /v1/public/organizations/{organization_slug}/jobs/{job_id}/applications` | `202 { reference }`, the same body in every case apart from the reference | `404`, `403 csrf-rejected`, `409 notice-changed`, `409 form-changed`, `413 payload-too-large`, `422 validation-failed`, `422 unsupported-file`, `429 rate-limited` |

- `ApplicationForm` = `{ job: { id, title, language }, form_revision, knockout_questions: [ { id, question } ], tax_id: { kind, label } | null, privacy: { controller: { display_name, privacy_contact_email }, privacy_notice: { pack, version, sha256, text }, purposes: [ { purpose, notice: { version, sha256, text } } ] }, files: { accepted: ["pdf", "docx", "jpeg", "png"], max_bytes: 10485760 } }`, in the locale of `?locale` (`en-US` default).
  - **Knockout questions are shown, never their disqualifying answer** (this amends the job requisitions spec §7.6, which kept them out of public responses until an application path existed).
  - **`privacy`** is the effective profile's notices of the job's unit (consent and privacy spec §6.3), and `purposes` lists `ai_scoring` and `talent_pool`, each unticked by default.
  - **`form_revision`** identifies the job's current knockout question set: HMAC-SHA-256, under a server key derived for this purpose (A3), of the canonical JSON of the questions in order, each with its `id`, `question`, and `disqualifying_answer`. It changes whenever a question is added, removed, reordered, reworded, or has its polarity changed, also when its `id` stays. It is keyed because a plain digest of at most 10 yes-or-no questions could be searched to learn the disqualifying answers, which the form never shows. `PublicJob` carries it too, so the job page and the form agree.
  - **`tax_id`** is offered only where the job's country's pack marks a person tax ID as customary at application (in this epic: `br`, the CPF); it is always optional.
- **The request** is `multipart/form-data` with two parts: `application` (JSON) and `resume` (the file). `application` = `{ full_name, email, phone?, phone_country_code?, tax_id?, locale, form_revision, knockout_answers: [ { question_id, answer } ], consents: [ { purpose, notice_version, notice_sha256 } ], privacy_notice: { version, sha256 }, referral_code?, utm_source?, website }`.
  - every knockout question of the form needs exactly one answer;
  - `form_revision` must be the job's current one, checked under the job lock in step 4.2 (`409 form-changed` otherwise, storing nothing), so an answer is never recorded against a question that changed wording or polarity after the form was read;
  - `privacy_notice` must name the current notice (`409 notice-changed` otherwise), and so must each consent;
  - `website` is a honeypot the form hides: a non-empty value gets the same `202` and stores nothing;
  - the resume is checked by magic bytes with the `ObjectStore` validation of ATS-000 S3 (PDF, DOCX, JPEG, PNG), never by name or `Content-Type`, at most 10 MiB; the route's body limit is 11 MiB.
- **Order of work.**
  1. **Before the body is read:** the per-IP limit (10 applications per client IP per hour, PostgreSQL fixed windows as in ADR 0003 §2; `429` with `Retry-After`) and `Origin`.
  2. **Then** read and validate the body and the file (the route's body limit is 11 MiB) and compute the file's SHA-256. Generate the submission reference (§5.7) here, for every request that gets a `202`, so a dropped or honeypot submission gets one of the same form. A filled honeypot answers `202` here and stores nothing.
  3. **Then** write the object under a random key (A5).
  4. **Then one transaction** (A1, A2):
     1. resolve the identity (§7.8), locking the candidate row first;
     2. lock the job `FOR SHARE` and call `jobs::accepts_applications` (ADR 0005 §1); a job that is not `open` gets the same `404` as a public read; then compare the request's `form_revision` with the job's current question set: on a mismatch the transaction stores nothing but the deletion of the new object and the answer is `409 form-changed`, which depends on the job only, never on a candidate. The answers are validated against the questions read under this lock, and the submission stores them with this `form_revision`;
     3. decide what the submission adds: when the candidate already has an application to this job, a resubmission to it, unless that application already has 5 confirmed submissions; otherwise a new application through the pipeline's intake function (pipeline spec §7.3) with its source, which writes its first `stage_transitions` row and **holds** the first stage's automations: they are enqueued only when the submission is confirmed (Confirming, below), so no automation mails an address nobody has proven;
     4. apply the intake limits, which count **every submission the intake would store**, whatever it adds or dedups to: a new application, a resubmission, and a resume the candidate already has all store a submission row and a document row, so all count. Only a dropped or honeypot submission, which stores nothing, does not count:
        - **5 per hour per (organization, email, client IP)**, so one sender cannot use up a person's allowance from their own address;
        - **20 per hour per (organization, email)** from all IPs together, the ceiling that bounds what many senders can store under one address.

        A submission over either limit, and a submission to an application that already has 5 confirmed submissions, is **dropped**: the transaction stores nothing but the deletion of the new object and the increment of the job's `job_intake_drops` row for its reason, and the answer is the same `202`. Unconfirmed submissions never count toward the 5 of an application, so forged submissions never close an application to its owner;
     5. insert the `candidate_documents` row (§5.5) and the `application_submissions` row (§5.7) with the knockout answers, the `form_revision`, the submission's own attribution (§7.7), the privacy notice, the submitted contact, the digest of the candidate's current `email` as `email_sha256`, the tax ID digest, the identity mismatch, the duplicate hints, and the ticked purposes as `pending_consents`; write `application.resubmitted` for a resubmission. The application's `knockout_flagged` and `confirmed_at` are not touched: only confirmation sets them;
     6. queue the new object in `object_deletions` when the transaction does not reference it (a resume the candidate already has, a dropped submission);
     7. enqueue the confirmation email for this submission, with its own link, unless a confirmation email was already sent to this (unit, email) in the last 24 hours. A submission without its own email is confirmed in the portal (below). The email goes to the candidate's stored `email`, which is the normalized address of §7.8 and the match key itself, never to the raw submitted string.
  An object written before a transaction that rolls back is deleted by the sweep of A5; it is never referenced.
- **Nothing is granted, no activity moves, no flag is set, and no automation runs at intake.** The intake writes no `privacy_consents` row, enqueues no automation, stores no tax ID on a candidate, and sets neither the application's `knockout_flagged` nor its `confirmed_at`. For a candidate it did not create, it changes neither `last_activity_at` nor `retention_until` (§4). The only email of an intake is the confirmation email.
- **The applicant gets nothing from an existing record (Board, Q1).** A submission whose email matches an existing candidate attaches to that candidate, but the address is not proven at submit, so the submitter receives nothing from the record: no stored value, no document, no application, and no sign that the record exists, in the response, the confirmation page, or the email. Only redeeming a link sent to that address, which proves control of it, opens the portal for the record. This is what the no-enumeration rule below and S2 criterion 4 test.
- **No enumeration.** The `202` body is the same, apart from its random reference, whether the candidate was new, matched by email, shared only a tax ID or a phone with another candidate, already applied to the job, went over an intake limit, hit the cap of an application, or filled the honeypot. Only the per-IP limit (`429`), `Origin` (`403`), validation (`422`, `413`), a changed notice or question set (`409`), and a job that is not public (`404`) answer differently, and none depends on whether a candidate exists.
- **Confirmation email (double opt-in, P4).** To the normalized address (§7.8), in the form's locale, through `EmailSender` with an idempotency key per (unit, email, 24-hour window).
  - **One message for every case** (P9): the same subject and the same body for a new candidate, a candidate matched by email, a submission whose tax ID or phone matched another candidate, and a resubmission. It holds the job title, the unit's display name, this submission's reference, the consent purposes ticked on this submission by name (or one fixed sentence that none was ticked), and one link. The purposes are the submitter's own input, so they reveal nothing about the record. It never holds another submitted value, a knockout answer, or a sentence that depends on the record.
  - **The link** is a portal link (consent spec §7.3) of kind `application_confirmation` (§5.9) bound to this one submission, for the candidate the submission went to, single-use and valid for 24 hours, with its own Message-ID.
  - **For a candidate the application created,** this email is the privacy notice email of the consent spec §7.3, which is not sent a second time.
- **Submission reference.** Every `202` carries a fresh random reference (§5.7), shown on the confirmation page; the confirmation email of a stored submission repeats it. A dropped or honeypot submission gets a reference of the same form that is stored nowhere, so the reference reveals nothing. It lets the person tell their own submission from one somebody else made under their address.
- **Confirming a submission is always an explicit act, after the person sees what was submitted.** Redeeming a link never confirms anything by itself:
  - **its own link:** redeeming the `application_confirmation` link bound to a submission (§5.9) opens a portal session and shows that submission first;
  - **any portal session** (opened by that link or by any link the consent spec §7.3 sends to that address) shows the candidate's unconfirmed submissions at most 48 hours old.

  For each, the portal shows its reference, the job title, the submitted time, the resume's file name, the knockout questions with the answers given, and the purposes ticked on it, and offers one Confirm action per submission. The person confirms only what they recognize. A submission they do not confirm stays pending and is never granted, flagged, or released. So when somebody else applied first under the person's address and the 24-hour rule suppressed the person's own email, redeeming the only link the person got shows the other submission's reference, file, and answers, confirms nothing, and the person confirms their own submission (the reference on their own confirmation page) from the same list.

  Confirming one submission runs one transaction that locks the candidate row first, then the application row (the pipeline spec's order), checks the proof of the mailbox under that lock (below), and then, for that submission only, when it is unconfirmed and at most 48 hours old:
  1. records each pending purpose whose notice is still current as a `granted` row of `privacy_consents` with `source = 'application_form'`, the notice shown, and the Message-ID of the link that opened the portal session as `evidence_message_id`; a purpose whose notice changed since is not granted, and the portal offers it again;
  2. sets the submission's `confirmed_at` and empties `pending_consents`;
  3. **only for an application of the public intake** (§5.6), sets the application's `confirmed_at` when it is null, and its `knockout_flagged` when this submission's is true (a confirmed flag is never cleared); when this step sets `confirmed_at` and the application's creation transition is no longer its latest transition (staff moved it while it was unconfirmed, to any stage, a `rejected`-category stage included), it also sets the application's `confirmed_after_move` (§5.6); and when this step sets `confirmed_at`, it sets the application's `source`, `source_detail`, and `referral_link_id` from this submission (§5.6, **Attribution**);
  4. when the candidate's `provisional_fields` is not empty (no submission of the candidate was confirmed before), sets each listed field from this submission's `submitted_contact` and empties `provisional_fields` (§5.4), writing `candidate.profile_confirmed` with the field names only; and when the submission created its candidate and carries a tax ID digest, stores it on the candidate under the rules of §5.4 (A2's lock on the digest first);
  5. **only for an application of the public intake,** releases the held first-stage automations through the pipeline's release function (pipeline spec §7.3) when this confirmation set the application's `confirmed_at` (its first confirmed submission, whether that submission created the application or is a resubmission to it); the release enqueues nothing when the application has left its first stage or was already released;
  6. sets the candidate's `last_activity_at` and recomputes `retention_until`;
  7. writes the `application.submission_confirmed` audit row, with `confirmed_after_move` true or false and, when step 3 set the application's `confirmed_at`, the credited attribution it set: the `source` enum value and the `referral_link_id` (never `source_detail`, a campaign tag, or a referral code); and, when it set the application's `confirmed_at`, records one pipeline event for the application's job through `pipeline::events::record` (pipeline spec §7.10, from ATS-004 S6) with the kind `candidates_changed` naming the application, so every open board refetches the card and shows its new `unconfirmed` and `confirmed_after_move` values.

  A submission to an application that already has 5 confirmed submissions cannot be confirmed (the portal answers `404`) and keeps its pending choices ungranted.

  **A submission to an application created by staff** (a public submission under the email of a candidate who already has a staff-created application to the job is a resubmission to it, step 4.3) is confirmed by steps 1, 2, 4, 6, and 7 only: its consents are granted, its own `confirmed_at` is set, and staff see it with its own answers and flag in `intake`, but nothing at application level changes. The application's `confirmed_at` stays null, its `knockout_flagged` and `confirmed_after_move` stay false, its attribution stays as staff set it, nothing is released, and no pipeline event is recorded; the application keeps its stage and its automations as staff left them.

  **Proof of the mailbox.** A link or a session proves the address it was sent to, not the candidate. So the submission routes below and the confirmation hold only while that address is still the candidate's:
  - the portal session's `email_sha256` (§5.9) must equal the digest of the candidate's current `email`, read under the candidate lock; otherwise both routes answer the same `401` as an invalid token, and the confirmation changes nothing;
  - a submission is listed and can be confirmed only when its own `email_sha256` equals that current digest, so a submission made under an address that staff later corrected is never confirmed by the new address's owner (it answers `404` and stays pending);
  - a staff correction of the candidate's `email` deletes the candidate's open links and sessions in the same transaction (§5.9), and a correction and a confirmation serialize on the candidate lock: either the confirmation commits first under the old address, or it sees the new digest and answers `401` with nothing granted, set, or released;
  - the portal export checks its session again under the export's candidate lock and lists only submissions made under the current address (§5.7, **The portal export and its session**).

  A link confirms nothing, and a submission made after a link was sent (with ticked purposes the person never saw in an email) stays pending until the person confirms it explicitly in the portal. Pending choices that are never confirmed are never granted, so no AI scoring runs on them; a submission never confirmed runs no automation, and its application waits in the first stage for staff, who see its confirmation state.

| Operation | Principal | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/portal/application-submissions` | portal session | `200 { items: [ { id, reference, job: { id, title }, created_at, document: { file_name, content_kind }, knockout_answers: [ { question, answer } ], pending_purposes } ], linked_submission_id }`: the candidate's unconfirmed submissions at most 48 hours old and made under the candidate's current address (`email_sha256`), newest first; `linked_submission_id` is the submission of the `application_confirmation` link that opened the session when that submission is in `items`, and null otherwise (confirmed, older than 48 hours, or no such link), so it never names a submission the list does not show. `file_name` is the submitter's input and every page shows it as plain text | `401` (also a session issued to an address the candidate no longer has) |
| `POST /v1/portal/application-submissions/{submission_id}/confirmation` | portal session | `200 { confirmed_at, granted: [ purpose ] }`; idempotent | `404` (unknown, another candidate's, older than 48 hours, or made under another address), `401` (also a session issued to an address the candidate no longer has), `403 csrf-rejected` |

- **What the person is told (P11).** The confirmation page after `202` always says the same thing, with the submission's reference: a confirmation link is on its way by email; confirm the application whose reference matches this one; if no email arrives within an hour, apply again later or open the privacy portal, where an application from the last 48 hours can be confirmed. It never says whether a submission was stored or dropped.
- **What staff see.** `GET …/jobs/{job_id}/intake-drops` (`applications.read`): `200 { items: [ { reason, dropped_count, last_dropped_at } ] }` from `job_intake_drops`, with no candidate, email, or IP.
- **Knockout answers.** Each answer is stored with the question as shown and whether it was the disqualifying one; the submission's `knockout_flagged` is true when any was. **The application's flag comes from confirmed submissions only** (§5.6): a disqualifying answer on a submission nobody confirmed never flags the application, so someone who knows a person's email can neither add a disqualifying answer to that person's application (sabotage) nor plant one by applying first in their name (pre-emption). Staff see each submission's own answers and confirmation state. The application enters the first stage like every other application (P5).
- **Held and unconfirmed apply to the public intake only.** An application is **unconfirmed** when the public intake of this section created it (dispatch `Hold`, pipeline spec §7.3) and its `confirmed_at` is still null; its `automations_held` is true until the release. An application created by staff, through any staff path (the staff intake of the pipeline spec §7.3, or adding a talent rediscovery suggestion, `source = 'talent_rediscovery'`), is created with dispatch `Enqueue` and `automations_held = false`: it is never unconfirmed and never held, its first-stage automations run at creation, and every later move enqueues its runs, although its `confirmed_at` stays null. The board, the drawer, and the move rules read `automations_held`, never `confirmed_at` alone (test: a staff application and an added suggestion show no "Unconfirmed" badge, and a move of each into a stage with a `send_candidate_email` automation writes its run).
- **Unconfirmed applications.** An application of the public intake whose submissions are all unconfirmed (`confirmed_at` null) is shown to staff as unconfirmed on the board and in the drawer. It is in the first stage like any other, staff may act on it, and its first-stage automations stay held. **A held application's moves enqueue nothing** (pipeline spec §7.4): a move or a bulk move of an application whose automations are held (`automations_held` true: every unconfirmed application of the public intake is, and no application created by staff is) writes the stage change, the transition, the activity update, and the audit row like any move, and writes no automation run and queues no `pipeline.stage_entry` job, whatever the target stage's automations (a candidate email or a team notification). So an address nobody has proven gets no mail from a staff move. In a bulk move, the held items get no runs and the other items get theirs, in the same transaction. The release at confirmation sends at most the first stage's automations, only while the creation transition is still the application's latest. When the owner of the address later applies to the same job, their submission is a resubmission of that application, and confirming it confirms the application, flags it from their own answers only, and releases its automations.
- **Confirmed after a move.** Staff may move an unconfirmed application out of the first stage, to `rejected` included, and the move sends nothing. When its first confirmation comes later (for example the owner of the address applies for real after a forged submission was rejected), the release enqueues nothing, because the application has left its first stage. So the confirmation marks the application `confirmed_after_move` (§5.6, step 3 above): the card and the drawer show "Confirmed after it was moved" with the stage it is in, the `application.submission_confirmed` audit row carries `confirmed_after_move: true`, and open boards refetch the card (step 7). Staff then decide what to do with it; nothing moves it back by itself. The marker is never cleared, so the signal stays after a later move.
- `audit_logs`: `application.created` (pipeline spec) with `source`, `application.resubmitted`, `application.submission_dropped` with the job ID and the reason (`limit` or `cap`) only, `application.submission_confirmed` with `confirmed_after_move` and, on the first confirmation of an application of the public intake, the credited `source` and `referral_link_id` (written in the confirmation's transaction; no `source_detail`, campaign tag, or referral code), `consent.granted` with `source`, `candidate.created` with `created_by.kind = "candidate"`; never a name, email, phone, answer, or file name.

**Card fields (S2).** The card, the application response, and the items of `GET …/candidates/{candidate_id}/applications` carry `unconfirmed` and `confirmed_after_move` (pipeline spec §7.3, on `main`; ATS-004 S1 serves them as `automations_held` and `false`). S2 changes only their expressions, never the shape: `unconfirmed` is `automations_held AND confirmed_at IS NULL`, and `confirmed_after_move` is the column of §5.6. Both are false for every application created by staff, and both come from the application row, so the board read stays one statement.

**Intake details for staff (S2).** The application response (pipeline spec §7.3) gains `intake: { source, source_detail, referral: { referrer: { id, display_name } } | null, knockout_flagged, confirmed_at, confirmed_after_move, submissions: [ { id, kind, created_at, document_id, knockout: { flagged, answers }, privacy_notice, submitted_contact, identity_mismatch, duplicate_hints: [ { candidate_id, keys, anonymized } ], form_revision, confirmed_at } ] } | null`, oldest submission first: null for an application without submissions; for a staff application that received a public submission (§7.6), `source` is `staff`, the application-level `knockout_flagged`, `confirmed_at`, and `confirmed_after_move` are `false`, null, and `false`, and each submission carries its own answers, flag, and confirmation state. `submitted_contact` passes through `PiiMasker`.

- **Duplicate hints only for a viewer who sees the candidate unmasked.** A hint names another candidate who shares a tax ID or a phone, which tells a masked viewer something the mask hides. `duplicate_hints` is returned only when `PiiMasker::reveals(viewer, business_unit, [FullName, Email])` (pipeline spec §7.11, ADR 0008) is true for the candidate's unit; every other viewer gets `[]` on every submission, whatever exists, so the empty list carries no information (in the Enterprise build, a `client_reviewer` of an external-client unit). The candidate export never lists them (§5.7).
- **Identity mismatch only for a viewer who sees the candidate unmasked.** `identity_mismatch` says whether the hidden name, phone, or tax ID equals the submitted one, which tells a masked viewer something the mask hides. It is returned only when `PiiMasker::reveals(viewer, business_unit, [FullName, Email])` is true for the candidate's unit, under the same rule as `duplicate_hints`; every other viewer gets `[]` on every submission, whatever the stored values are.

### 7.7 Job distribution (CE, S3)

**`JobPosting` JSON-LD.** `PublicJob` gains `posting_json_ld`, built by `ats_core::jobs::distribution::job_posting(&PublicJob, public_origin)`:

- `@context` `https://schema.org/`, `@type` `JobPosting`, `title`, `description` (the plain-text description turned into `<p>` paragraphs and `<ul><li>` lists by the same rules as the public job page, every character escaped), `datePosted` (`opened_at`), `employmentType` (from a schema.org mapping each Country Pack contract type gains), `hiringOrganization` (`name`: the display name; `logo`: the site's `logo_url` when published), `jobLocation` (`addressLocality`, `addressRegion`, `addressCountry`) or, for remote jobs, `jobLocationType` `TELECOMMUTE` with `applicantLocationRequirements` the country, `baseSalary` when the job has pay (`currency`, `minValue`, `maxValue` in major units as decimal strings from minor units, `unitText` `HOUR`, `MONTH`, or `YEAR`), `identifier` (`name`: display name, `value`: job ID), `directApply` `true`, `url` the public job page.
- The frontend writes it into one `<script type="application/ld+json">` of the job page with `<`, `>`, `&`, U+2028, and U+2029 escaped as `\u` sequences, so no value can close the element.

**XML job feed.** `GET /v1/public/organizations/{organization_slug}/feeds/jobs.xml` (`?career_site` limits it to one unit):

- `application/xml; charset=utf-8`, `Cache-Control: public, max-age=300`. Every `open` job of the organization (or unit), newest first, at most 5,000. An unknown slug or an organization without open jobs gets the same `404` as every public read.
- The format is the widely accepted XML feed format that Indeed, Glassdoor, and Jooble read and LinkedIn's limited listings accept: `<source>` with `<publisher>`, `<publisherurl>`, `<lastBuildDate>`, and one `<job>` per job with `<title>`, `<date>`, `<referencenumber>`, `<url>`, `<company>`, `<city>`, `<state>`, `<country>`, `<postalcode/>`, `<description>`, `<salary>`, `<jobtype>`, `<category>` (the department), and `<remotetype>` for remote jobs. `<url>` is the public job page with `?utm_source=job_feed`.
- Text is escaped (`&`, `<`, `>`, `"`, `'`), never wrapped in `CDATA`. Characters that XML 1.0 does not allow (most control characters) are removed, and the job page shows the same text without them.
- **Proptest (S3):** for arbitrary public jobs (any Unicode, `<`, `&`, `]]>`, quotes, control characters, empty optional fields, amounts at the limits of every currency exponent), the XML parses with a conforming parser and each job's fields read back equal to the job's fields after the documented control-character removal; the JSON-LD parses, reads back equal, and, embedded with the escaping above, never contains `</script` or `<!--` in any case.

**Source attribution.** The job page keeps `ref` and `utm_source` from its URL for the apply form. A valid `referral_code` of that job sets `source = referral`; otherwise a `utm_source` sets `job_board` with `source_detail`; otherwise `career_site`. An unknown or mistyped code, another job's code, and a code whose referrer is deactivated are ignored without an error, so a broken link never blocks an application. The attribution is recorded on each submission (§5.7); the application takes it from its first confirmed submission (§5.6, **Attribution**), so the source and the referrer staff see on a confirmed application are those of a submission the person confirmed. The confirmation's audit row records the credited `source` and `referral_link_id` (§7.6, Confirming step 7).

### 7.8 Identity resolution (CE, S2)

`ats_core::candidates::identity::upsert_candidate_identity(tx, business_unit, SubmittedIdentity) -> IdentityOutcome { candidate_id, created: bool, mismatch: Vec<IdentityField>, duplicate_hints: Vec<DuplicateHint> }`.

- **Keys,** each normalized before any lookup:
  - **tax ID:** the Country Pack's person tax ID rule for the given country (checksum included; an invalid one gets `422 tax_id.*`), then the keyed digest (A3);
  - **email:** `normalize_email` of the multi-tenant spec (`ats_core::auth::validate`): trimmed, then lowercased with the full Unicode lowercase mapping, in the local part and the domain alike, then validated as a mailbox. This is the stored form of `candidates.email`. A non-ASCII local part is lowercased by the same mapping, so a compatibility character that lowercases to ASCII (U+212A KELVIN SIGN to `k`) gives the same string as its ASCII form. **The match key and the delivery address are one string:** every email of the intake and of the confirmation goes to the candidate's stored `email` (for a created candidate, the normalized address), never to the raw submitted string, so a variant of a person's address that matches their record never sends their link to another mailbox;
  - **phone:** E.164 by `normalize_phone(input, default_country) -> Result<E164, PhoneError>` (A4), where `default_country` is `phone_country_code`, else the job's country.
- **Only the email attaches (P10).** The email is the one key that the confirmation link and the portal prove. The non-anonymized candidate of the unit with the submitted email (at most one: emails are unique per unit, consent spec §5.1) is the match. With none, a candidate is created from the submitted values: `full_name`, `email`, `phone`, and `country_code` (the `phone_country_code` when a phone was given, else null). Its `full_name`, `phone`, and `country_code` are **provisional** (§5.4) until the first confirmed submission sets them, because whoever submitted first may not own the address.
- **Tax ID and phone only hint.** Then every other non-anonymized candidate of the unit with the same tax ID digest (held by the candidate, or carried by one of its submissions) or the same phone is listed in `duplicate_hints`, with the keys it shares. Such a candidate is never attached to, changed, or contacted.
- **Never overwrites.** A match adds; it never changes the stored name, email, phone, country, or tax ID. The one exception is a provisional field (§5.4), which only the candidate's first confirmed submission sets, from its own values, and never one that staff set. The submitted values go to the submission's `submitted_contact`, and the fields that differ from the stored ones go to its `identity_mismatch`: `full_name`, `phone`, and `tax_id` (the email cannot differ, it is the match key). A tax ID given for a matched candidate is never stored (it is unproven) and is listed as `tax_id` when the candidate has none or another one. A tax ID given for a created candidate stays on the submission and is stored on the candidate only when the submission is confirmed and no other non-anonymized candidate of the unit holds its digest (§5.4).
- **No identity squatting (tests, both orders, for the tax ID and for the phone).** A submission with someone else's tax ID or phone and its own email never reaches the other person's record; that person's later submission with their own email never reaches the record of whoever used their tax ID or phone first. Each submission lands on the candidate of its own email, with a duplicate hint naming the other.
- **Concurrency** (A2): two applications with the same email at the same moment resolve to one candidate; two with the same new tax ID and different emails create two candidates, neither holding the digest until confirmed, and when both are confirmed at the same moment exactly one holds it (tests).
- **Pure core.** The decision is a pure function `resolve(keys, matches) -> Decision` that the property test uses: deterministic, independent of the order in which matches are listed, attaching only to a candidate that matched on email, never listing the resolved candidate as a hint, listing every other candidate that shares the tax ID or phone, and idempotent (applying the same submission twice yields the same candidate and one application).
- **E.164 proptest (S2):** for arbitrary inputs and default countries, `normalize_phone` of its own output returns the same output (idempotent); formatting variants of one number (spaces, dots, dashes, parentheses, `00` or `+` international prefix, the national trunk prefix) normalize to the same value; every output matches the existing `candidates.phone` `CHECK`.

### 7.9 Candidate documents (CE, S2)

| Operation | Permission | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET …/candidates/{candidate_id}/documents` | `candidates.read` | `200 { items: [ { id, kind, content_kind, size_bytes, file_name, application_id, submission_id, confirmed, created_at } ] }`, newest first; `confirmed` is true exactly when the document's submission is confirmed (§5.5) | `404` |
| `POST …/candidates/{candidate_id}/documents/{document_id}/download` | `candidates.read` | `200 { url, expires_at }`: a signed URL valid for 5 minutes | `404`, `410 candidate-anonymized` |

`file_name` passes through `PiiMasker`; for a masked viewer (`client_reviewer`, EE) the download answers `403 forbidden`. Each download writes `candidate_document.downloaded` to `audit_logs`.

### 7.10 Referral links (CE, S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/jobs/{job_id}/referral-links` | `referrals.create` | — | `201 { id, job_id, url, created_at }`, or `200` with the caller's existing link | `409 job-state-conflict` (job not `open`), `404` |
| `GET …/referral-links` | `referrals.create` | `?cursor&limit` | `200 { items: [ { id, job: { id, title, status }, url, applications } ] }`: the caller's own links | |

- `url` is `<PUBLIC_ORIGIN>/careers/{organization_slug}/jobs/{job_id}?ref={code}`. `applications` is a count of the applications with `confirmed_at` set whose `referral_link_id` is the link, which the first confirmed submission sets (§5.6, **Attribution**): an unconfirmed application through the link does not change it, so the count never tells the referrer that an unproven submission exists (P9). A referrer never reads the applications or candidates their link brought.
- The application's `intake.referral` names the referrer for staff with `applications.read`.

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Career site builder, public site, Fast Apply, identity resolution, candidate documents, JSON-LD, the feed, referral links, and every page of this epic | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/` |
| Masked `submitted_contact` and document file names, and no document download, for `client_reviewer` | EE (the `PiiMasker` of ATS-001) | `ats-ee` |
| Custom white-label domains and multi-locale sync | EE, Phase 2 (§12) | — |

The edition parity transcript (multi-tenant spec §9.3) gains the career site, document, and referral operations of non-external-client users in the slices that add them.

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → (S2, S4)**, **S2 → S3**, **(S3, S4) → S5**. Backend engineers take S1, S2, and S3; the frontend engineer takes S4 as soon as S1 is merged, and S5 after S2, S3, and S4. Every backend slice regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts` and passes the full gate, existing E2E suite included.

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1 Career site builder API (the API contract) | ATS-003 S3 (public job reads, `PublicReadTx`), ATS-003 S4 (the fake provider's marker fixtures) | ADR: A6, A7, A10 |
| S2 Fast Apply and identity resolution | S1, ATS-004 S1 (`applications`), ATS-004 S2 (automation runs and held moves), ATS-002 S7 (erasure outbox) | ADR: A1, A2, A3, A4, A5, A9 |
| S3 Job distribution and referral links | S2 | ADR: A8 |
| S4 Career site builder and public site pages | S1, ATS-003 S6 (public job pages) | — |
| S5 Fast Apply pages, themed job pages, intake details, and referrals | S3, S4, ATS-004 S4 (application drawer) | — |

### Files and tables shared with epics in flight

So engineers on different epics can work at the same time, each slice lists what it shares with ATS-002 S7, S8, S10, ATS-003 S3, S4, S6, S7, and ATS-004 S1 to S5. Rebase before the gate when one of them has merged.

| Slice | Shared |
| :--- | :--- |
| S1 | Tables: `business_units` (new column), `jobs` (new `department` column; the guardrail's checked fields), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-003 S3 and ATS-004 S1, S3 edit it), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), `crates/ats-core/src/jobs/` (drafts, guardrail fields, `jobs::public` from ATS-003 S3), the public route allowlist and coverage test (`auth_coverage.rs`), the cross-tenant proptest harness, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), the fake provider's marker fixtures (ATS-003 S4), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Tables: `candidates` (new columns, the `created_by` `CHECK`), `applications` and `stage_transitions` (new columns, the principal `CHECK`; ATS-004 S1 creates them), `pipeline_events` (one row per confirmation that sets `confirmed_at`; ATS-004 S6 creates it), `privacy_consents` (the `source` `CHECK`; append-only), `portal_links` (the `kind` column; ATS-002) and `portal_sessions` (`email_sha256`, shared with the ATS-002 follow-up `talvoro-gil`), `audit_logs`. Files: `crates/ats-core/src/candidates.rs` (the candidate `POST` and `PATCH` that mark staff-set fields and delete links and sessions on an email change), `crates/ats-core/src/portal/links.rs` and `crates/ats-core/src/portal/sessions.rs` (the digest check on redeem and authenticate; `talvoro-gil` edits both), the pipeline intake function (ATS-004 S1), the board card and application read expressions of `unconfirmed` and `confirmed_after_move` in `crates/ats-core/src/pipeline/` (ATS-004 S1, S7 edit the board read), `PiiMasker` in `crates/ats-core/src/extensions/pii.rs` (ATS-004 S7 adds `reveals`), the portal link redeem path (ATS-002 S3), the provider list and the `CandidateDataProvider::export` signature, which gains the locked candidate's email digest, and `registry::export`, which re-checks the portal session under the candidate lock (`crates/ats-core/src/privacy/registry.rs`, `crates/ats-api/src/routes/candidate_exports.rs`; ATS-002 S7, ATS-004 S1, S3), the consent ledger writer (`crates/ats-core/src/privacy/`), `crates/ats-workers/src/lib.rs` (ATS-002 S7, ATS-004 S2 add jobs), the country pack emails, `Cargo.toml` and `Cargo.lock` if A4 adds a dependency, the public route allowlist, the cross-tenant proptest harness, the parity transcript, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S3 | Tables: `applications` (`referral_link_id`). Files: the Country Pack contract type files (a schema.org mapping column), `jobs::public` (ATS-003 S3), the role matrix and its snapshot, the public route allowlist, the cross-tenant proptest harness, `Cargo.toml` and `Cargo.lock` if A8 adds a dependency, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S4 | Files: the router tree (`frontend/src/routes/careers/` from ATS-003 S6, `frontend/src/routes/_app/settings/`), the job editor (`frontend/src/routes/_app/jobs/$jobId.tsx`; ATS-003 S6, S7 change it), `frontend/src/locales/en-US.json` and `pt-BR.json`, the settings sub-nav. |
| S5 | Files: the public job page (ATS-003 S6), the board card (ATS-004 S4; the "Unconfirmed" and "Confirmed after it was moved" badges), the application drawer (ATS-004 S4, S5), the candidate page (`frontend/src/routes/_app/candidates/$candidateId.tsx`; ATS-004 S4), the locale bundles. |

### S1. Career site builder API (backend; full gate)

Depends on: ATS-003 S3, ATS-003 S4. Waits for: the ADR answers to A6, A7, and A10. Delivers the API contract S4 builds on. Its pull request carries no spec change; this spec's PR added the `FEATURE_MAP.md` rows and the `GLOSSARY.md` entries.

1. Migration: `career_site_revisions` (§5.1) under forced row-level security with the partial unique index on `published`; `business_units.career_site_slug` and `jobs.department` (§5.2). The schema test passes.
2. The block document types, `validate` (§6.3), and the JSON Schema the gateway uses, generated from the same Rust types (A6). **Proptest:** the injection and round-trip properties of §6.3.
3. `resolve` (§6.4). **Proptest:** the contrast properties of §6.4.
4. The operations of §7.2, §7.3, §7.4, and §7.5 with `career_site.manage` (users only) in the role matrix, its snapshot, and `GET /v1/roles`. `jobs.department` in the job create, update, and read contract and the guardrail's checked fields.
5. Generation and refinement through `LlmGateway::complete` with the fixtures of §7.4 (a gateway answer that carries a `logo_url` stores the parent's `logo_url`, or null without a parent; test): with `LLM_PROVIDER=fake`, generate returns the `generate` fixture of the language, refine returns the `refine` fixture with `open_roles_board` right after `hero` and the block IDs of the parent kept; a prompt that contains a `Mode:` or `Output language:` line still gets the fixture of the real mode and language; an invalid model answer stores nothing; the audit row is written after a gateway failure and holds no prompt text (canary test).
6. Publish and rollback: two concurrent publishes with the same `expected_published_revision_id` yield one `200` and one `409` (test); after publishing A, then B, then A again, A is `published`, B `archived`, and the public read returns A's document.
7. Public reads: the same `404` body for an unknown slug, an unknown site, a unit without a published site, and another organization's site (test asserting status, headers apart from `Date` and the trace ID, and body); a draft is never served; `prompt_history` and `created_by` never appear in a public response. The open roles filters and facets return only `open` jobs of that unit.
8. **Proptest, zero cross-tenant access** covers `career_site_revisions` and the new operations, and the public operations with one organization's slug and another's site slug.

### S2. Fast Apply and identity resolution (backend; full gate)

Depends on: S1, ATS-004 S1, ATS-004 S2 (the automation runs that criterion 9 counts), ATS-002 S7. Waits for: the ADR answers to A1, A2, A3, A4, A5, and A9. Security-sensitive: the first unauthenticated write of tenant data, file upload, consent records, and identity matching.

1. Migration: the `candidates` additions (§5.4) with `provisional_fields`, `candidate_documents` (§5.5), `application_submissions` (§5.7) with `email_sha256`, `form_revision`, `source`, and `source_detail`, and `job_intake_drops` (§5.10) under forced row-level security, the `applications` additions of §5.6 except `referral_link_id`, the `created_by` and `moved_by` kind `candidate`, `portal_links.kind` and `application_submission_id` (§5.9), `email_sha256` on `portal_links` and `portal_sessions` unless `talvoro-gil` already added it (§11.4), and `privacy_consents.source` `application_form` (the append-only table's `CHECK` only; its triggers and grants unchanged).
2. `normalize_phone` and `upsert_candidate_identity` (§7.8) with the pure `resolve`. **Proptests:** the E.164 properties and the identity resolution properties of §7.8.
3. The application form and the application operation of §7.6, in the order of work given there, with the job `FOR SHARE` contract of ADR 0005 §1.
4. **No enumeration (test):** for a new candidate, a candidate matched by email, a submission whose tax ID matches another candidate, one whose phone matches another candidate, a repeat application to the same job, a submission over an intake limit, a submission to an application with 5 confirmed submissions, and a filled honeypot, the `202` response is byte-identical apart from `Date`, the trace ID, and the reference, which has the same form in every case; for the first five, with the same purposes ticked, the confirmation email has the same subject and the same body apart from the link token and the reference, and a new candidate receives no second (privacy notice) email. The submitter of a submission matched by email receives no stored value, document, or application of the candidate before redeeming a link (Board, Q1).
5. **Never overwrites (tests):** an application matched by email with another name and phone leaves the candidate's stored fields unchanged, sets the submission's `identity_mismatch` to `[full_name, phone]`, and keeps both resumes; an application to a second job with the same email adds a second application and a second document to one candidate.
6. **No identity squatting (tests, §7.8):** someone else's tax ID with another email first, then the owner with their own email: two candidates, the owner's resume only on the owner's record, a duplicate hint on the owner's submission, and no digest on either record while the submissions are unconfirmed. When the owner confirms first, the owner's record holds the digest and the squatter's confirmation stores none; when the squatter confirms first, their record holds it with `source = 'application'`, and a staff `PATCH` setting the tax ID on the owner moves it to the owner with `source = 'staff'` (§5.4). The owner first, then someone else with the owner's tax ID and another email: a second candidate with a hint, and the owner's record, documents, and applications unchanged. The same two orders with the phone.
7. **Consent from the form, double opt-in (tests):** a submission with ticked purposes leaves no active grant until it is confirmed, and the consent guard refuses `ai_scoring` for that candidate; the email names the ticked purposes and repeats the submission's reference from the `202`; redeeming its link opens a portal session and grants nothing; confirming the submission there grants them with `source = 'application_form'`, the notice shown, and the link's Message-ID as `evidence_message_id`, for a new candidate and for one matched by email; a submission older than 48 hours, or a purpose whose notice changed, gets no grant; a stale notice at submission gets `409 notice-changed` and stores nothing, object included. **The link is bound to its submission:** a submission at 09:00 without purposes sends a link; a second submission at 09:30 with `ai_scoring` ticked sends no email; redeeming the 09:00 link and confirming the 09:00 submission confirms it only, and `ai_scoring` stays pending and ungranted. The portal lists the 09:30 submission with its reference, file name, answers, and `ai_scoring`, and confirming it there grants it with the session's Message-ID; another candidate's submission, or one older than 48 hours, gets `404`. **Proof of the mailbox (§7.6):** a confirmation link and a portal session issued before staff correct the candidate's `email` answer `401` on `GET …/application-submissions` and on the confirmation right after the correction, with the workers stopped, and grant, set, and release nothing; corrected back (A to B to A), the old link and session still answer `401`; a link issued after the correction opens a session that lists no submission made under the old address, and confirming one answers `404`; a correction concurrent with a confirmation (two transactions on the candidate lock) ends either with the confirmation committed under the old address before the correction, or with `401` and nothing granted, never with a grant after the correction.
8. **Per-submission records (tests):** a resubmission with another name or another phone records its own `submitted_contact` and `identity_mismatch`, and the application's `intake` lists both submissions, each with its document; a submission to an application with 5 confirmed submissions stores nothing, answers the same `202`, and increments `cap`. **Five unconfirmed submissions do not close an application:** after five forged submissions under the owner's email, the owner's own submission is stored, and confirming it works.
   **Knockout flag from confirmed submissions only (tests):**
   - *sabotage:* the owner applies and confirms without a disqualifying answer; a second submission under the owner's email with a disqualifying answer stays unconfirmed, and the application's `knockout_flagged` stays false, while staff see that submission's answers and its unconfirmed state;
   - *pre-emption, with the only link the owner gets:* someone applies first under the owner's email with a disqualifying answer and `ai_scoring` ticked; staff see the application as unconfirmed and unflagged; one hour later the owner applies to the same job without a disqualifying answer and no purpose ticked, and the 24-hour rule sends them no email. The owner redeems the only link they got, the forged submission's: the portal shows the forged submission's reference, file name, answers, and `ai_scoring` next to the owner's own submission, and the redeem confirms nothing (no grant, no flag, no release, `confirmed_at` null). The owner confirms only their own submission (the reference of their own `202`): the application is confirmed and still unflagged, `ai_scoring` is not granted, the forged submission stays pending, and the automations are released once (by the owner's resubmission, which is the application's first confirmed submission). Only an explicit confirm of the forged submission would flag the application. **Provisional profile:** the forged submission created the candidate with the forger's name, phone, and country; after the owner confirms their own submission, the candidate's `full_name`, `phone`, and `country_code` are the owner's submitted values and `provisional_fields` is empty, and a later confirmation of the forged submission changes none of them; in a second run where staff `PATCH` the `full_name` before the owner confirms, the owner's confirmation sets `phone` and `country_code` and keeps the staff `full_name`;
   - a confirmed submission with a disqualifying answer flags the application, and a later confirmed one without it does not clear the flag.
9. **Activity, retention, and automations (tests):** a public application matched to an existing candidate changes neither `last_activity_at` nor `retention_until`; confirming the submission moves both (redeeming its link alone moves neither); a later staff move of the application moves both. A first stage with a `send_candidate_email` automation sends nothing at intake: the intake's only email is the confirmation email (`RecordingEmailSender` counts one); confirming the submission enqueues it once; a submission never confirmed sends nothing, and one confirmed after staff moved its application on enqueues nothing. **Held moves (pipeline spec §7.4):** a single move and a bulk move of an unconfirmed application into a stage with a `send_candidate_email` automation write the transition and no run, queue no job, and, after the worker has run, no email exists but the confirmation email; a bulk move of one unconfirmed and one confirmed application writes runs for the confirmed one only. **Staff applications are never held (§7.6):** an application created through the staff intake has `automations_held` false and `confirmed_at` null, its first-stage automations run at creation, a move of it into a stage with a `send_candidate_email` automation writes its run, and the application response carries no unconfirmed state for it. **Confirmed after a move (§7.6):** a forged submission under the owner's email creates an unconfirmed application; staff move it to a `rejected`-category stage, and no run is written; the owner applies to the same job and confirms their own submission: the application's `confirmed_at` is set, `confirmed_after_move` is true on the card (board read), on the application response (and in its `intake`), and on `GET …/candidates/{candidate_id}/applications`, `unconfirmed` is false, the `application.submission_confirmed` audit row carries `confirmed_after_move: true`, no automation run is written, and, when ATS-004 S6 is on `main`, one `candidates_changed` event names the application. A confirmation while the application is still in its first stage leaves `confirmed_after_move` false. A staff application shows both fields false. **Confirmation against a staff application (§7.6):** staff create an application for a candidate and move it to a later stage; a public submission under the candidate's email to the same job, with a disqualifying answer and `ai_scoring` ticked, is a resubmission to it; confirming it grants `ai_scoring` and sets the submission's `confirmed_at`, and `intake` shows the submission with its answers and flag, while the application's `confirmed_at` stays null, `knockout_flagged`, `confirmed_after_move`, and `unconfirmed` stay false, no run is written, no event is recorded, and the stage is unchanged.
10. **Uploads (tests):** each accepted kind is stored with its magic-byte kind; a renamed executable, an HTML file named `.pdf`, a macro-enabled `.docm`, and an 11 MiB file are refused; no object remains after a refused or rolled-back request (A5); no object key contains PII; a file name with U+202E (RIGHT-TO-LEFT OVERRIDE), U+200B, and a control character is stored without them; a submission of a resume the candidate already has queues its new object for deletion, and after erasure and the object deletion job no object of the candidate remains.
11. **Limits (tests, on the injectable clock):** the per-IP limit answers `429` before the body is read; the per-(organization, email, IP) limit and the per-(organization, email) ceiling count every stored submission and drop the rest with the same `202`, incrementing the job's `job_intake_drops` row for `limit`; **resubmissions of a held file count:** N resubmissions of a resume the candidate already has, from one IP and then from rotating IPs, are stored up to the limit (5) and the ceiling (20) and dropped after it, and the portal's list and the `application_submissions` table grow by no more than the ceiling in the window; `GET …/jobs/{job_id}/intake-drops` returns the counts with no candidate, email, or IP; **another IP's submissions do not drop the owner's:** after five submissions under the owner's email from one IP, the owner's submission from another IP is stored and confirmable; after 20 from several IPs (the ceiling), the owner's is dropped with the same `202`, and the owner's submission after the window is stored and sends its email; at most one confirmation email per (unit, email) per 24 hours, and a submission inside that window sends none and is not confirmed by the outstanding link; `Origin` checked; **form revision:** the form is read, then the job's knockout question keeps its `id` and changes its wording, and in a second run keeps its wording and changes its `disqualifying_answer`; a submit with the old `form_revision` answers `409 form-changed`, stores no submission, document, or object, and sends nothing, a fresh form read returns another `form_revision`, and a submit with it is stored with that revision; the job `404` for a job that is not `open`, including one closed between the form read and the submit (test with the job locked).
12. Concurrency: two simultaneous applications with the same email to two jobs create one candidate and two applications; the tax ID race of §7.8, at intake and at confirmation (tests).
13. The confirmation email through `RecordingEmailSender` and Mailpit, in both locales, with the idempotency key. **Delivery address (tests):** with a candidate stored as `kate@example.com`, a submission with `Kate@Example.COM` and one with `\u{212A}ate@example.com` (KELVIN SIGN) both attach to that candidate, and the recorded recipient is `kate@example.com` byte for byte; a created candidate's confirmation goes to the normalized address; captured logs contain no submitted name, email, phone, or file name (canary test).
14. Staff reads: `intake` with its submissions, duplicate hints, and confirmation states on the application response (§7.6), the intake drops of a job (§7.6), the document list and download (§7.9), with `confirmed: false` on the document of an unconfirmed submission and `true` once it is confirmed (test), `candidate_documents::for_processing` returning confirmed documents only (test: a planted document of an unconfirmed submission is never returned, and is returned after its submission is confirmed), `PiiMasker` on `submitted_contact` and `file_name` in both editions, **duplicate hints by viewer:** with a known duplicate (two candidates sharing a phone), a viewer for whom `PiiMasker::reveals` is true sees the hint, and in the Enterprise build a `client_reviewer` of an external-client unit gets `duplicate_hints: []` on the same submission and on one without a duplicate alike (test both views), **identity mismatch by viewer:** for two submissions whose hidden name, phone, and tax ID match the candidate's in one and differ in the other, a viewer for whom `PiiMasker::reveals` is true sees `[]` and `[full_name, phone, tax_id]`, and a masked `client_reviewer` (Enterprise build) gets identical `intake` responses for both apart from IDs, times, and references, with `identity_mismatch: []` on each (test), `tax_id` on `POST`/`PATCH …/candidates` (§5.4), including the staff priority of §5.4: a tax ID held with `source = 'application'` moves to the staff target in one write (`200`, `candidate.tax_id_cleared` on the holder), and one held with `source = 'staff'` answers `409 tax-id-held` naming the holder and changes nothing (tests).
15. The candidate data provider for `candidate_documents`, `application_submissions`, and the new columns: export lists the documents with signed URLs, each with `confirmed` and `submission_confirmed_at` (test: a document of an unconfirmed submission exports `confirmed: false` and a null `submission_confirmed_at`), and the submissions without any other candidate's ID or any digest (test with a known duplicate: the export of either candidate never names the other); **knockout shape (test):** for submissions with and without a disqualifying answer, confirmed and not, the serialized answers of each submission in the assembled export, portal and staff, equal exactly `[ { "question": …, "answer": … } ]` with no other member, and no submission or application flag object (such as the staff intake's `knockout`) exists anywhere in the document, nor any `disqualifying` or `knockout_flagged` member; **every export and the old mailbox (test, run against the portal export and the staff export):** two submissions under address A, one confirmed and one not, then staff correct the address to B: the export (from a session of B, and by staff) lists neither submission, neither document, and no signed URL of their files, while the drawer still lists both; staff correct back to A, and the export (from a new session of A, and by staff) lists both again with their URLs; **portal export and its session (tests):** with the address corrected between the session's authentication and the export's candidate lock (a held transaction, no sleep), the export answers `401` with no data, no signed URL, no `privacy_requests` row, and no `export.generated` row; an export under a revoked session answers the same; erasure nulls the tax ID digest, deletes the submission and document rows, and queues each object once (test with two rows sharing one object).
16. **Proptest, zero cross-tenant access** covers `candidate_documents`, `application_submissions`, and the new operations, and the public operations with one organization's slug and another's job ID.

### S3. Job distribution and referral links (backend; full gate)

Depends on: S2. Waits for: the ADR answer to A8.

1. Migration: `referral_links` (§5.8) under forced row-level security; `applications.referral_link_id` and `application_submissions.referral_link_id`.
2. `posting_json_ld` on `PublicJob` (§7.7) and the schema.org mapping of every contract type of every pack (a test fails on an unmapped contract type).
3. The XML feed (§7.7) with its `404` equality and `Cache-Control`.
4. **Proptests:** the XML and JSON-LD round-trip and embedding properties of §7.7.
5. `referrals.create` (users only) in the role matrix, its snapshot, and `GET /v1/roles`; the operations of §7.10; one link per (job, referrer).
6. Source attribution (§7.7) in the intake of S2: a valid code sets `referral` and `referral_link_id`; an unknown code, another job's code, or a code whose referrer is deactivated, with a `utm_source`, sets `job_board`; neither sets `career_site` (tests). The referrer's list counts applications and returns no candidate data; an unconfirmed application through the link does not change the count, and confirming it adds one (test). **Attribution from the first confirmed submission (test):** a first submission with link X's code stays unconfirmed; a second submission to the same job under the same email, with link Y's code in one run and with no code in another, is confirmed: the application's `source`, `referral_link_id`, and `intake.referral` are Y's (or `career_site` with no referrer), Y's count is 1 and X's 0 (or both 0); a later confirmation of the first submission changes neither the attribution nor the counts; a staff application confirmed against with a code keeps `source = 'staff'` and counts toward no link. **Audit of the credited source (test):** the `application.submission_confirmed` row of that first confirmation carries the credited `source` and `referral_link_id` (Y's, or `career_site` and null), written in the confirmation's transaction, and holds no `source_detail`, campaign tag, or referral code; after the candidate's erasure the row still reads the same and holds no candidate data. (S2 writes `source` on this row; S3 adds `referral_link_id`.)
7. **Proptest, zero cross-tenant access** covers `referral_links` and the new operations, and the feed with one organization's slug and another unit's site.

### S4. Career site builder and public site pages (frontend)

Depends on: S1, ATS-003 S6.

1. `/settings/career-site` (permission `career_site.manage`, in the settings sub-nav): a split screen with the chat on one side and the live preview on the other. The chat sends prompts to generate and refine and lists the revision's prompt history; the preview renders the latest revision with the same block components as the public site, in a desktop frame and a 390-pixel mobile frame switched by a toggle, using container queries so the frame width, not the window, decides the layout.
2. Theme controls: mode, brand color, font pair, and logo URL, saved as a manual revision; when the API's palette has `adjusted: true`, the control shows the requested and the applied color and says that the color was adjusted to meet contrast rules. Block texts and order can be edited by hand and saved as a revision.
3. Publish: an explicit "Publish" button with a confirmation that names the public address; the slug is asked for on the first publish; a `409 career-site-conflict` shows who changed what and reloads. The revision history lists every revision with its prompt, status, and time, with "Publish this version" and "Roll back".
4. The public site at `/careers/{organization_slug}/{career_site_slug}`, outside the app shell: every block type, the site's `theme_mode` and palette as CSS custom properties from the API (never a hard-coded color), the open roles board with country and department filters and links to job pages, texts rendered only as text, `lang` set to the site's language, and the translated not-found page for every `404`. `/careers/{organization_slug}` lists the published sites.
5. The job editor's department field (§5.2).
6. Playwright E2E (`frontend/e2e/career-site-builder.spec.ts`) against the fake LLM provider: generate a site from a prompt, refine it with "Move open roles right below the hero" and see the board move in the preview, switch to the mobile frame, publish, open the public site as an anonymous visitor on a desktop and a mobile viewport and see the board right after the hero with an open job, publish the first revision again (rollback) and see the board last; a brand color with low contrast shows the adjustment. Zero console errors. In `en-US` and `pt-BR`, Light and Dark for the app pages.

### S5. Fast Apply pages, themed job pages, intake details, and referrals (frontend)

Depends on: S3, S4, ATS-004 S4.

1. The public job page (ATS-003 S6) takes its site's theme and header when the job's unit has a published site, writes `posting_json_ld` as in §7.7, and keeps `ref` and `utm_source` for the form.
2. The apply form at `/careers/{organization_slug}/jobs/{job_id}/apply`: name, email, optional phone with country, the resume field (`accept` PDF, DOCX, JPEG, PNG; on a phone it offers the camera), the knockout questions as yes-or-no choices, the optional tax ID where offered, and the consent bar: the privacy notice summary with a link to its full text, and one unticked choice per purpose with its notice. Client-side checks mirror the API's; server errors are translated. On `409 form-changed` the form reloads the questions, keeps the other fields and the file, clears the answers, and asks the person to answer the changed questions again. A confirmation page on `202` with the submission's reference and the fixed text of §7.6 (a link is on its way; confirm the application with this reference; if no email arrives within an hour, apply again later or open the privacy portal). The form's language follows the page locale.
   The privacy portal (ATS-002) gains "Applications to confirm": the unconfirmed submissions of §7.6, the one of the link that opened the session first, each with its reference, job, submitted time, file name (rendered as plain text, marked as the submitter's input), knockout answers, and ticked purposes, and a Confirm button; the linked submission, when `linked_submission_id` is set, is shown first. Opening a confirmation link lands on this list and confirms nothing by itself.
3. The application drawer (ATS-004 S4) shows the intake details: source and referrer, the knockout answers with a "Knockout answer" flag that never hides or moves the card, each submission with its submitted values, knockout answers, identity mismatch, duplicate hints linking to the other candidates, privacy notice version, confirmation state, and resume with download; an application of the public intake whose submissions are all unconfirmed carries an "Unconfirmed" badge (never an application created by staff, §7.6) in the drawer and on its card, read from the card's and the application's `unconfirmed`; an application with `confirmed_after_move` carries a "Confirmed after it was moved" badge on its card and a notice with its current stage in the drawer; the candidate page lists every application and document, and a document whose submission is unconfirmed carries an "Unconfirmed" marker (the `confirmed` member of §7.9), so a planted file never looks like the candidate's own. The job's pipeline board shows the count of dropped submissions by reason when there is one.
4. `/referrals` (permission `referrals.create`): the caller's links with copy buttons and counts; "Get referral link" on an open job.
5. Playwright E2E (`frontend/e2e/fast-apply.spec.ts`): on a mobile viewport, an anonymous visitor opens a job from the published site and completes the form with a JPEG photo resume in under 60 seconds of test time, ticks no consent, and sees the confirmation; the job page holds one `JobPosting` JSON-LD whose title, pay, and location match the job; the same email applies to a second job from a referral link; the Mailpit confirmation arrives, and before its link is opened the recruiter sees both applications as unconfirmed, with the "Unconfirmed" badge on each card of both job boards and in the drawer; after the applicant confirms through the link and the portal, the recruiter sees one candidate with two confirmed applications, two resumes, the referrer, and the knockout flag. Zero console errors.
6. Playwright E2E (`frontend/e2e/career-site-journey.spec.ts`), the epic's verification journey in one run: generate, refine, publish, desktop and mobile rendering, the JSON-LD, the photo-resume apply in under 60 seconds, cross-job deduplication, and the rollback, with zero console errors. Both E2E files run in `en-US` and `pt-BR`, Light and Dark for the app pages.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. A new dependency (A4, A8) goes to the CTO before it lands.

- `proptest`: block document injection and round trip, the contrast resolver (S1); E.164 idempotence and identity resolution (S2); XML and JSON-LD round trip and embedding (S3).
- Playwright E2E per §9 S4 and S5, against the deterministic fake LLM provider, Mailpit, and the test object store, with no real keys or accounts.

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-005 S1 | Career site builder API: immutable revisions, the validated block document and theme tokens, the WCAG AA contrast resolver, AI generation and refinement through the LLM gateway, publish and one-click rollback, the public career site and open roles board with country and department filters, `career_site.manage` | `cargo test -p ats-core -p ats-api` (block injection and round-trip proptest, contrast proptest, publish races, public `404` equality, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-005 S2 | Fast Apply and identity resolution: the public application form and endpoint with magic-byte resume upload, knockout answers and flags, the Country Pack consent bar confirmed explicitly in the portal from the emailed link, no enumeration, rate limits, `upsert_candidate_identity` attaching by email and flagging tax ID and E.164 phone duplicates without overwriting or losing resumes, per-submission intake records, candidate documents | `cargo test -p ats-core -p ats-api -p ats-workers` (E.164 and identity proptests, identity squatting, intake transaction and concurrency, uploads, double opt-in, no-enumeration of response and email, Mailpit, erasure provider, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-005 S3 | Job distribution and referral links: `JobPosting` JSON-LD, the XML job feed, source attribution, `referrals.create` | `cargo test -p ats-core -p ats-api` (XML and JSON-LD round-trip proptests, feed `404` equality, referral attribution, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-005 S4 | Career site builder with chat, live desktop and mobile preview, theme controls, publish and rollback, and the public career site | `frontend/e2e/career-site-builder.spec.ts` | Full (UI) |
| ATS-005 S5 | Fast Apply form with photo resume, themed job page with JSON-LD, intake details in the application drawer, referral links page, and the epic's verification journey | `frontend/e2e/fast-apply.spec.ts`, `frontend/e2e/career-site-journey.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

**Q1. Deduplication by tax ID and phone. Decided: A (Board, 2026-12-05).** The epic asks for `upsert_candidate_identity` "deduplicating across jobs by normalized tax ID, email, or E.164 phone". A public form cannot prove who owns a tax ID or a phone number: attaching on them lets a person who applies first with someone else's tax ID own that person's later applications and resumes, and read them through the portal of their own email (adversarial pass on revision 1).

- **A (decided; this spec):** the email attaches automatically, and the submitter gets nothing from the matched record until they prove the address (§7.6). A tax ID or phone shared with another candidate is detected on every submission and shown to staff as a duplicate hint. The staff merge of the two records is Phase 2 (§12).
- B (not chosen): A, plus a staff action in v1 that moves an application to the hinted candidate.
- C (not chosen): attach on all three keys as the epic wrote it, which keeps the identity squatting above.

**Deviation from the epic text.** With A, v1 does not merge two candidate records that share a tax ID or a phone: it detects and shows them, and staff merging is Phase 2 (§12). This is the one part of the epic's deduplication criterion that v1 does not deliver.

Every other acceptance criterion of the epic is in a slice. The Enterprise items of the license scope (custom domains, multi-locale sync) are not acceptance criteria and move to Phase 2, as the Board decided for custom domains in ATS-001 (Q4); this is reported on the epic issue.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The first unauthenticated write of tenant data: the transaction type of the public application intake, what it may write, and how a route gets it; and the confirmation that grants pending consents. | A `PublicIntakeTx` like ADR 0005 §2's `PublicReadTx` (slug resolved by a named system-scope lookup, `talvoro.organization_id` set, row-level security on) with a `pub(crate)` constructor, accepted only by the intake functions of `candidates::identity`, the pipeline intake (with its first-stage automations held), `candidate_documents`, `application_submissions`, `job_intake_drops`, `object_deletions`, the `application_confirmation` row of `portal_links`, the confirmation email's outbox row, the rate-limit counters of A9, and `audit_logs`. The intake writes no consent, enqueues no automation, stores no tax ID on a candidate, and sets no application flag: confirming a submission does all four, in a `PortalContext` transaction of the portal confirmation operation (§7.6), an explicit act in a session opened by a link sent to the address. The redeem path only opens the session. | S2 |
| A2 | The lock order of an intake with identity resolution: how two concurrent submissions with the same key serialize before a candidate row exists, and how that fits ADR 0004 §1 (candidate first) and the pipeline spec's order (candidate, application, job `FOR SHARE`). | **Intake:** a transaction-scoped advisory lock on the digest of the normalized email, then the candidate row, then the job `FOR SHARE`, then the application (the intake stores no tax ID on a candidate, so it needs no tax ID lock). **Confirmation:** when the submission carries a tax ID digest to store, an advisory lock on that digest, then the candidate row, then the application row, so two confirmations of the same new tax ID serialize and exactly one stores it. A staff tax ID write takes the same digest lock before the two candidate rows, in ascending ID order. | S2 |
| A3 | The tax ID digest and the form revision key: algorithm, key source and per-organization derivation, and rotation. | HMAC-SHA-256 under a key derived per organization from a new secret (`IDENTITY_DIGEST_KEY`), with a separate derivation label for `form_revision` (§7.6) so neither key can stand in for the other; startup refuses a missing key when any digest exists; rotation is a documented re-key job, out of this epic. | S2 |
| A4 | E.164 normalization: a dependency (`phonenumber`, MIT or Apache-2.0) or an in-repo normalizer with calling codes and trunk prefixes in `countries.tsv`. | The dependency, if `cargo deny` accepts it and it builds without OpenSSL; otherwise the in-repo normalizer. | S2 |
| A5 | The upload path: multipart parsing and the 11 MiB body limit on one route, writing the object before the transaction, the object key layout, and deleting an object whose transaction rolled back. | The object is written under a random key before the transaction; a row in an orphan outbox written outside the transaction and deleted by the intake's commit, swept by a job after one hour. A committed intake that does not reference its object (a resume the candidate already has, a dropped submission) queues it in `object_deletions` in the same transaction. | S2 |
| A6 | The block document's single source of truth: Rust types from which the validator, the gateway's JSON Schema, and the OpenAPI schema are all derived, and how the frontend's types follow. | `utoipa`-derived schemas from the Rust types; a test that the gateway schema and the OpenAPI component agree. | S1 |
| A7 | Publish serialization: what row a publish locks, and the database invariant for one published revision per unit. | The business unit row locked `FOR UPDATE` by publish and slug changes; the partial unique index as the backstop. | S1 |
| A8 | XML and JSON-LD serialization: a writer dependency or in-repo escaping, and the conforming parser the round-trip test uses (a dev-dependency). Whether search engines need a server-rendered page beyond the SPA's JSON-LD (ADR 0001). | In-repo escaping for the writer and `quick-xml` (MIT) as a dev-dependency for the test; JSON-LD written by the SPA, which Google reads from rendered pages, with no change to ADR 0001. | S3 |
| A9 | Public rate limits: the keys and windows of the intake limits on the counters of ADR 0003 §2. | Their own key prefixes, SHA-256 of `(organization, email, IP)`, of `(organization, email)`, and of the IP, never in clear. The per-IP limit runs before the body is read; the per-(organization, email, IP) limit and the per-(organization, email) ceiling run inside the intake transaction, count every submission the intake stores (a resubmission of a resume the candidate already has included), and never answer `429`; a dropped submission increments `job_intake_drops`; one confirmation email per (unit, email) per 24 hours. | S2 |
| A10 | The public career site's content security policy for images: which hosts `img-src` allows for `logo_url`, or whether the logo is fetched and served by Talvoro. | `img-src` allows `'self'` and `https:` on the public site pages only, with `referrerpolicy="no-referrer"`; proxying or uploading the logo is Phase 2 (§12). | S1 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | A career site belongs to a business unit, so each client of an RPO agency gets its own site and theme, at `/careers/{organization_slug}/{career_site_slug}`. |
| P2 | The model writes a whole block document each time, never HTML and never a patch; the server validates every document the same way, whoever wrote it. Every step is an immutable revision, so any earlier one can be published again. |
| P3 | A site has no link to anywhere else and no free URL other than the logo, so a prompt cannot turn it into a phishing page. |
| P4 | Consent choices ticked on the form are pending until the person explicitly confirms that submission in a portal session opened by a link sent to the address (double opt-in), after seeing its reference, file, answers, and purposes. Only then are they granted, with the Message-ID of the link that opened the session as evidence, for a new candidate and for one matched by email alike. Redeeming a link confirms nothing by itself, so a person's click never confirms a submission somebody else made under their address. |
| P5 | A disqualifying knockout answer in a confirmed submission flags the application; it never moves, hides, or rejects it. A person decides. An unconfirmed submission's answers are shown to staff but never flag the application, so nobody can flag another person's application from a public form. |
| P6 | Identity resolution never overwrites a stored identity field from a public form, and records every difference for staff on the submission that sent it, because the form is unauthenticated. |
| P7 | Every resume is kept, per submission; an identical file is stored once. |
| P8 | The tax ID is optional, offered only where the Country Pack says it is customary at application (Brazil's CPF in this epic), and stored only as a keyed digest. |
| P9 | Neither the public response to an application nor its confirmation email reveals whether the person was already known. |
| P10 | Only the email attaches a public application to an existing candidate. A tax ID or phone shared with another candidate is shown to staff as a duplicate hint and never acted on, because a public form cannot prove who owns them (§11.1 Q1). |
| P11 | The intake limits never answer differently, and the form sends at most one confirmation email per address and unit per day and no automation email before confirmation (from the intake or from a staff move), so the form can be used neither to lock a person out with an error nor to send repeated mail to any address. The limit that stops one sender is keyed on (organization, email, IP), so one sender cannot use up a person's allowance, and only confirmed submissions count toward an application's cap, so forged submissions never close it. **The remaining cost, stated openly:** someone who sends 20 submissions in an hour under a person's email from several IPs makes that person's own submission be dropped until the hour ends. The confirmation page therefore always tells the person what to do when no email arrives, and staff see a count of dropped submissions per job. A CAPTCHA is Phase 2. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `jobs::public` (`list_open`, `get_open`), `PublicReadTx`, `organizations::public_id_by_slug`, `jobs::accepts_applications` with the `FOR SHARE` intake contract, `jobs.approve` in the role matrix | ATS-003 S3 | S1 (public reads and filters), S2 (intake), S4 and S5 E2E (an open job, approved in setup) |
| The public job pages `/careers/{organization_slug}` and `/careers/{organization_slug}/jobs/{job_id}` | ATS-003 S6 | S4, S5 |
| The fake provider's `respond_for_marker` | ATS-003 S4 | S1 criterion 5 |
| `applications` and `stage_transitions` with `source` and the principal `CHECK`, the pipeline intake function (first stage, first transition, automations enqueued, or held for a public application and enqueued by a later call), `application-exists`, `GET …/candidates/{candidate_id}/applications` | ATS-004 S1 | S2 |
| `unconfirmed` and `confirmed_after_move` on the card, the application response, and `GET …/candidates/{candidate_id}/applications` (pipeline spec §7.3, on `main`), served from the row by ATS-004 S1 | ATS-004 S1 | S2 criterion 9, S5 criterion 3 |
| `pipeline::events::record` and the kind `candidates_changed` (pipeline spec §7.10) | ATS-004 S6; when it is not on `main` yet, S2 records no event and whichever of the two slices merges second adds the call and its test | S2 criterion 9 |
| Stage-entry automation runs, the release of a held intake writing them, and **a held application's moves enqueue nothing** (pipeline spec §7.4) | ATS-004 S2 | S2 criterion 9 |
| ADR 0008 as frozen at `062834248faf4fe0d7503b34f4a88c04f896b6b0` (pull request #67): the lock order and the held intake and release | ADR 0008 | S2 |
| A unit permission never granted to an API key (`scorecards.read_all`) | ATS-004 S3, or S1 here, whichever lands first | S1, S3 |
| The application drawer | ATS-004 S4 | S5 |
| `email_sha256` on `portal_links` and `portal_sessions`, the digest check on redeem and authenticate (`401`), and the deletion of a candidate's links and sessions when staff change its email | ATS-002 follow-up `talvoro-gil`; whichever of it and S2 merges second reuses the column and the check, and the first adds them | S2 (§5.9, §7.6 Proof of the mailbox, criterion 7) |
| `PiiMasker::reveals(viewer, business_unit, fields)` with a `false` default (pipeline spec §7.11) | ATS-004 S7 (`talvoro-dhd`); when it is not on `main` yet, S2 adds it with the same signature and default, and ATS-004 S7 reuses it | S2 (duplicate hints, criterion 14) |
| The `object_deletions` outbox, the providers' erase, and `privacy.delete_objects` | ATS-002 S7 | S2 criteria 10 and 15 |

Already on `main`: `ObjectStore` with magic-byte validation and signed URLs, the LLM gateway with structured output and the fake provider, `EmailSender` with Mailpit (ATS-000); `AuthContext`, `TenantTx`, the role matrix, `PiiMasker`, the counters of ADR 0003 §2, the person tax ID rules of the Country Packs (ATS-001); `candidates`, the consent ledger, the portal links and their redeem path, the privacy notices and profiles, `audit_logs`, the candidate data provider registry and export (ATS-002 S1 to S6); `jobs` with knockout questions and the job editor (ATS-003 S1, S2, S5).

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- **Enterprise:** custom white-label domains per business unit (TLS certificates and a hosting environment, ATS-001 Q4), and automatic multi-locale sync of a site per Country Pack.
- Unpublishing a site without publishing another revision; scheduled publishing.
- The legal guardrail on career site texts.
- Logo upload (instead of a URL), uploaded fonts, more block types, and images in blocks.
- HEIC photos, multi-page photo resumes, and resume parsing (ATS-006).
- Posting to job board APIs behind a `JobBoardPublisher` trait, a sitemap, and per-board feeds.
- A CAPTCHA or proof-of-work on the form, beyond the honeypot and rate limits.
- **Staff merge of two candidate records**, including the candidates a duplicate hint names. **This is a deviation from the epic text** (Board, §11.1 Q1): the epic's criterion "deduplicating across jobs by normalized tax ID, email, or E.164 phone" is delivered in v1 by attaching on the email and by detecting and showing tax ID and phone duplicates to staff; merging the two records is the one part of it that v1 does not deliver.
- Splitting candidates, and storing a tax ID given for a matched candidate after the candidate proves it in the portal.
- Deleting unconfirmed submissions and their documents after 48 hours (in v1 they stay, shown to staff as unconfirmed, and erasure removes them).
- Referral link revocation, rewards, and referral reports.
- Conversion analytics of the career site and the form.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Career site and applications" section.

- **Career site**: a business unit's public site at `/careers/{organization_slug}/{career_site_slug}`, built from a block document.
- **Career site revision**: one immutable version of a career site's block document, `draft`, `published`, or `archived`; publishing an earlier one is a rollback.
- **Block document**: the typed JSON of a career site: theme tokens and an ordered list of blocks. It holds no HTML, script, or link.
- **Block**: one section of a career site, of one of eight types (`hero`, `stats_strip`, `culture_values`, `benefits_grid`, `team_testimonials`, `open_roles_board`, `faq_accordion`, `cta_banner`).
- **Theme tokens**: a career site's `theme_mode`, `brand_primary_color`, `font_pair`, and `logo_url`.
- **Contrast resolver**: the function that adjusts a brand color until it meets WCAG AA (4.5:1) against the site's surface.
- **Open roles board**: the block that lists the unit's open jobs, with country and department filters.
- **Fast Apply**: the public application form: name, contact, resume, knockout answers, and the consent bar, with no account.
- **Consent bar**: the part of the form that shows the controller's privacy notice and offers each consent purpose, unticked.
- **Identity resolution**: matching a public application to the existing candidate of the unit with the same email, and flagging other candidates with the same tax ID or phone as duplicate hints, without overwriting stored fields (`upsert_candidate_identity`).
- **Identity mismatch**: the fields a submission sent that differ from the matched candidate's stored values, shown to staff.
- **Duplicate hint**: another candidate of the unit that shares a submission's tax ID or phone, shown to staff; never merged or changed automatically.
- **Application submission**: one public submission of the application form: its resume, answers, contact, identity checks, and pending consent choices.
- **Confirming a submission**: the person's explicit confirmation of one submission in a privacy portal session opened by a link sent to the address, after seeing its reference and content; redeeming a link alone confirms nothing; it grants the submission's ticked consent purposes and starts its first-stage automations.
- **Submission reference**: the short random code a public application shows on its confirmation page and repeats in its confirmation email, so the person can recognize their own submission; never a lookup key.
- **Dropped submission**: a public submission that stores nothing because it went over an intake limit or went to an application that already has 5 confirmed submissions; staff see only a count per job.
- **Candidate document**: a stored file about a candidate, such as a resume, kept per submission.
- **Confirmed after move**: the mark on an application of the public intake whose first confirmation came after staff had moved it out of its first stage, so staff notice it; it never moves the application.
- **Knockout flag**: the mark on an application with a disqualifying knockout answer in a confirmed submission; it never moves or rejects the application.
- **Provisional profile field**: a name, phone, or country that a public submission set when it created the candidate; the candidate's first confirmed submission sets it from its own values, and a staff edit makes it staff-set.
- **Form revision**: a keyed digest of a job's knockout questions, wording and polarity included, that a submission must match so no answer is recorded against a question that changed.
- **Application source**: how an application arrived: `staff`, `career_site`, `job_board`, or `referral`.
- **Job feed**: the XML list of an organization's open jobs that job boards read.
- **`JobPosting` JSON-LD**: the structured data on a public job page that search engines read.
- **Referral link**: an employee's personal link to an open job that attributes applications to them.
