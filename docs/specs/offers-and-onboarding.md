# Offer Management with Approval Gates, and Country Pack Digital Onboarding with Document Checks

- **Status:** Draft (revision 8: the candidate export reads the immutable provenance of an offer (the address of its first send) and of a document (the address its upload credential was issued to), never the delivery binding a resend rewrites, and marks its section `partial` when it leaves something out (§5.1, §5.6, §7.13); every terminal outcome of a document check writes one result-neutral `onboarding.document_checked`, the alert's row is erased and writes no audit event, and a staff acceptance writes the same `onboarding.item_accepted` whatever the check (§7.8, §7.11, §7.12, §7.13); erasure clears every stored copy of the offer snapshot digest (§5.1, §5.2, §7.13); an accept always adds 1 to the application's new `revision`, which every staff move compares (§7.7, §7.15). Revision 7: approval, acceptance, and the receipt bind one canonical offer snapshot, the letter and every displayed term (§7.5); `onboarding.document_checked` holds IDs only (§7.12). Revision 6: the candidate export lists an offer only once it was sent (§7.13); erasure deletes a checklist's item rows (§7.13); the upload confirmation verifies the onboarding link again (§7.10); S1 and S3 wait for the portal follow-up `talvoro-gil` (§9, §11.4). Revision 5: the candidate export lists an onboarding document's file URL only while the checklist is bound to the candidate's current address (§7.13); automated onboarding emails carry a link only while the address the invitation was last sent to is the current one (`invitation_sent_to_sha256`, §7.8); the signature records the disclosure's Country Pack and the render verifies its hash (§7.7); the first staff acceptance of an item needs every question answered (§7.11). Revision 4: a correction of the candidate's address raises the version of every link that can still work and ends queued mail, the signer's trust level and its attribution (§7.6, P14, §11.1 Q1), an API key submission bound to the key's creator for the separation of duties (§7.3), an accepted offer not live (§7.15), and email digests cleared on erasure for every status (§7.13). Revision 3: a live offer and a move to `rejected` exclude each other, `409 offer-live` (§7.15, P13); `GET /v1/me/offer-approvals` and the approval emails read the unit access held now; erasure clears approval comments, re-upload notes, and checklist answers, is never rolled back by the offer constraints (`erased_at`), and withdraws a live offer (§7.13, P15); identity document uploads use a durable upload intent (§7.10); offer and onboarding links and candidate emails are bound to the candidate's current address (§7.6, P14); the signature records the disclosure version and locale (§7.7); the two foreign-language examples described in English; §11.1 states the edition split of onboarding). Slices S1 to S6 are ready to file once this spec is merged. S1 builds on ATS-003 S3 (the openings state machine and `jobs::openings::fill`) and ATS-004 S1 (`applications` and the stage move function), neither on `main` yet; S3 builds on the tax ID digest of ATS-005 S2; S5 builds on the application drawer of ATS-004 S4 (§11.4). The slices build on the architecture decisions A1 to A6 (§11.2), which the CTO answers in an ADR before S1's own code starts; S1 needs A1 only.
- **Edition:** offers are Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`). Digital onboarding (the Country Pack checklists, the onboarding room, and the document checks) is an Enterprise Edition feature behind a seam in `Extensions`, implemented in `crates/ats-ee` (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-015. Depends on ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005: jobs, openings, the filled state), ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008: applications, stage moves, the transactional enqueue and the claim pattern of queued sends), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004: candidates, erasure, export, `audit_logs`), ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003: tenancy, roles, `Extensions`, Country Packs and tax IDs), and ATS-000 (`docs/specs/shared-core-infrastructure.md`: object storage, email, the Underway worker).

## 1. Why

The last step of a hire is where most systems hand the process back to email and spreadsheets: an offer drafted in a word processor, approved in a chat thread, sent as an attachment, signed on paper, and followed by weeks of "please send a better photo of your ID". In a global company the documents also change with the country: a US employee completes a Form W-4 and proves identity and work authorization for Form I-9, a US contractor completes a Form W-9, a Brazilian CLT employee brings the digital work card (CTPS Digital) and an occupational health certificate (ASO), a Brazilian PJ contractor brings the company's CNPJ registration, and an EU employee from outside the EU/EEA brings a residence and work permit.

Talvoro closes that loop:

- a recruiter drafts an **offer** with multi-currency pay and a letter in the job's language; it cannot reach the candidate until **every named approver** has signed off on that exact version (the **dispatch lock**);
- the candidate opens the offer from a private link, reads the letter, and **accepts it with an electronic signature** or declines it;
- the acceptance, in one transaction, **fills the job opening** (and the job when it was the last), moves the application to the `hired` stage, and, in the Enterprise Edition, **launches the onboarding room**;
- the onboarding room asks for exactly the documents the job's **Country Pack** requires for its contract type, and every upload is **checked at once** for readability, document type, and the candidate's tax ID, so a blurry photo or the wrong document is caught while the candidate is still on the page, not a week later by a person. A check never rejects anything on its own: a person accepts every document.

## 2. Scope

1. **Offers (CE).** `job_offers` with the statuses `draft` → `pending_approver` → `approved` → `sent_to_candidate` → `accepted` or `declined`, plus `withdrawn`; multi-currency pay in minor units; a plain-text offer letter in the job's language, rendered from a Country Pack template with placeholders and frozen at submission; one live offer per application, reserving one job opening.
2. **Approval gate and dispatch lock (CE).** 1 to 3 named approvers with the new `offers.approve` permission, each signing off on the submitted revision; separation of duties as for jobs; an offer is sent only from `approved`, enforced by conditional updates and database constraints and proven by a property test.
3. **Candidate offer page and e-sign acceptance (CE).** A private link per offer; the candidate reads the letter and the terms, accepts with a typed-name electronic signature bound to the letter's hash, or declines with a reason.
4. **Atomic acceptance (CE, launch EE).** Accepting fills the reserved opening through `jobs::openings::fill` (so the job becomes `filled` when it was the last open opening), moves the application to the `hired` stage, and launches the onboarding room through the onboarding seam, all in one transaction.
5. **Country Pack onboarding checklists (EE).** Declarative checklists per pack and contract type for `us`, `eu`, `br`, and `generic`, with yes-or-no questions that make items conditional, and a declared person tax ID where the pack has one.
6. **Onboarding room (EE).** The candidate's private page to answer the questions, declare the tax ID, and upload one document per item; staff review, accept, or ask for a new upload; the checklist is `completed` when every required item is accepted.
7. **`validate_onboarding_docs_job` (EE).** Each upload is read by an `OcrEngine` (a deterministic fixture engine for tests and one real, local adapter) and checked for readability, document type, and, where the item requires it, the declared tax ID; a failed check alerts the candidate at once in the room and by email.
8. **Frontend (CE and EE).** Offers on the application drawer and an offers list with the approval actions; the candidate offer page; the onboarding room; the staff onboarding review; in `en-US` and `pt-BR`, Light and Dark.

## 3. Out of scope

- **HRIS and payroll export (EE).** Named in the epic's license scope but not in its deliverables or verification gate: Phase 2 (§12).
- **Form W-2.** A W-2 is the annual wage statement an employer issues after the year ends, not a document a new hire provides, so no US checklist asks for it. The US checklists cover W-4, I-9, and W-9 (§6.2).
- **Employer-side legal steps:** Form I-9 Section 2 (the employer's examination of documents), E-Verify, US state withholding forms, and Brazil's eSocial admission event (S-2200). Talvoro collects the new hire's documents; it does not file anything (§12).
- **Third-party e-signature providers** (DocuSign, Clicksign, and others) and advanced or qualified signatures (eIDAS AES or QES, ICP-Brasil). v1 records a simple electronic signature natively (§7.7, P6).
- **Exchange rates.** An offer in a currency different from the job's salary range is not converted; approvers see that the two cannot be compared (§7.4).
- **Offer letter PDFs and reusable letter templates per business unit.** The letter is plain text rendered on the page and in the receipt email (§7.5).
- **Ordered or rule-based approval chains** (for example "finance after the hiring manager", or "a second approver above an amount"), delegation, and reminders.
- **Rescinding an accepted offer, counter-offers, and negotiation rounds.** A hire that falls through is handled with the ATS-003 opening reopen (job requisitions spec §7.5) and the onboarding cancel (§7.11).
- **OCR of PDF files and HEIC photos.** The real OCR adapter reads PNG and JPEG; a PDF upload goes to a person without an automatic check (§7.12, §12).
- **Onboarding tasks that are not documents** (equipment, accounts, a buddy) and staff-side onboarding checklists.
- **Signed webhooks** (`offer.approval_requested`): ATS-014 adds them on top of this epic's `audit_logs` actions.
- **Offer dashboards** (ATS-016), which read `job_offers`.

## 4. Conventions for every slice

Everything in §4 of the shared core, multi-tenant, consent and privacy, job requisitions, and pipeline specs applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext` (or a context type of A3 for the candidate's pages), the guarded `TenantTx` of ADR 0007 §1 for every write, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `JobOfferId`, `OfferApprovalId`, `OfferEmailId`, `OnboardingChecklistId`, `OnboardingItemId`, and `OnboardingDocumentId` are distinct newtypes over UUID.
- **Business-unit-owned.** Offers and checklists belong to the application's business unit and live under `/v1/business-units/{business_unit_id}/…` (`…` below). Repository functions take `(&mut TenantTx, BusinessUnitId, …)` and filter on both columns (REL-01). Composite foreign keys bind each row to its job, application, and candidate, as in the pipeline spec §4.
- **One lock order** extends ADR 0008 §3: **candidate row, application row, offer row, checklist row, job row, opening row, stage row** (A1). Every operation of this epic that touches a candidate's data locks the candidate first and checks `anonymized_at` under that lock. The pipeline move function takes its place in this order too: it reads the application's live offers after it locks the application `FOR UPDATE` and before it locks the target stage (§7.15), so a move to `rejected` and an offer write serialize on the application row.
- **Money** follows the job requisitions spec §4: integer minor units of an ISO 4217 currency from the committed table, never floating point.
- **Country rules live in the packs** (REL-06). Offer letter templates, the e-signature disclosure, candidate email templates, onboarding checklists, document markers, and their test vectors live in `crates/ats-core/src/country_packs/<id>/`, the only place outside the locale bundles where Portuguese and other non-English text is allowed (`CLAUDE.md` §1). The Enterprise implementation in `ats-ee` reads the checklist data; it holds no non-English text itself (A4).
- **Sensitive data.** Offer pay, the letter, the signature evidence, uploaded documents, check outcomes, and declared tax IDs never appear in logs, metric labels, Problem Details, `audit_logs` details, or job payloads; job payloads carry IDs only. A person tax ID is never stored: only its kind and the keyed digest of ATS-005 (A6). The text an `OcrEngine` reads is never stored, logged, or returned; only the outcome codes are kept (§7.12).
- **Staff free text** (the letter body, additional terms, approval comments, re-upload notes) and **candidate free text** (the decline note) follow the same rule.
- **Candidate-facing text** (the letter, emails, the e-signature disclosure, outcome messages) is in the candidate's `locale` (`en-US` or `pt-BR`), except the letter, which is in the job's `language` like every other text of the job.
- **JSON columns** are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `offer-not-ready` | 422 | Submitting an offer that is incomplete or invalid. The `errors` array lists every problem with a `pointer` and a `code` (for example `/approver_user_ids` `offer.approvers_required`, `/letter_body` `offer.placeholder_without_value`). |
| `offer-state-conflict` | 409 | The operation is not allowed in the offer's current status, or a racing operation changed it first. `detail` names the current status. |
| `not-an-approver` | 403 | Approving or rejecting an offer revision the caller is not a pending approver of. |
| `offer-expired` | 409 | Accepting an offer after its `expires_at`. |
| `offer-exists` | 409 | A second live offer for the application. The body carries the existing `offer_id`. |
| `offer-live` | 409 | A move of an application to a `rejected`-category stage while it has a live offer in `pending_approver`, `approved`, or `sent_to_candidate` (§7.15). The body carries the `offer_id`; for a bulk move, every refused item with its `offer_id`. |
| `onboarding-state-conflict` | 409 | An onboarding operation not allowed in the checklist's or the item's current status. |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `job-state-conflict` (a job or opening operation refused because a live offer holds the opening, §7.14), `self-approval-not-allowed`, `candidate-anonymized`, `enterprise-feature` (every onboarding operation in the Community build), `invalid-token` (as on `main`, for the candidate's links), `rate-limited`, `payload-too-large`, `unsupported-media-type` where the storage layer already answers it, `csrf-rejected`.

## 5. Data model

Column lists are the product contract. The ADR may add technical columns. Every table below is tenant-owned under forced row-level security.

### 5.1 `job_offers` (CE, S1; dispatch and answer columns S2)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id` | uuid | Foreign keys; composite foreign key to `applications`. |
| `candidate_id` | uuid | Composite foreign key to `candidates`; the application's candidate. Never cascades a delete. |
| `job_opening_id` | uuid | The opening the offer reserves; composite foreign key `(organization_id, business_unit_id, job_id, job_opening_id)` to `job_openings`. |
| `status` | text | `draft`, `pending_approver`, `approved`, `sent_to_candidate`, `accepted`, `declined`, or `withdrawn` (§7.3). Default `draft`. |
| `revision` | integer | Starts at 1; each submission after the first adds 1. Approvals belong to one revision. |
| `contract_type` | text | A contract type ID of the pack of the job's `location_country_code` (job requisitions spec §6.1). Defaults to the job's. |
| `start_date` | date | Required to submit; not before the submission date. |
| `currency` | text | ISO 4217 code from the committed table. Defaults to the job's currency; may differ. |
| `base_salary_cents` | bigint | Minor units, `1 ≤ value ≤ 100,000,000,000`. Required to submit. |
| `salary_period` | text | `year`, `month`, `week`, `day`, or `hour`. |
| `sign_on_bonus_cents`, `variable_pay_target_cents` | bigint, nullable | Minor units of `currency`, `1` to `100,000,000,000`. The variable pay target is per year. |
| `additional_terms` | text | Plain text, at most 5,000 characters (benefits, equity, other terms). Default empty. Staff free text. |
| `letter_body` | text | Plain text with placeholders (§7.5), at most 20,000 characters. Defaults to the pack template in the job's language. Staff free text. |
| `rendered_letter` | text, nullable | The letter with every placeholder filled, written at submission (§7.5). Null in `draft`. |
| `terms_snapshot` | jsonb, nullable | The displayed terms frozen at submission (§7.5, **The offer snapshot**). Written and cleared with `rendered_letter`. |
| `letter_sha256` | bytea, nullable | SHA-256 of the canonical offer snapshot (§7.5): the rendered letter and every displayed term, not the letter alone. Set and cleared with `rendered_letter`, and cleared to null on erasure (§7.13). |
| `approver_user_ids` | uuid[] | 1 to 3 distinct users (§7.3). Required to submit. |
| `submitted_by` | jsonb, nullable | The principal of the latest submission, `{ kind: "user" \| "api_key", id, created_by? }`; for an `api_key`, `created_by` is the key's creating user (`api_keys.created_by`, ADR 0003), recorded at submit for the separation of duties (§7.3). |
| `submitted_at`, `approved_at` | timestamptz, nullable | `approved_at` is set when the last approver of the current revision approves, and cleared when the offer returns to `draft`. |
| `expires_in_days` | smallint | 1 to 30, default 7; the answer window counted from the send. |
| `sent_at`, `expires_at` | timestamptz, nullable | Set by the send (S2); `expires_at` is moved by a resend (§7.6). |
| `link_version` | integer | Starts at 0; the send sets 1, and each resend and each correction of the candidate's address adds 1 (§7.6), which ends every older link. |
| `answered_at` | timestamptz, nullable | When the candidate accepted or declined. |
| `signature_name` | text, nullable | The name the candidate typed to sign, 2 to 200 characters after trimming (§7.7). |
| `signed_letter_sha256`, `signed_disclosure_sha256` | bytea, nullable | The offer snapshot digest (§7.5) and the e-signature disclosure hash the candidate accepted. Erasure clears `signed_letter_sha256` (§7.13); the disclosure hash names a published pack text, not the candidate, and stays. |
| `signature_ip` | inet, nullable | The client address of the acceptance, as the rate limiter resolves it. |
| `signature_user_agent` | text, nullable | At most 500 characters. |
| `decline_reason` | text, nullable | `compensation`, `accepted_other_offer`, `role_or_scope`, `location_or_remote`, `start_date`, `personal`, or `other`. |
| `decline_note` | text, nullable | At most 1,000 characters. Candidate free text. |
| `signed_disclosure_version` | integer, nullable | The version of the e-signature disclosure the candidate accepted (§6.4, §7.7). |
| `signed_disclosure_locale` | text, nullable | The locale of the disclosure text the candidate accepted (`en-US` or `pt-BR`). |
| `signed_disclosure_pack` | text, nullable | The Country Pack (`us`, `eu`, `br`, or `generic`) of the disclosure the candidate accepted: the pack of the job's country at the accept. With the version and locale it identifies the signed text, whatever the job's country is later (§7.7). |
| `recipient_email_sha256` | text, nullable | SHA-256 of the candidate's `email` (lowercased, consent spec §5.1) read under the candidate lock at send and resend. The offer link works only while the candidate's current `email` has this digest (§7.6): correcting the address ends the link sent to the old one at once. A resend after a correction writes the new digest. Cleared to null on erasure. |
| `provenance_email_sha256` | text, nullable | The **provenance** of the offer: the digest of the address the offer was sent to at its first send, written once by the send with `recipient_email_sha256` and never again. A resend and a correction rewrite the delivery binding (`recipient_email_sha256`, `link_version`) and never this column. The candidate export lists the offer only while it equals the digest of the candidate's current `email` (§7.13). Cleared to null on erasure. |
| `withdrawn_at` | timestamptz, nullable | |
| `withdrawn_reason` | text, nullable | `staff` (the withdraw operation) or `candidate_erased` (§7.13). Set with `withdrawn_at`. |
| `erased_at` | timestamptz, nullable | Set by the candidate's erasure (§7.13). |
| `created_by` | jsonb | The creating principal. |
| `created_at`, `updated_at` | timestamptz | |

**Constraints (the database half of the dispatch lock, A1):**

- `CHECK`: when `status` is `sent_to_candidate`, `accepted`, or `declined`, then `approved_at`, `sent_at`, and `expires_at` are not null and `link_version ≥ 1`; and, while `erased_at` is null, `rendered_letter`, `terms_snapshot`, `letter_sha256`, and `provenance_email_sha256` are not null.
- `CHECK`: when `status` is `approved`, `approved_at` is not null; when `status` is `draft`, `approved_at`, `rendered_letter`, and `terms_snapshot` are null.
- `CHECK`: when `status = 'accepted'`, `signed_disclosure_sha256`, `signed_disclosure_pack`, `signed_disclosure_version`, and `answered_at` are not null; and, while `erased_at` is null, `signed_letter_sha256`, `signature_name`, and `signed_disclosure_locale` are not null and `signed_letter_sha256 = letter_sha256`.
- **Erasure is never refused by these constraints.** Every rule above that names a field erasure clears (§7.13: `rendered_letter`, `terms_snapshot`, every copy of the snapshot digest, `signature_name`, the address digests, and the other free text) holds only while `erased_at` is null. Erasure sets `erased_at` in the same `UPDATE` that clears the fields, so it can never fail on them and roll the erasure back (test: erasure of an offer in every status, §7.13). The fields kept by erasure (`approved_at`, `sent_at`, `expires_at`, the disclosure hash, pack, and version) keep their rules, so the dispatch lock still holds for an erased row: a sent row without an approval time is refused whatever `erased_at` is.
- `CHECK`: `withdrawn_reason` and `withdrawn_at` are both null or both set, and set exactly when `status = 'withdrawn'`.
- **One live offer per application:** a unique partial index on `application_id` where `status` is not `declined` or `withdrawn`; a second gets `409 offer-exists`.
- **One live offer per opening:** a unique partial index on `job_opening_id` where `status` is `pending_approver`, `approved`, or `sent_to_candidate`.

### 5.2 `offer_approvals` (CE, S1)

One row per approver per submitted revision, so the history of who signed off on which version survives later edits.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `offer_id` | uuid | Composite foreign key to `job_offers`. |
| `revision` | integer | The offer revision submitted. |
| `approver_user_id` | uuid | Composite foreign key to `users`. Unique per `(offer_id, revision, approver_user_id)`. |
| `letter_sha256` | bytea, nullable | The offer snapshot digest of that revision (§7.5): what the approver signs off on, the letter and every displayed term. Written with the row at submission and never null before erasure (a `CHECK` that it is not null while the row's `erased_at` is null); erasure clears it and sets the row's `erased_at` (§7.13). |
| `erased_at` | timestamptz, nullable | Set by the candidate's erasure, in the `UPDATE` that clears `letter_sha256` and `comment`. |
| `decision` | text, nullable | `approved`, `rejected`, or `superseded` (the offer left `pending_approver` before this approver decided). Null while pending. |
| `decided_at` | timestamptz, nullable | |
| `comment` | text, nullable | 1 to 1,000 characters; required to reject. Staff free text. |
| `self_approved` | boolean | True when an owner approved a revision they submitted (§7.3). |

### 5.3 `offer_emails` (CE, S2; onboarding kinds S3 and S4)

The outbox of this epic's emails, delivered with the guard, claim, send, and fenced result write of ADR 0008 §2.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `offer_id` | uuid | Composite foreign key to `job_offers`. |
| `checklist_id`, `document_id` | uuid, nullable | For the onboarding kinds. |
| `kind` | text | `approval_request`, `offer_sent`, `offer_accepted_receipt`, `offer_answered`, `onboarding_invitation`, `onboarding_reupload_requested`, `onboarding_completed`, `onboarding_document_alert`. |
| `recipient` | jsonb | `{ kind: "candidate" }` or `{ kind: "user", id }`. The address is read at send time, never stored here. |
| `link_version` | integer, nullable | For a kind that carries a link: the version the link in this email has. |
| `recipient_email_sha256` | text, nullable | For a candidate kind: the digest of the candidate's `email` read under the candidate lock when the row was written (the offer's or the checklist's `recipient_email_sha256` for the kinds with a link). The delivery guard sends only while the candidate's current `email` has this digest (§7.8). Cleared to null on erasure. |
| `status` | text | `pending`, `sending`, `sent`, `skipped`, or `failed`, with the claim columns of ADR 0008 §2 (`claimed_until`, `claim_token`, `attempts`) and `message_id`. |
| `skip_reason` | text, nullable | `candidate_erased`, `link_superseded`, `offer_withdrawn`, `recipient_inactive`, `recipient_changed` (the candidate's address changed after the row was written), `recipient_no_access` (a user who no longer has the unit access the email needs, §7.8). |
| `created_at`, `completed_at` | timestamptz | |

### 5.4 `digital_onboarding_checklists` (storage CE, behaviour EE; S3)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id`, `candidate_id` | uuid | Composite foreign keys as for offers. |
| `offer_id` | uuid | Composite foreign key to `job_offers`; unique (one checklist per accepted offer). |
| `pack_id` | text | `us`, `eu`, `br`, or `generic`: the pack of the job's country. |
| `country_code`, `contract_type` | text | The job's country and the offer's contract type at acceptance. |
| `checklist_version` | text | The hash of the pack's checklist files at launch (A4), so a later build's checklist never changes a launched one. |
| `status` | text | `in_progress`, `completed`, or `cancelled`. |
| `answers` | jsonb | `{ <question_id>: "yes" \| "no" }` for the checklist's questions (§6.1). |
| `declared_tax_id_kind` | text, nullable | A person tax ID kind of the pack (`ssn`, `ein`, `cpf`, `cnpj`) that this checklist asks for (§6.2). |
| `declared_tax_id_digest` | bytea, nullable | The keyed digest of the normalized tax ID (A6). The value itself is never stored. Set together with the kind. |
| `link_version` | integer | Starts at 1; a resend and a correction of the candidate's address each add 1 (§7.6, §7.10). |
| `recipient_email_sha256` | text, nullable | As on `job_offers`: the digest of the candidate's `email` read under the candidate lock at launch and at each resend; the onboarding link works only while the candidate's current `email` has it (§7.10). Cleared to null on erasure. |
| `invitation_sent_to_sha256` | text, nullable | The **delivery binding**: the digest of the address the latest `onboarding_invitation` (launch or staff resend) was written for, set with `recipient_email_sha256`. A correction of the candidate's address sets it to null, a staff resend sets it again, and erasure clears it. An automated onboarding email carries a link only while it equals the digest of the candidate's current `email` (§7.8). Unlike `recipient_email_sha256`, it never comes back by an A to B to A correction alone. |
| `link_expires_at` | timestamptz | Launch plus 60 days; a resend sets it to the resend plus 60 days. |
| `launched_at`, `completed_at`, `cancelled_at` | timestamptz | |
| `created_at`, `updated_at` | timestamptz | |

### 5.5 `onboarding_items` (storage CE, behaviour EE; S3)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `checklist_id` | uuid | Composite foreign key to the checklist. |
| `item_key` | text | The pack item ID (§6.2); unique per checklist. |
| `applicable` | boolean | From the item's condition and the current answers (§6.1). |
| `status` | text | `missing`, `checking`, `needs_attention`, `ready_for_review`, `reupload_requested`, or `accepted` (§7.10, §7.11). |
| `current_document_id` | uuid, nullable | The item's latest document. |
| `reupload_note` | text, nullable | The staff note of the latest re-upload request, at most 500 characters. Staff free text shown to the candidate. |
| `reviewed_by` | uuid, nullable | The user who accepted the item or asked for a new upload. |
| `reviewed_at` | timestamptz, nullable | |
| `accepted_with_failed_check` | boolean | True when a person accepted a document whose check failed (§7.11). |

### 5.6 `onboarding_documents` (storage CE, behaviour EE; S3; check columns S4)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `checklist_id`, `item_id`, `candidate_id` | uuid | Composite foreign keys. |
| `object_key` | text | `orgs/<organization_id>/onboarding/<document_id>` (shared core §5.4). No PII. |
| `upload_state` | text | `pending` (the durable upload intent, committed before the storage write) or `confirmed` (§7.10). A `pending` row is never shown, downloaded, checked, or counted. |
| `provenance_email_sha256` | text | The **provenance** of the document: the checklist's `recipient_email_sha256` read under the candidate lock of the upload intent (§7.10), that is, the digest of the address the upload credential was issued to. Written once with the intent and never changed: a resend rewrites the checklist's delivery binding, never a document's provenance. The candidate export lists the document's file only while it equals the digest of the candidate's current `email` (§7.13). The row, and so this column, is deleted by erasure. |
| `upload_start_by` | timestamptz | The start deadline of the storage write: the intent's commit plus `ONBOARDING_UPLOAD_START_SECONDS` (default 30), on the database clock. |
| `content_kind` | text | `pdf`, `png`, or `jpeg`, from the magic bytes. |
| `byte_size` | integer | At most 10 MiB. |
| `sha256` | bytea | Of the stored bytes. |
| `file_name` | text | The uploaded name, sanitized to at most 200 characters; shown to the candidate and staff only. |
| `check_status` | text | `not_checked` (S3, and when no engine is configured), `pending`, `passed`, `failed`, or `unsupported` (§7.12). |
| `check_outcomes` | text[] | The failed checks (§7.12), empty unless `failed`. |
| `checked_at` | timestamptz, nullable | |
| `uploaded_at` | timestamptz, nullable | Set when the upload is confirmed. |
| `superseded_at` | timestamptz, nullable | Set when a newer upload replaces it; its object is queued for hard deletion in the same transaction (§7.10). |

## 6. Country Pack onboarding checklists (data CE, behaviour EE; S3)

### 6.1 Format

Each pack directory holds `onboarding/checklists.toml`, `onboarding/markers.tsv`, and `onboarding/vectors.tsv`; the exact syntax is A4's. A checklist is selected by the pack of the job's country and the offer's contract type:

- **`checklists`**: one entry per contract type ID of the pack (job requisitions spec §6.1), listing its `items`, its `questions`, and its `declared_tax_id` (none, one kind, or a choice of kinds).
- **An item** has an ID (stable English `snake_case`), an `en-US` label and hint (the `pt-BR` ones live in the locale bundles under the pack and item ID), `accepts` (a non-empty subset of `pdf`, `png`, `jpeg`), `required` (true or false), an optional `when` condition `{ question, answer }`, an optional `tax_id_check` (a person tax ID kind that must be the checklist's declared kind or one of its choices), and an optional `sensitive` flag (health data: shown only to users with `onboarding.manage`, §7.1).
- **A question** has an ID, an `en-US` text (the `pt-BR` one in the locale bundles), and the answers `yes` and `no`. An item whose `when` does not match the answers is not applicable; while a question is unanswered, the items that depend on it are not applicable and the checklist cannot complete.
- **Markers** (`markers.tsv`): per item, the words that identify the document type when they appear in its text (for example `Employee's Withholding Certificate` for a W-4, or the Portuguese title printed on a Brazilian driving licence, as written in `br/onboarding/markers.tsv`), matched after case and diacritic folding at word boundaries, in any of the pack's languages. An item without markers gets no document type check.
- **Vectors** (`vectors.tsv`): for each pack, contract type, and answer combination, the item IDs the law requires at least (the **legal minimum**). They are written independently of `checklists.toml`, so the completeness proptest (§6.3) compares two sources.

### 6.2 Checklists in v1

| Pack | Contract types | Questions | Items (required unless marked) | Declared tax ID |
| :--- | :--- | :--- | :--- | :--- |
| `us` | `full_time`, `part_time`, `temporary`, `internship` | `i9_list_a`: "Will you present a List A document (for example a U.S. passport or a permanent resident card)?" | `w4` (Form W-4; tax ID check `ssn`); `i9_section_1` (Form I-9 Section 1, completed and signed by the employee); `i9_list_a_document` when `i9_list_a = yes`; `i9_list_b_document` and `i9_list_c_document` when `i9_list_a = no` | `ssn` |
| `us` | `contractor` | — | `w9` (Form W-9; tax ID check `ssn` or `ein`, as declared); `identity_document` | `ssn` or `ein` (the candidate chooses) |
| `br` | `clt`, `temporary`, `apprentice` | — | `identity_document` (RG, CIN, or CNH; tax ID check `cpf`); `ctps_digital` (the CTPS Digital PDF); `proof_of_address`; `aso` (Atestado de Saúde Ocupacional; `sensitive`); `school_enrollment_certificate` for `apprentice` only | `cpf` |
| `br` | `internship` | — | `identity_document` (tax ID check `cpf`); `proof_of_address`; `school_enrollment_certificate` | `cpf` |
| `br` | `pj` | — | `cnpj_registration_card` (Comprovante de Inscrição e de Situação Cadastral; tax ID check `cnpj`); `articles_of_association` (contrato social or MEI certificate); `identity_document` (of the partner who will provide the service) | `cnpj` |
| `eu` | `permanent`, `fixed_term`, `part_time`, `temporary_agency`, `internship` | `eu_eea_ch_national`: "Are you a national of an EU or EEA country or of Switzerland?" | `identity_document` (passport or national identity card); `proof_of_address`; `residence_and_work_permit` when `eu_eea_ch_national = no` | none |
| `eu` | `freelance` | — | `identity_document`; `business_registration` | none |
| `generic` | every contract type | — | `identity_document`; `proof_of_address` | none |

The EU pack has no person tax ID kind (multi-tenant spec §8), so no EU item checks a tax ID in v1. These are product defaults that an operator's counsel should review, like the rules of the job requisitions spec §6.

### 6.3 Completeness (the proptest)

Two properties, in `cargo test -p ats-ee --features enterprise`:

1. **Pack data.** For every pack, every contract type of its job profile, and every combination of answers: a checklist resolves (no contract type is left without one); item IDs are unique; the required, applicable items include every item of the legal minimum in `vectors.tsv`; at least one required, applicable item has the `identity_document` role (one of `identity_document`, `i9_list_a_document`, `i9_list_b_document`); every `tax_id_check` names a person tax ID kind the pack validates and that the checklist declares; every `when` names a question of the same checklist; every item accepts at least one content kind; every item and question has an `en-US` label and a `pt-BR` entry in the locale bundles (checked against `frontend/src/locales/pt-BR.json`).
2. **State.** For arbitrary sequences of answers, tax ID declarations, uploads, check results, re-upload requests, and acceptances over a resolved checklist: the checklist is `completed` exactly when every required, applicable item is `accepted` and every question is answered; a not-applicable item never blocks completion; a `completed` checklist never changes again; and no sequence without a person's acceptance reaches `accepted` for any item (no check accepts or rejects on its own).

### 6.4 Offer texts per pack (CE; S1 and S2)

- `offers/letter.<language>.txt`: the default letter for jobs of the pack's countries, in `en-US` and `pt-BR`, using the placeholders of §7.5.
- `offers/esign_disclosure.<version>.<locale>.txt`: the e-signature disclosure the candidate agrees to (US ESIGN Act consumer disclosure for `us`, the equivalent statement under eIDAS for `eu` and MP 2.200-2/2001 and Lei 14.063/2020 for `br`), versioned like privacy notices (consent and privacy spec §6.2): its identity is `(pack, version, locale, sha256)`. **A published version is immutable.** Every version ever published stays in the pack, and `offers/esign_disclosure.lock` lists the SHA-256 of each `(version, locale)` text; a test fails when a listed text changes, is removed, or a text has no line. A change of wording is a new version. The current version of a pack is its highest one.
- The candidate and team email templates of §7.8 under `offers/` and `onboarding/`. The `generic` pack holds the defaults; a pack's own file overrides one.

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `offers.read` | unit | **new:** owner, admin, recruiter, hiring_manager. Reads the unit's offers, their approvals, and their answers. |
| `offers.manage` | unit | **new:** owner, admin, recruiter. Creates, edits, submits, recalls, reopens, sends, resends, and withdraws offers. |
| `offers.approve` | unit | **new:** owner, admin, hiring_manager; users only, never an API key, so a person always signs off. |
| `onboarding.read` | unit | **new:** owner, admin, recruiter. Reads checklists, items, outcomes, and documents that are not `sensitive`; downloads those documents. Users only. |
| `onboarding.manage` | unit | **new:** owner, admin, recruiter. Accepts items, asks for new uploads, resends and cancels the onboarding room, and reads and downloads `sensitive` documents. Users only. |

S1 adds the three offer permissions and S3 the two onboarding permissions, each to the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot. An organization-wide `admin` API key gets `offers.read` and `offers.manage`, never `offers.approve` or an onboarding permission (the permission-matrix property test asserts it). `interviewer` and `client_reviewer` get none of them. The permissions exist in both editions; the onboarding operations answer `403 enterprise-feature` in the Community build (§8).

### 7.2 Offers (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/applications/{application_id}/offers` | `offers.manage` | `OfferInput` (every field optional except `job_opening_id`) | `201` offer in `draft` | `409 offer-exists`, `409 job-state-conflict` (job not `open`, or the opening not `open`), `409 offer-state-conflict` (the application is in its job's `rejected`-category stage, §7.15), `410 candidate-anonymized`, `422` |
| `GET …/applications/{application_id}/offers` | `offers.read` | — | `200 { items }`, newest first, each with its approvals | `404` |
| `GET …/offers` | `offers.read` | `?status&job_id&cursor&limit` | `200 { items, next_cursor }`, newest `updated_at` first | `400 malformed-request` |
| `GET …/offers/{offer_id}` | `offers.read` | — | `200` offer | `404` |
| `PATCH …/offers/{offer_id}` | `offers.manage` | `OfferInput` | `200` offer | `409 offer-state-conflict` (not `draft`), `422` |
| `POST …/offers/{offer_id}/submit` | `offers.manage` | — | `200` offer in `pending_approver` | `422 offer-not-ready`, `409` (including `offer-state-conflict` when the application is in a `rejected`-category stage, §7.15) |
| `POST …/offers/{offer_id}/recall` | `offers.manage` | — | `200` offer in `draft` | `409` |
| `POST …/offers/{offer_id}/approve` | `offers.approve` | `{ revision, comment? }` | `200` offer (`approved` when it was the last approval) | `403 not-an-approver`, `403 self-approval-not-allowed`, `409` (not pending, or `revision` not current) |
| `POST …/offers/{offer_id}/reject` | `offers.approve` | `{ revision, comment }` | `200` offer in `draft` | `403 not-an-approver`, `409`, `422` (comment missing) |
| `POST …/offers/{offer_id}/reopen` | `offers.manage` | — | `200` offer in `draft` | `409` (only from `approved`) |
| `POST …/offers/{offer_id}/withdraw` | `offers.manage` | — | `200` offer in `withdrawn` | `409` (already `accepted`, `declined`, or `withdrawn`) |
| `GET /v1/me/offer-approvals` | signed-in user | `?cursor` | `200 { items, next_cursor }`: offers of every unit where the caller is a pending approver of the current revision **and holds `offers.approve` in that offer's unit now** (below) | |

- `OfferInput` = `{ job_opening_id, contract_type, start_date, currency, base_salary_cents, salary_period, sign_on_bonus_cents, variable_pay_target_cents, additional_terms, letter_body, approver_user_ids, expires_in_days }`.
- **The offer response** is `{ id, application_id, job_id, candidate: { id, full_name }, job_opening_id, status, revision, contract_type: { id, label }, start_date, currency, base_salary_cents, salary_period, sign_on_bonus_cents, variable_pay_target_cents, additional_terms, letter_body, rendered_letter, letter_sha256, pay_findings, approvers: [ { user_id, display_name, decision, decided_at, comment, self_approved } ], approvals_history, submitted_by, submitted_at, approved_at, expires_in_days, sent_at, expires_at, answer: { status, answered_at, signature_name, signed_at, decline_reason, decline_note } | null, created_by, created_at, updated_at }`. `candidate.full_name` passes through `PiiMasker`. `approvers` is the current revision; `approvals_history` lists earlier revisions' rows.
- **`GET /v1/me/offer-approvals` reads the unit access held now.** The query joins the caller's current organization role and current `business_unit_memberships` and returns an offer only when, at the time of the read, they give the caller access to the offer's unit and `offers.approve` in it; a pending approval row alone is not enough. So an approver whose role is lowered, or whose membership of the unit is removed while their account stays active, stops seeing the offer's pay and letter at once, before anyone recalls the offer. Tests: (a) a user named as approver sees the offer, an admin lowers their role to one without `offers.approve` in that unit, and the next read omits it while their approval row is still pending; (b) an admin removes only the approver's membership of the offer's unit, the account stays active with its role unchanged, and the next read omits the offer; (c) a user who keeps `offers.approve` in one unit and loses it in another sees only the first unit's offers. The approval and answer emails apply the same rule at delivery (§7.8).
- **Creating** locks the candidate `FOR UPDATE` (checks `anonymized_at`), the application `FOR SHARE`, the job `FOR SHARE`, and the opening `FOR SHARE`; requires the job `open` and the opening `open` and of the same job, and the application not in its job's `rejected`-category stage (read under the application lock, §7.15); and fills `contract_type`, `currency`, and `letter_body` from the job and its pack when not given.
- **Validation on every write** (`422 validation-failed` with pointers): amounts in range; a currency of the committed table; a contract type of the job's pack; `approver_user_ids` 1 to 3 distinct users who each hold `offers.approve` in the unit at write time; `expires_in_days` 1 to 30; placeholders of `letter_body` all known (§7.5, `offer.unknown_placeholder`).
- **Submit** locks the candidate `FOR UPDATE`, the application `FOR SHARE`, the offer `FOR UPDATE`, and the job and the opening `FOR SHARE`, in that order, and refuses with `409 offer-state-conflict` when the application is in a `rejected`-category stage (§7.15).
- **Ready to submit** (`422 offer-not-ready`, every problem at once): a `start_date` not before today in the unit's time zone, a base salary, at least one approver, the job and the opening still `open`, every placeholder of the letter has a value (`offer.placeholder_without_value`, for example `{sign_on_bonus}` without a bonus), and the letter shows every structured term the offer sets (`offer.term_missing_from_letter`, §7.5).
- `audit_logs`, `subject: { kind: "candidate", id }`, IDs and statuses only: `offer.created`, `offer.updated` (with the names of the changed fields, never their values), `offer.submitted` (with the revision and the approver IDs), `offer.approved` (per approver, with `self_approved`), `offer.rejected`, `offer.recalled`, `offer.reopened`, `offer.withdrawn`.

### 7.3 The approval gate and the dispatch lock (CE, S1; send S2)

**States and transitions.** Every transition is a conditional update of the current status in one guarded transaction, so of two racing operations exactly one succeeds and the other gets `409 offer-state-conflict` (test).

| From | Operation | To |
| :--- | :--- | :--- |
| `draft` | submit | `pending_approver` (revision + 1 after the first; letter rendered, terms frozen, and the offer snapshot hashed, §7.5; one `offer_approvals` row per approver) |
| `pending_approver` | recall | `draft` (pending rows `superseded`) |
| `pending_approver` | approve, not the last | `pending_approver` |
| `pending_approver` | approve, the last pending approver of the current revision | `approved` (`approved_at` set) |
| `pending_approver` | reject | `draft` (other pending rows `superseded`) |
| `approved` | reopen | `draft` (`approved_at`, the rendered letter, the terms snapshot, and its digest cleared) |
| `approved` | send (S2) | `sent_to_candidate` |
| `sent_to_candidate` | candidate accepts (S2) | `accepted` |
| `sent_to_candidate` | candidate declines (S2) | `declined` |
| `draft`, `pending_approver`, `approved`, `sent_to_candidate` | withdraw (`withdrawn_reason = 'staff'`), or the candidate's erasure (`candidate_erased`, §7.13) | `withdrawn` (pending approval rows `superseded`) |

`accepted`, `declined`, and `withdrawn` are final. Only `draft` is editable, so every change after a submission is a new revision that every approver signs off on again.

- **Separation of duties** (as decided for jobs, job requisitions spec §11.1 Q1, answer A). An approver must be a different user from the one who made the current submission. For an `api_key` submission, that user is the key's creator (`submitted_by.created_by`), so a non-owner who controls both a key and an approver account cannot approve what their key submitted. The one exception is an organization `owner`, who may name and approve themselves, recorded with `self_approved: true` in the approval row and in `audit_logs`; any other user named as an approver of their own submission gets `422` at submit (`offer.self_approver_not_allowed`), and approving gets `403 self-approval-not-allowed` if their role changed since.
- **An approver must still hold `offers.approve`** in the unit when they decide (checked under the offer lock); otherwise `403 not-an-approver`. An approver who leaves is replaced by recalling, editing, and submitting again.
- **The dispatch lock.** The send reads the offer `FOR UPDATE` and changes `approved` to `sent_to_candidate` only when every approval row of the current revision is `approved` and their `letter_sha256` equals the offer's; the `CHECK` constraints of §5.1 refuse a sent, accepted, or declined row without an approval time and a rendered letter, whatever code writes it. **Property test (S1, extended in S2):** for arbitrary interleavings of create, edit, submit, recall, approve, reject, reopen, withdraw, send, accept, and decline by arbitrary principals (including API keys, users without `offers.approve`, the submitter, and an owner), no offer ever reaches `sent_to_candidate`, `accepted`, or `declined` unless every approver of its current revision approved that revision, and the letter and terms the candidate is shown and signs are the snapshot they approved (equal `letter_sha256`).

### 7.4 Pay findings (CE, S1)

Every offer response carries `pay_findings`, computed from the offer and the job, shown to approvers and never blocking:

- `offer.pay.outside_job_range` (`warn`): same currency and period as the job's salary range, and the base salary outside it;
- `offer.pay.currency_differs` (`info`): a currency different from the job's, so no comparison is made (no exchange rates in v1);
- `offer.pay.period_differs` (`info`): the same currency but a different period;
- `offer.pay.job_has_no_range` (`info`).

### 7.5 The offer letter (CE, S1)

- **Plain text**, rendered like a job description (job requisitions spec §5.1): blank lines separate paragraphs and lines starting with `- ` are list items; never HTML.
- **Placeholders:** `{candidate_name}`, `{job_title}`, `{organization_name}`, `{business_unit_name}` (the unit's display name as on public job pages), `{start_date}`, `{contract_type}`, `{work_location}`, `{base_salary}`, `{sign_on_bonus}`, `{variable_pay_target}`, `{additional_terms}`. Dates and amounts are formatted for the job's language from the committed formatting rules of the packs (for example `USD 120,000.00 per year` in `en-US`; for `pt-BR`, the amount with a period as the thousands separator, a comma before the cents, and the period word in Portuguese, as the `br` pack's formatting file states), with the currency's ISO 4217 exponent. A literal brace is written `{{` or `}}`.
- **Every structured term is in the letter.** Staff may write their own `letter_body`, so a letter could state other terms than the structured fields shown next to it. Submitting refuses, with `422 offer-not-ready` and the code `offer.term_missing_from_letter` at `/letter_body`, a letter that lacks the placeholder of a term the offer sets: `{base_salary}` (the base pay and its period) and `{start_date}` always, `{sign_on_bonus}` when `sign_on_bonus_cents` is set, `{variable_pay_target}` when `variable_pay_target_cents` is set, and `{additional_terms}` when `additional_terms` is not empty. Test: one per term, the letter without its placeholder refused with that code and pointer.
- **The offer snapshot.** The submit transaction writes `rendered_letter`, `terms_snapshot`, and `letter_sha256`. `terms_snapshot` holds the terms exactly as the offer response and `OfferState` display them: `{ contract_type, contract_type_label, start_date, currency, base_salary_cents, salary_period, sign_on_bonus_cents, variable_pay_target_cents, additional_terms }`, with the contract type label read from the job's pack in the job's language at submission, and `null` for an unset amount. `OfferState.terms` and the receipt read the terms from `terms_snapshot`, never from the editable columns. `letter_sha256` is the SHA-256 of the **canonical offer snapshot**: the UTF-8 bytes of the JSON object `{ "v": 1, "letter": rendered_letter, "terms": terms_snapshot }` serialized by the JSON Canonicalization Scheme (RFC 8785: keys sorted by UTF-16 code units, no white space, integers as JSON numbers, strings in the shortest escaping). The letter text is included exactly as stored, without normalization. Approvers approve that snapshot (`offer_approvals.letter_sha256`), the dispatch lock compares it (§7.3), and the candidate is shown and signs exactly it (§7.7): `OfferState.letter.sha256` and the accept request's `letter_sha256` carry this digest. A rendering is deterministic (test: the same offer and job give the same bytes and the same digest; a committed test vector per pack and language gives the canonical bytes and the digest).
- **Test: a term changes the digest.** Two snapshots whose letter bytes are equal and whose `sign_on_bonus_cents` differ give different digests (unit test of the canonical form, and the same for each other term); end to end, an offer reopened, its sign-on bonus changed, and submitted again gets a new `letter_sha256`, its earlier approvals do not count for the send, the candidate's accept with the earlier digest gets `422`, and the accepted `signed_letter_sha256` equals the digest of the snapshot with the new bonus. An accept request that sends the SHA-256 of the letter text alone gets `422`.

### 7.6 Sending and the candidate offer page API (CE, S2)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/offers/{offer_id}/send` | `offers.manage` | `{ expires_in_days? }` | `200` offer in `sent_to_candidate` | `409 offer-state-conflict` (not `approved`, an approval missing, or the application in a `rejected`-category stage, §7.15), `409 job-state-conflict` (job or opening not `open`), `410 candidate-anonymized`, `422` (a candidate with no email) |
| `POST …/offers/{offer_id}/resend` | `offers.manage` | `{ expires_in_days? }` | `200` offer | `409` (not `sent_to_candidate`) |

- **Send** locks the candidate `FOR UPDATE` (it writes the candidate's activity, §7.13), the application `FOR SHARE`, and the offer `FOR UPDATE`, in that order, runs the dispatch lock (§7.3), refuses with `409 offer-state-conflict` when the application is in a `rejected`-category stage (§7.15), sets `sent_at`, `expires_at` (now plus `expires_in_days`, using the request's value when given), and `link_version = 1`, stores the digest of the candidate's current `email` as `recipient_email_sha256` and as the offer's provenance `provenance_email_sha256` (§5.1), and in the same transaction writes the `offer_sent` email row (with the same digest) and enqueues its delivery (ADR 0008 §2). **Resend** locks the candidate first, adds 1 to `link_version` (older links stop at once), writes the digest of the candidate's current `email` as `recipient_email_sha256` (never `provenance_email_sha256`, which keeps the address of the first send), may move `expires_at` to now plus `expires_in_days`, and queues the email again; it also revives an offer whose `expires_at` has passed. A correction of the candidate's address ends the offer link with its commit (below); a staff resend is what reaches the corrected address (P14).
- **The link** is `/offer/open#token=…`. The token is derived, never stored, as the scheduling link of the interview scheduling spec: `base64url(offer_id ‖ link_version ‖ HMAC-SHA256(OFFER_LINK_KEY, "offer-link" ‖ offer_id ‖ link_version))` (A3). `OFFER_LINK_KEY` is a required setting (32 bytes, the same on every API instance, checked at startup); rotating it ends every open offer and onboarding link, which `docs/deployment` states.
- **The page** reads the token from the fragment, removes it from the address bar and history at once, keeps it in the tab's `sessionStorage`, and sends it only in the `Authorization: Offer <token>` header.
- **Verification** recomputes the MAC in constant time, then, in the request's transaction and against the database clock, accepts the token only when its `link_version` is the offer's current one, the candidate is not anonymized, the SHA-256 of the candidate's current `email`, read with the candidate `FOR SHARE` in that transaction (`FOR UPDATE` for the accept, §7.7), equals the offer's `recipient_email_sha256` (so a `PATCH` that corrects the address ends the old link with its commit), and the offer is `sent_to_candidate`, or is `accepted` or `declined` with `answered_at` at most 30 days ago (read-only, to see and print the answered letter). Every other case gets the same `invalid-token` problem with the same body. Test: after an address change, the old link gets `invalid-token`, a delayed `offer_sent` email written before the change is `skipped` (`recipient_changed`) and sends nothing, and a resend reaches the new address with a link that works.
- **A correction ends every link (amends the candidate update, consent and privacy spec §7.1; offers S2, checklists S3).** The candidate update (`PATCH …/candidates/{candidate_id}`), when it changes the digest of the candidate's `email`, does all of this in its own transaction, under the candidate lock it already takes `FOR UPDATE`, as the assessments spec does for its invitations:
  - it adds 1 to `link_version` of every offer of the candidate whose link can still work: `sent_to_candidate`, and `accepted` or `declined` within the 30-day read window;
  - it adds 1 to `link_version` of every `in_progress` checklist of the candidate (§7.10) and sets its `invitation_sent_to_sha256` to null, so no automated onboarding email carries a link until a staff resend (§7.8);
  - it ends every `pending` or `sending` candidate-kind `offer_emails` row of the candidate as `skipped` (`recipient_changed`). A row already handed to `EmailSender` cannot be recalled, but its link carries the old version and is refused.

  So a link sent before a correction never works again, also when the address is later corrected back (A to B to A: the digest matches again, the version does not), and no delivery sends a link that no person sent after the correction. The digest check above stays as a second guard. A staff resend issues a link of the new version to the current address. Test (S2 for the offer and the queued email, S3 for the onboarding link): correct the address from A to B and back to A; the first offer link and the first onboarding link get `invalid-token`, a queued `offer_sent` row written before the first correction is `skipped` (`recipient_changed`) and sends nothing, and a resend reaches A with a link that works.
- **Who signs (P14).** A signature proves control of the address on file at the send: the trust level of the privacy portal's magic link, as the async screening spec decides for a grant made in the channel (its Q1, option A). Staff can correct that address, so every step that changes where a link goes is attributable: the candidate update writes `candidate.updated` naming the acting principal, with `email_changed: true` when the digest changed (never the address); a send writes `offer.sent` and a resend `offer.resent`, each naming the acting user; the onboarding resend writes `onboarding.resent` (§7.11). An `accepted` offer keeps its `recipient_email_sha256` as part of the signature evidence: no resend or correction writes it after the accept, so it is the digest of the address the signing link was sent to, and it is cleared only by erasure. A verified identity step independent of staff is a Board question (§11.1, Q1). Test (S2): a reader of the candidate's `audit_logs` sees which user corrected the address and which user resent the offer, in that order.
- **Operations** (public, no `AuthContext`; an `OfferContext` of A3 scopes each request to one offer; `Origin` checked on unsafe methods; 120 requests per IP per minute and 300 per offer per hour, `429 rate-limited`):

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/offers/current` | — | `200 OfferState` | `invalid-token` |
| `POST /v1/offers/current/accept` | `{ signature_name, letter_sha256, disclosure_version, disclosure_sha256, agree_to_electronic_signature: true }` | `200 OfferState` (accepted) | `409 offer-expired`, `409 offer-state-conflict` (withdrawn or answered meanwhile; an `accepted` offer answers an identical retry with `200`), `422` (hash not current, `agree…` not true, name length) |
| `POST /v1/offers/current/decline` | `{ reason, note? }` | `200 OfferState` (declined) | `409` as above, `422` |

- **`OfferState`** = `{ organization_name, business_unit_name, job_title, language, status, letter: { text, sha256 }, terms: { contract_type_label, start_date, currency, base_salary_cents, salary_period, sign_on_bonus_cents, variable_pay_target_cents, additional_terms }, expires_at, expired, disclosure: { text, version, locale, sha256 }, answer: { status, answered_at, signature_name } | null, notice: { privacy_portal_url } }`. `letter.text` is `rendered_letter`, `terms` is read from `terms_snapshot`, and `letter.sha256` is the digest of the canonical offer snapshot of both (§7.5), not of the letter alone. It never carries a user ID, an approver, pay findings, or another candidate's data. While the offer is `sent_to_candidate`, `disclosure` is the current version of the job's pack in the candidate's locale; once it is `accepted`, `disclosure` is the signed one, read from the pack by `signed_disclosure_version` and `signed_disclosure_locale`, whatever the current version or the candidate's locale is now.
- **Expiry is enforced on every request** against the database clock, not by a sweep: `expired` is true after `expires_at`, and accepting then gets `409 offer-expired`; declining is still allowed. The status stays `sent_to_candidate` until a resend or a withdrawal.
- **Opening the offer** for the first time on a link version writes `offer.viewed` to `audit_logs` (once per version).

### 7.7 E-signature acceptance and the atomic accept (CE, S2; onboarding launch S3)

**The signature** is a simple electronic signature, recorded natively: the candidate reads the letter and the e-signature disclosure, types their full name, and ticks "I agree to sign electronically". The server records `signature_name`, the time (`answered_at`, the database clock), `signed_letter_sha256` (the digest of the canonical offer snapshot, §7.5, so the signature covers the letter and every displayed term), the disclosure the candidate was shown as `signed_disclosure_pack` (the pack of the job's country at the accept), `signed_disclosure_version`, `signed_disclosure_locale`, and `signed_disclosure_sha256` (the snapshot digest must equal the offer's `letter_sha256`, and the disclosure version and hash must be the current version of the job's pack in the candidate's locale, else `422`), `signature_ip`, and `signature_user_agent`. These are the **signature evidence**; the receipt email (§7.8) gives the candidate a copy. Because a published disclosure version is immutable (§6.4), the pack, version, and locale identify the exact text signed: the receipt and the answered `OfferState` read that text from `signed_disclosure_pack`, never from the job's current pack, and render it only after checking that its SHA-256 equals `signed_disclosure_sha256`. A mismatch is a defect: the render fails closed (the receipt delivery ends `failed`, the read answers `500`, and an error is logged with the offer ID), and never shows another text. An accepted offer releases the job guard (§7.14), so staff may later change the job's country and with it its pack; the signed pack does not follow (test: an accept, then a new disclosure version in the pack, a change of the candidate's locale, and a change of the job's country to one of another pack, then the delayed receipt and a read of the answered offer both show the signed pack's text of the signed version in the signed locale, and its SHA-256 equals `signed_disclosure_sha256`).

**Accepting is one guarded transaction** (A2). Under the locks of §4 (candidate `FOR UPDATE`, application `FOR UPDATE`, offer `FOR UPDATE`, then the job and the opening as `jobs::openings::fill` takes them, then the `hired` stage `FOR SHARE`), it:

1. checks the offer is `sent_to_candidate`, not expired, and of the current link version, the candidate not anonymized and their current `email` digest equal to `recipient_email_sha256` (under the candidate `FOR UPDATE`), and the application not in a `rejected`-category stage (`409 offer-state-conflict`, §7.15; the move guard of §7.15 keeps this from happening, and the check makes the accept refuse rather than move a rejected application to `hired` if it ever did);
2. writes `accepted` with the signature evidence;
3. calls `jobs::openings::fill` on the reserved opening (job requisitions spec §7.5), so the opening becomes `filled` and the job becomes `filled` when it has no `open` opening left;
4. moves the application to the job's `hired` stage with the pipeline's move function (pipeline spec §7.4), from whatever stage it is in, with `moved_by: { kind: "candidate", id }` (A2); this writes the transition, the candidate's activity, the `hired` stage's automation runs and job, and, once ATS-004 S6 is merged, its live board event, exactly as any move does; when the application is already in `hired`, nothing moves, but the accept still adds 1 to the application's `revision` (§7.15), so a staff move prepared before the accept gets `409 stage-conflict`;
5. calls the onboarding seam's `launch` (§7.9): the Enterprise implementation writes the checklist, its items, and the `onboarding_invitation` email row; the Community implementation does nothing;
6. writes the `offer_accepted_receipt` email row for the candidate and an `offer_answered` row for the submitter and each approver, enqueues their delivery, and writes `offer.accepted` to `audit_logs`.

It commits all of these or none (test: a failure injected after each step leaves the offer `sent_to_candidate`, the opening `open`, the stage unchanged, and no checklist and no email row). Of an accept racing a withdrawal, exactly one commits (test). **Declining** writes `declined` with the reason and the note, the `offer_answered` rows, and `offer.declined`; it moves nothing and fills nothing.

### 7.8 Emails (CE, S2; onboarding kinds S3, S4)

Every email is an `offer_emails` row written in the transaction of its cause and delivered by the job `offers.email` (`{ organization_id, email_id }`) with the guard, claim, send, and fenced result write of ADR 0008 §2, at most 5 attempts, through the shared `EmailSender`, with the delivery guarantee of the pipeline spec §7.5. The guard step takes the candidate `FOR SHARE` and the row is `skipped` when the candidate is erased, its `link_version` is no longer current, the offer is withdrawn (for candidate kinds), or the user is deactivated, and also:

- **A candidate kind is bound to the address.** The guard sends only when the digest of the candidate's current `email` equals the row's `recipient_email_sha256`; otherwise it ends the delivery as `skipped` (`recipient_changed`) and sends nothing, so a staff resend is what reaches the corrected address. The correction itself already ends the `pending` and `sending` rows and raises the link versions (§7.6). A correction committed after the claim cannot stop an email already handed to `EmailSender`, but that email's link is refused at verification (§7.6, §7.10), so the old address never opens the offer or the onboarding room (P14).
- **An automated onboarding email carries a link only to the address the invitation was sent to.** `onboarding_reupload_requested` and `onboarding_document_alert` are written by a staff review or a check, not by a staff resend, so the guard, under the candidate lock it takes, compares the checklist's `invitation_sent_to_sha256` (§5.4) with the digest of the candidate's current `email`, in constant time. Only when they are equal does the email carry `{link}`. Otherwise (a correction since the last invitation, A to B to A included) the email still goes to the current address, with `{link}` replaced by the pack sentence `onboarding/contact_team.<locale>.txt`, which asks the candidate to contact the team for a new link, and it carries no token. A staff resend (§7.11) restores the binding. This is the interview scheduling spec's rule for reminders (its `sent_to_digest`). Test (S3): correct the address from A to B and back to A, then a re-upload request and, from S4, a document alert before any resend each reach A without a link or token; after a staff resend the next one carries a link that works.
- **A user kind needs the unit access held now.** `approval_request` is sent only while the user, by their current role and `business_unit_memberships`, has access to the offer's unit with `offers.approve` and `candidates.pii.read` there; `offer_answered` only with `offers.read` and `candidates.pii.read` there. Otherwise the row is `skipped` (`recipient_no_access`), since both name the candidate (test: the approver's membership of the unit is removed while the account stays active, and the queued `approval_request` is skipped and sends nothing).

| Kind | To | Language | Content |
| :--- | :--- | :--- | :--- |
| `approval_request` | each approver, at submit | the job's | job title, candidate name, revision, and a link to the offer in the app; no pay |
| `offer_sent` | the candidate, at send and resend | the candidate's | organization, job title, `expires_at`, and the link |
| `offer_accepted_receipt` | the candidate | the candidate's | the letter, the terms of `terms_snapshot`, the signature evidence (name, time in UTC, the offer snapshot SHA-256 of §7.5), and the disclosure version |
| `offer_answered` | the submitter and each approver | the job's | accepted or declined, with the decline reason code, never the note; a link to the offer |
| `onboarding_invitation` (S3) | the candidate, at launch and resend | the candidate's | organization, job title, `link_expires_at`, and the link |
| `onboarding_reupload_requested` (S3) | the candidate | the candidate's | the item's label, the staff note, and the link while the delivery binding holds (above) |
| `onboarding_completed` (S3) | the candidate | the candidate's | a confirmation |
| `onboarding_document_alert` (S4) | the candidate | the candidate's | the item's label, the outcome messages (§7.12), and the link while the delivery binding holds (above) |

A link in an email is computed by the delivery job from the row's `link_version`; it never appears in a row, a log, or an `audit_logs` detail. `audit_logs`: `offer.email_sent` with the kind and IDs, for every kind except `onboarding_document_alert`, whose only delivery record is its own erasable row (§7.12).

### 7.9 The onboarding seam and the launch (CE seam, EE implementation; S3)

`Extensions` gains `onboarding: Arc<dyn Onboarding>` (A4), alongside `PiiMasker`:

- `launch(&mut TenantTx, LaunchInput) -> Result<Option<OnboardingChecklistId>>`: called by the accept (§7.7). **Community:** returns `None` and writes nothing. **Enterprise:** resolves the checklist from the pack of the job's country and the offer's contract type (§6), writes `digital_onboarding_checklists` with `checklist_version`, one `onboarding_items` row per item of the checklist (applicability from no answers yet: items with a `when` are not applicable), and the `onboarding_invitation` email row, and writes `onboarding.launched` to `audit_logs`.
- `resolve(pack, contract_type, answers) -> Checklist` and `check_document(…)` (S4, §7.12) are the other two methods; the Community implementation answers `NotAvailable`.
- **Every onboarding route** (§7.10, §7.11) asks the seam first; in the Community build it answers `403 enterprise-feature` and reads nothing (test in both builds).

### 7.10 The onboarding room API (EE; S3, checks S4)

The candidate has no account: the onboarding link is the credential, as for the offer page.

- **The link** is `/onboarding/open#token=…`, derived like the offer link with the label `"onboarding-link"`, the checklist ID, and its `link_version` under `OFFER_LINK_KEY` (A3), and handled by the page the same way (`Authorization: Onboarding <token>`). It is accepted while the checklist is `in_progress`, its `link_version` is current, `link_expires_at` has not passed, the candidate is not anonymized, and the SHA-256 of the candidate's current `email`, read with the candidate `FOR SHARE` in the request's transaction, equals the checklist's `recipient_email_sha256`; otherwise the same `invalid-token`. The launch stores that digest under the candidate lock the accept holds, and the staff resend (§7.11) locks the candidate first and writes the current one, as for offers (§7.6, P14). A correction of the candidate's address adds 1 to `link_version` of the `in_progress` checklist (§7.6, **A correction ends every link**), so an onboarding link sent before it never works again, also after an A to B to A correction.
- **Operations** (public; an `OnboardingContext` of A3; the same rate limits as §7.6, plus 30 uploads per checklist per hour):

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/onboarding/current` | — | `200 OnboardingState` | `invalid-token` |
| `PUT /v1/onboarding/current/answers` | `{ <question_id>: "yes" \| "no" }` | `200 OnboardingState` | `409 onboarding-state-conflict` (an item already `accepted`), `422` |
| `PUT /v1/onboarding/current/tax-id` | `{ kind, value }` | `200 OnboardingState` | `422 tax_id.*` (the pack's person tax ID rule, checksum included), `422` (a kind the checklist does not declare) |
| `POST /v1/onboarding/current/items/{item_key}/document` | `multipart/form-data`, one file | `202 OnboardingState` | `413`, `415` (not an accepted content kind of the item, by magic bytes), `409` (item not applicable or already `accepted`), `422 onboarding.tax_id_required` (the item checks a tax ID and none is declared) |

- **`OnboardingState`** = `{ organization_name, job_title, locale, status, questions: [ { id, answer } ], declared_tax_id: { kind, kinds_allowed, on_file } | null, items: [ { key, applicable, required, accepts, status, file_name, uploaded_at, outcomes, reupload_note } ], notice: { document_check, privacy_portal_url } }`. Labels and hints come from the locale bundles by pack and key. It never returns a document's bytes, a tax ID value or digest, or any staff identity.
- **Answers** recompute every item's `applicable`; an item that becomes not applicable loses its document (row superseded, object queued for hard deletion). Answers cannot change once any item is `accepted`.
- **The declared tax ID** is validated by the pack's person tax ID rule, normalized, and stored as kind and keyed digest (A6). Declaring a different value re-checks every document of a tax-checked item (S4).
- **Uploads** check the magic bytes (shared core §5.4) and decode a PNG or JPEG within the limits of A5 and re-encode it in the same format **without metadata** (no EXIF, including location, XMP, IPTC, or text chunks) before anything is stored. Identity documents are then stored with the **durable upload intent** of the async screening spec §7.10 (ATS-008), so no object is ever left in storage that no row or deletion names:
  1. **Intent.** A short guarded transaction locks the candidate `FOR SHARE` and the checklist `FOR UPDATE`, refuses when the candidate is erased, the checklist is not `in_progress`, or the item is not applicable or already `accepted`, and inserts the `onboarding_documents` row with its `object_key`, `upload_state = pending`, `upload_start_by`, and its provenance `provenance_email_sha256`, copied from the checklist's `recipient_email_sha256` (§5.6). It commits before the storage write.
  2. **Storage write.** Immediately before the request, the API reads the database clock and starts the conditional write only while it is before `upload_start_by`; past it, it writes nothing and answers `503` with `Retry-After` (the candidate uploads again). The request is bounded by `ONBOARDING_UPLOAD_REQUEST_SECONDS` (default 30).
  3. **Confirm.** A second guarded transaction takes the same locks (the candidate `FOR SHARE`, then the checklist `FOR UPDATE`) and checks again:
     - **the credential:** the token's `link_version` still equals the checklist's, `link_expires_at` has not passed, and the checklist's `recipient_email_sha256` still equals the SHA-256 of the candidate's current `email`, read under that candidate lock. A staff correction of the address or a staff resend between the intent and the confirm fails this check: the confirm writes an `object_deletions` row for the key, deletes the row, and answers the `invalid-token` body;
     - **the state:** when the candidate was erased, the checklist left `in_progress`, or the item became not applicable or `accepted` meanwhile, it writes an `object_deletions` row for the key, deletes the row, and answers `409 onboarding-state-conflict`;

     otherwise it sets `upload_state = confirmed` and `uploaded_at`, marks the item's previous document superseded and queues its object for hard deletion (`object_deletions`), sets the item's `current_document_id`, and writes `onboarding.document_uploaded`. In S3 the document is `not_checked` and the item becomes `ready_for_review`; from S4 its check status is `pending`, the item becomes `checking`, and the check job is enqueued in this transaction (§7.12).
  - **Reconcile.** The job `onboarding.upload_reconcile` (every 5 minutes) finds every `pending` intent once `upload_start_by` plus `ONBOARDING_UPLOAD_REQUEST_SECONDS` has passed and the intent is older than `ONBOARDING_UPLOAD_RECONCILE_MINUTES` (default 30); it never touches an intent before that, so no request that started in time can land after it. In one transaction it writes an `object_deletions` row that deletes every version under the key, a second one for the same key due `ONBOARDING_UPLOAD_RECONCILE_MINUTES` later (for a request that a stalled process started late), and deletes the row. A storage write followed by a database failure, a crash, or a restart of the process before the confirm therefore never leaves an orphan object.
  - **Tests (S3):** a storage write that succeeds followed by a rolled-back confirm, and by a process restart before the confirm: in both, after the reconcile window (injectable clock) the object is deleted, in every version, and no row remains; a write attempted after `upload_start_by` stores nothing; a confirm after the candidate's erasure deletes the object; a staff correction of the address, and in a second test a staff resend, committed between the storage write and the confirm make the confirm answer `invalid-token`, queue the object in `object_deletions`, and leave no document row; a `pending` row never appears in `OnboardingState`, the staff routes, the export, or the check job.
- The room shows the **document-check notice** from the pack: uploads are read automatically, on Talvoro's own servers, only to check readability, document type, and the tax ID; the text read is discarded; a person reviews every document, and a failed check never rejects anything (P9).

### 7.11 Staff onboarding review (EE; S3)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/onboarding` | `onboarding.read` | `?status&cursor` | `200 { items, next_cursor }`: the unit's checklists with candidate, job, counts per item status | |
| `GET …/applications/{application_id}/onboarding` | `onboarding.read` | — | `200` checklist with items, documents, and outcomes | `404` |
| `GET …/onboarding/{checklist_id}/documents/{document_id}/download` | `onboarding.read` (`onboarding.manage` for a `sensitive` item) | — | `303` to a signed URL valid for 5 minutes | `404` |
| `POST …/onboarding/{checklist_id}/items/{item_id}/accept` | `onboarding.manage` | `{ item_revision }` | `200` checklist | `409 onboarding-state-conflict`, `409 onboarding-answers-open` |
| `POST …/onboarding/{checklist_id}/items/{item_id}/request-reupload` | `onboarding.manage` | `{ item_revision, note }` | `200` checklist | `409`, `422` (note 1 to 500 characters) |
| `POST …/onboarding/{checklist_id}/resend` | `onboarding.manage` | — | `200` checklist | `409` (not `in_progress`) |
| `POST …/onboarding/{checklist_id}/cancel` | `onboarding.manage` | — | `200` checklist | `409` |

- **Accept** is allowed from `ready_for_review` and `needs_attention`, and only once every question of the checklist is answered: the first acceptance freezes the answers (§7.10), so an acceptance while a question is open gets `409 onboarding-answers-open` and changes nothing, and the review page says which questions the candidate still has to answer. A checklist reviewed early can therefore always complete: answers stay open until the first acceptance, and from then on every question has an answer. Test (S3): an accept with a question open gets `409 onboarding-answers-open`; the candidate answers it; the accepts then complete the checklist, including when an answer made a further item applicable. Accepting a document whose check failed sets `accepted_with_failed_check` on the item row, which erasure deletes (§7.13); the acceptance writes `onboarding.item_accepted` to `audit_logs` with the acting user and IDs only, the same event whatever the check result, so the audit trail never says that a check failed (§7.12). `item_revision` (the current document ID) makes an accept fail with `409` when the candidate uploaded a newer document meanwhile. The last required, applicable item accepted, with every question answered, sets the checklist `completed`, writes `onboarding.completed`, and queues the `onboarding_completed` email.
- **Request re-upload** sets the item `reupload_requested` with the note and queues `onboarding_reupload_requested`.
- **Every download** writes `onboarding.document_downloaded` (who, which document, never its content). Signed URLs follow shared core §5.4.
- **Resend** locks the candidate first, adds 1 to `link_version`, writes the current digest as `recipient_email_sha256` and `invitation_sent_to_sha256` (never the provenance of a document already uploaded, §5.6), queues `onboarding_invitation`, and writes `onboarding.resent` naming the acting user (§7.6, **Who signs**).
- **Cancel** (a hire that fell through) ends the link and the checklist; documents stay until erasure or retention (§7.13).
- Candidate fields pass through `PiiMasker`; `sensitive` items show their status to `onboarding.read` but their document only to `onboarding.manage`.

### 7.12 `validate_onboarding_docs_job` and the OCR engine (EE; S4)

- **`OcrEngine`** (A5), in `ats-ee`: `read(content_kind, bytes) -> Result<OcrText, OcrError>`, where `OcrText = { text, mean_confidence (0 to 1), characters }` and `OcrError` is `Unsupported` or `Failed`. Implementations:
  - **`FixtureOcrEngine`**, deterministic: answers by the SHA-256 of the bytes from committed fixtures (text and confidence per fixture file), and for any other input returns empty text with confidence 0. Tests and the E2E server use it (`OCR_ENGINE=fixture`); A5 decides how a production server is kept from selecting it.
  - **One real adapter**, which reads PNG and JPEG **locally, on Talvoro's own servers**, with no network call and no external account (A5: the assumption is the `ocrs` engine with its models in `OCR_MODEL_DIR`, pinned by SHA-256). It answers `Unsupported` for PDF.
  - With `OCR_ENGINE=disabled` (the default when nothing is configured), uploads stay `not_checked` and go straight to a person.
- **The job** `validate_onboarding_docs_job` (queue `onboarding.validate_docs`, input `{ organization_id, document_id }`) is enqueued in the upload's transaction. It claims the document as ADR 0008 §2 claims a send, reads the object, calls the engine in the blocking pool with a 30-second limit, and writes the result in a fenced transaction that locks the candidate `FOR SHARE` and the checklist `FOR UPDATE`, and writes nothing when the document is superseded, the checklist is not `in_progress`, or the candidate is erased. At most 3 attempts; a `Failed` after the last attempt marks the document `not_checked` and the item `ready_for_review`. The text is dropped when the job step ends.
- **The checks**, in this order, on the text folded for case and diacritics:
  1. **Readability.** `unreadable` when `mean_confidence < 0.70`, fewer than 30 characters were read, or the image's shorter side is under 600 pixels (a setting each). An unreadable document gets no other check.
  2. **Document type.** `wrong_document_type` when the item has markers (§6.1) and none appears in the text at a word boundary.
  3. **Tax ID** (items with `tax_id_check`). The pure function `tax_ids::find_in_text(kind, text)` in `ats-core` (A6) returns every substring that, after removing the separators OCR keeps (spaces, dots, dashes, slashes), is a **valid** tax ID of the kind under the pack's rule (checksum included; SSN structure rules). `tax_id_not_found` when there is none; `tax_id_mismatch` when there are some and none has the declared digest; nothing when one matches.
- **Result.** No outcome: `passed`, item `ready_for_review`. Any outcome: `failed` with `check_outcomes`, item `needs_attention`, and the `onboarding_document_alert` email row. `Unsupported` (a PDF): `unsupported`, item `ready_for_review`. A `Failed` after the last attempt: `not_checked`, item `ready_for_review`.
- **One result-neutral event.** Every terminal outcome of a check (`passed`, `failed`, `unsupported`, and `not_checked` after the last attempt) writes the same `onboarding.document_checked` to `audit_logs`, with the same shape: the document, item, and checklist IDs only, no outcome code, no check name, no result, and no status. Everything that differs by result is in erasable storage: the outcome codes and `check_status` in the document row, the item's status, and the alert. **The alert and its delivery record** are the `onboarding_document_alert` row of `offer_emails`, which erasure deletes (§7.13), and its delivery writes no `offer.email_sent` audit event (§7.8); its delivery job carries `{ organization_id, email_id }` like every other kind. So the records that survive erasure are the same for a passed and a failed check. Test (S4): two candidates, one whose document passes and one whose document fails with the alert delivered, both erased; their retained `audit_logs` rows and `offer_emails` rows are equal apart from IDs and times, and no detail holds an outcome code.
- **Alerting at once.** The room polls `GET /v1/onboarding/current` every 2 seconds while an item is `checking`, for at most 60 seconds, then says the result will come by email. Each outcome has a translated message telling the candidate what to do (for example, for `unreadable`: "The photo is blurry or too small. Take a new photo in good light, with the whole document in the frame."). The candidate may upload again or leave the document for a person to review.
- **Never a rejection.** A check never changes an item to `accepted` or removes a document; only a person accepts (§7.11, P9).
- **Proptest (tax ID mismatch):** for every kind with a checksum or structure rule (`ssn`, `ein`, `cpf`, `cnpj` numeric and alphanumeric), for arbitrary valid declared IDs `d` and valid IDs `e ≠ d`, embedded with arbitrary formatting (with and without separators, OCR spacing) in arbitrary surrounding text: a text holding `e` and not `d` gives `tax_id_mismatch`; a text holding `d` gives no tax outcome, whatever else it holds; a text holding only a one-character change of `d` that is not valid gives `tax_id_not_found`; a text holding a one-character change of `d` that is valid gives `tax_id_mismatch`. No generated case without `d` ever passes.

### 7.13 Candidate data (CE; S2, S3)

- **Providers** (consent and privacy spec §7.6): S1 registers a provider claiming `job_offers` and `offer_approvals`, with export and erasure of what S1 writes; S2 adds `offer_emails` and the answer columns; S3 adds `digital_onboarding_checklists`, `onboarding_items`, and `onboarding_documents`. The schema test of unclaimed `candidate_id` tables passes from S1 on.
- **Export.** The candidate's offers with the letter, the terms, the answer, and the signature evidence; onboarding items with their status and outcomes, and each confirmed document with its metadata (item, file name, content kind, size, upload time). Never approval comments or approver identities.
  - **An offer is listed only once it was sent.** The export, for the portal and for staff alike, lists an offer, with its letter, terms, answer, and signature evidence, only from `sent_to_candidate` on, that is, only while its `sent_at` is set (so an offer later accepted, declined, expired, or withdrawn after the send stays listed). A `draft`, `pending_approver`, or `approved` offer, and one withdrawn before the send, is not listed, not even as metadata: its pay and letter were never put to the candidate and can still change. Staff answer a request for material that was never sent outside the export. Test (S1, S2 for the send): one offer of the candidate in each of `draft`, `pending_approver`, `approved`, and `sent_to_candidate`, each with a pay canary (a distinct amount) and a letter canary; the export, read through the portal and through staff, contains the two canaries of the `sent_to_candidate` offer and none of the other three.
  - **Provenance, not the delivery binding.** Staff with `candidates.manage` (an API key too) can change the candidate's address, and the portal issues its session to the current one, while identity and health documents are readable by users with `onboarding.read` or `onboarding.manage` only (§7.11), and an offer's pay and signature evidence by users with `offers.read`. A routine resend rewrites the delivery binding (`recipient_email_sha256`) to the current address, so the export never reads it. It reads the **provenance**, which nothing rewrites: the address an offer was first sent to (`job_offers.provenance_email_sha256`) and the address a document's upload credential was issued to (`onboarding_documents.provenance_email_sha256`). Under the candidate lock of the export, for the portal and for staff alike, with the digest of the candidate's current `email`:
    - an offer is listed only while its provenance equals that digest; otherwise nothing of it is listed, not even as metadata;
    - a confirmed document's one-hour signed URL is listed in `files` only while its provenance equals that digest; otherwise only its metadata is listed (item, file name, content kind, size, upload time).
    - When either rule leaves something out, this provider's section of the export has `status: "partial"` and a translated note that the rest is available from the team; otherwise `status: "complete"`. A legitimate change of address takes the manual path of the career site spec for submissions made under an earlier address: staff, who still see every offer and document in the app, answer the request outside the export after confirming the person.
    - This is the rule the career site spec applies to submissions (their `email_sha256`). Test (S2 for offers, S3 for documents): with an offer sent to A and a document uploaded under A, an API key with `candidates.manage` changes the address to B, then staff resend the offer and the onboarding invitation to B; a portal session issued to B exports no earlier offer and no file URL of the document uploaded under A, with `status: "partial"`, and a document then uploaded under B is listed with its URL; corrected back to A, the offer and the URL of A's document return, and B's document is listed without its URL.
- **Erasure** follows the consent and privacy spec §7.6, including the Country Pack's legal hold, which schedules an erasure requested during the hold to its end. It holds the candidate lock first, then locks the candidate's offers and checklists `FOR UPDATE` in the order of §4, and in its one transaction:
  - **withdraws a live offer.** An offer in `draft`, `pending_approver`, `approved`, or `sent_to_candidate` becomes `withdrawn` with `withdrawn_reason = 'candidate_erased'`, which releases the opening it reserved (§7.14), and every `pending` approval row of it becomes `superseded`. An erased candidate never leaves an opening reserved or an approver asked to sign off on an offer to nobody (P15). `audit_logs`: `offer.withdrawn` with the reason, IDs only.
  - **clears offers.** Every offer, whatever its status, keeps its row, status, amounts, currency, period, timestamps, the disclosure hash, pack, and version (offer dashboards count them) and, in one `UPDATE` that also sets `erased_at`, loses `letter_body`, `rendered_letter`, `terms_snapshot` (it repeats the additional terms), `additional_terms`, `letter_sha256`, `signed_letter_sha256`, `signature_name`, `signed_disclosure_locale`, `signature_ip`, `signature_user_agent`, `decline_note`, `recipient_email_sha256`, and `provenance_email_sha256`. The `CHECK` constraints of §5.1 do not apply those fields once `erased_at` is set, so this `UPDATE` never fails and never rolls the erasure back. Their `offer_approvals` rows keep the decision and its time and, in one `UPDATE` that sets their `erased_at`, lose `comment` (staff free text can name the candidate) and `letter_sha256`.
  - **clears every copy of the snapshot digest.** The digest of the canonical offer snapshot (§7.5) is a fingerprint of the candidate's name, pay, and letter, which anyone holding a guess can confirm, so no copy survives: the offer's `letter_sha256` and `signed_letter_sha256` and every approval row's `letter_sha256` are cleared above, and no `audit_logs` detail, email row, or job payload of this epic ever holds it. No integrity commitment is kept after erasure: the letter and the signature it would prove are gone with it.
  - **clears onboarding.** Checklists lose `declared_tax_id_digest`, `recipient_email_sha256`, and `invitation_sent_to_sha256`, have `answers` set to an empty object (an answer such as `eu_eea_ch_national` is a nationality), and become `cancelled`, keeping only their row with its status and times; every document row, `pending` intents included, is deleted, and its object queued for hard deletion of every version (`object_deletions`), with a second deletion of the same key due `ONBOARDING_UPLOAD_RECONCILE_MINUTES` after `upload_start_by` plus `ONBOARDING_UPLOAD_REQUEST_SECONDS` for a `pending` intent, so an upload that started in time and lands late is deleted too; then every `onboarding_items` row of the checklist is deleted. An item row's `applicable`, `status`, and review state reveal the answers (the residence and work permit item applies only to a non-national), and its `reupload_note` is staff free text, so none of it is kept.
  - **ends the emails.** Every `onboarding_document_alert` row of the candidate is deleted, whatever its status (its existence would say that a check failed, §7.12); a delivery in flight for a deleted row finds no row at its fenced result write and writes nothing. Every other `offer_emails` row of the candidate, whatever its status (`pending`, `sending`, `sent`, `skipped`, `failed`), loses `recipient_email_sha256`, and `pending` rows become `skipped` (`candidate_erased`). A delivery in flight never restores the digest: its fenced result write (ADR 0008 §2) sets only the status, `message_id`, and the claim columns, and a write that lost its claim changes nothing.
  - A job or an upload in flight either commits first and is erased, or sees the candidate anonymized and writes nothing.
- **Erasure tests:** an erasure of an offer in each of the seven statuses commits (none refused by a constraint), with a PII canary (the candidate's full name) in the letter, the additional terms (and so in `terms_snapshot`), an approval comment, the signature name, and the decline note, each absent afterwards; every stored copy of the snapshot digest (the offer's `letter_sha256` and `signed_letter_sha256`, and `letter_sha256` on each approval row of every revision) is null afterwards, the digest computed before the erasure is found in no column of the database and no `audit_logs` detail, and the offer's `provenance_email_sha256` is null; each formerly live offer is `withdrawn` with `candidate_erased`, its pending approvals `superseded`, and its opening free for a new offer of another application; onboarding with the canary in a re-upload note and a `yes` answer to `eu_eea_ch_national`, both absent afterwards, and a `pending` upload intent whose object is deleted; two otherwise identical applicants who answered `eu_eea_ch_national` with `yes` and `no` are erased, and every row retained for their checklists is equal apart from IDs, and no `onboarding_items` row remains for either; after a failed document check (S4), the `onboarding.document_checked` event survives erasure and its details hold IDs only, with no outcome code; and the result-neutral test of §7.12 (S4): a passed and a failed check, alert delivered, leave equal retained `audit_logs` and `offer_emails` rows after erasure.
- **Activity.** Creating, submitting, and sending an offer are staff hiring events that set the candidate's `last_activity_at` (pipeline spec §4); each takes the candidate `FOR UPDATE` first (ADR 0008 §3), never `FOR SHARE` followed by a write. The accept sets it through the stage move. Nothing else of this epic writes the candidate row. Nothing the candidate does in the onboarding room changes it.

### 7.14 Guards on jobs and openings (amends the job requisitions spec §7.4 and §7.5; S1)

While an offer in `pending_approver`, `approved`, or `sent_to_candidate` reserves an opening, these get `409 job-state-conflict` with `detail` saying that an offer holds the opening, and change nothing: filling or cancelling that opening by hand, and unpublishing or closing its job. Each takes the job lock first and then reads the live offers of the job, so a guard and an offer write never both commit in a way that leaves an offer on a closed job or a cancelled opening (test with two connections). Withdrawing the offer releases the opening.

### 7.15 A live offer and the `rejected` stage (amends the pipeline spec §7.4; S1)

An application with a live offer cannot be rejected, and an application in `rejected` cannot get or keep a live offer, so an accept never moves a rejected application to `hired` (P13).

- **The move guard.** A single move or a bulk move whose target stage has the category `rejected` refuses, with `409 offer-live` (§4) naming the `offer_id` and a `detail` saying that a live offer holds the application and must be withdrawn first, when the application has an offer in `pending_approver`, `approved`, or `sent_to_candidate`. A bulk move stays all or nothing: it moves none and lists every such item with its `offer_id`. Moves to any other stage are not affected.
- **The lock.** The move function (pipeline spec §7.4, ATS-004 S1) reads the application's live offers after it locks the application `FOR UPDATE` and before it locks the target stage, the order of §4 (candidate, application, offer, …, stage). Create, submit, and send hold the application `FOR SHARE`, and accept holds it `FOR UPDATE`, so each of them and a move to `rejected` serialize on the application row: whichever commits second sees the other's result (the live offer, or the `rejected` stage) and refuses.
- **The offer side.** Create, submit, and send refuse an application in its job's `rejected`-category stage with `409 offer-state-conflict` (create: §7.2; send: §7.6); accept refuses the same way (§7.7 step 1). Recall, reopen, edit, and withdraw are allowed, so a draft left on a rejected application can still be withdrawn. Declining is allowed.
- **An accepted offer is not live.** It does not block a later staff move of the hired application, to `rejected` or any other stage, and the opening it filled stays `filled`: undoing a hire (releasing the opening, ending onboarding) is Phase 2 (§12).
- **The application revision (amends the pipeline spec §7.3 and §7.4; S1).** An application can already be in `hired` when its offer is accepted (staff moved it there first), and then the accept moves nothing, so comparing `from_stage_id` alone would let a staff move prepared while the offer was live, to `rejected` or any other stage, commit after the accept as if the candidate had not just signed. So:
  - `applications` gains `revision` (bigint, default 0). Every committed move adds 1, and so does every accept (§7.7 step 4), also when the stage stays the same.
  - The pipeline card, the application response, and `GET …/candidates/{candidate_id}/applications` carry `revision`. A single move request carries `expected_revision`, and each item of a bulk move does too; both are required.
  - The move function compares, under the application lock, `from_stage_id` with `current_stage_id` and `expected_revision` with `revision`. A mismatch of either is stale and gets the existing `409 stage-conflict`, whose body also carries the current `revision` (a bulk move moves none and lists every stale item). Moves made by the server itself (the accept's move to `hired`) compare nothing and add 1.
  - S1 changes the move route, the board's and the drawer's move calls (ATS-004 S4) to send the revision they read, and their tests; whichever of this slice and ATS-004 S1 or S4 lands second makes the change.
- **Tests (S1, with two connections):** (a) a move to `rejected` and a `submit` of the same application's `draft` offer start together; exactly one commits, and either the application is in `rejected` and the offer still `draft` (the submit got `409 offer-state-conflict`) or the offer is `pending_approver` and the application in its old stage (the move got `409 offer-live`); (b) a move to `rejected` racing an accept (with S2's accept, so this test lands in S2): exactly one commits, and the application is never in `hired` with `rejected` as its previous stage written by the accept; **(b′) the already-hired case** (S2): an application already in `hired` with a `sent_to_candidate` offer; staff read its `revision` `r`; a move to `rejected` with `from_stage_id` = `hired` and `expected_revision = r` and the candidate's accept start together, both orders forced: with the move first, it gets `409 offer-live` (the offer is still live) and the accept then commits; with the accept first (revision `r + 1`, stage unchanged), the move gets `409 stage-conflict` with `revision: r + 1`. In both orders the application ends in `hired`, the offer `accepted`, and no transition to `rejected` is written; (c) a bulk move to `rejected` of three applications, one with a live offer, moves none and lists that item; (d) a move with a stale `expected_revision` and the current `from_stage_id` gets `409 stage-conflict` and moves nothing.

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Offers, approvals, the dispatch lock, letters, the candidate offer page, e-sign acceptance, the atomic accept, offer emails, and the offer pages | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/` |
| Onboarding tables, routes, uploads, and the room and review pages (storage and plumbing) | CE code, active only in the Enterprise build | `ats-core`, `ats-api`, `frontend/` |
| Checklist resolution, the launch, the document checks, `OcrEngine` and its adapters | EE | `crates/ats-ee` (through `Extensions`) |
| Checklist data, markers, and vectors | data in the Country Packs | `crates/ats-core/src/country_packs/<id>/onboarding/` |

- The Community build answers every onboarding operation with `403 enterprise-feature`, launches nothing on accept, and hides the onboarding pages (`Me.edition`). The Enterprise build composes the Enterprise `Onboarding` in `talvoro-ee`, as for `PiiMasker`.
- The checklist data sits in the packs because `CLAUDE.md` §1 allows non-English text only there; `ats-ee` reads it and holds no non-English text (A4).
- The edition parity transcript gains an offer created, submitted, approved, sent, and accepted (S2), which both builds must reproduce; the transcript excludes the onboarding operations, whose edition difference is asserted by their own tests.
- `client_reviewer` (EE) gets no offer or onboarding permission.

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → S2 → (S3, S5) → S4 → S6**. Backend engineers take S1 to S4; the frontend engineer takes S5 as soon as S2 is merged, in parallel with S3 and S4, and S6 after S4. S1 delivers the staff offer contract and S2 the send and candidate page contract, which S5 builds on; S5 does not wait for the onboarding slices. S1 and S3 also wait for the portal follow-up `talvoro-gil` (ATS-002: portal links and sessions end when the candidate's email changes), because the export of offers and onboarding documents to a portal session relies on it (§11.4).

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Size (changed lines, estimate) | Depends on | Waits for |
| :--- | :--- | :--- | :--- |
| S1 Offers API, approval gate, and the dispatch lock (the API contract) | 2,300 | ATS-003 S3 (`jobs::openings::fill`, the job and opening transitions it guards); ATS-004 S1 (`applications`) | ADR: A1 |
| S2 Sending, the candidate offer page API, e-sign acceptance, and the atomic accept | 2,200 | S1 | ADR: A2, A3 |
| S3 Onboarding checklists, the room, uploads, and staff review (EE) | 2,500 | S2; ATS-005 S2 (the tax ID digest) | ADR: A4, A6 |
| S4 `validate_onboarding_docs_job` and the OCR engine (EE) | 1,600 | S3 | ADR: A5, A6 |
| S5 Offer pages and the candidate offer page | 2,000 | S1, S2 (the contracts it builds on); ATS-004 S4 (the application drawer) | — |
| S6 Onboarding room and review pages, and the epic's journey (EE) | 1,800 | S3, S4, S5 | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-003 S3, S4, S6, S7; ATS-004 S1 to S8; ATS-005; ATS-006; ATS-008; ATS-011; ATS-012 |
| :--- | :--- |
| S1 | Tables: `jobs`, `job_openings` (the guards of §7.14 change the ATS-003 S3 transition functions in `crates/ats-core/src/jobs/`), `applications` (the move guard and the `revision` column of §7.15 change the ATS-004 S1 move function and move routes in `crates/ats-core/src/pipeline/` and `crates/ats-api/src/routes/`; ATS-004 S2, S6, S7 and ATS-005 S2 change them too), the board's and the drawer's move calls (`frontend/src/routes/_app/jobs/`, ATS-004 S4; they send `expected_revision`), `candidates` (activity), `audit_logs`. Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004, ATS-005, ATS-008, ATS-011, and ATS-012 add permissions), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the problem types (`crates/ats-api/src/error.rs`), the Country Pack directories (`crates/ats-core/src/country_packs/*/offers/`, new; ATS-005, ATS-008, ATS-011, ATS-012 add their own subdirectories), the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`), the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Tables: `job_openings` and `jobs` (through `jobs::openings::fill`), `applications` and `stage_transitions` (the move to `hired`; the `candidate` principal kind in `moved_by`), `stage_automation_runs`, `pipeline_events` once ATS-004 S6 is merged. Files: the pipeline move function in `crates/ats-core/src/pipeline/` (ATS-004 S2, S6, S7), `crates/ats-workers/src/lib.rs` (the `offers.email` job; ATS-002 S7, ATS-004 S2, ATS-012 add jobs there), the API router and startup (the `OfferContext` and `OFFER_LINK_KEY`), the provider list (`crates/ats-core/src/privacy/registry.rs`), the edition parity transcript, `docs/deployment/`, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S3 | Files: `crates/ats-core/src/extensions.rs` and `crates/ats-ee/` (ATS-001 S11a adds `SsoProvider` there), the Country Pack directories (`*/onboarding/`, new), the tax ID module (`crates/ats-core/src/country_packs/tax_id.rs`; ATS-005 S2 adds the digest), the image re-encoding without metadata (ATS-006 S2 needs the same function: whichever lands second reuses the first), `Cargo.toml`/`Cargo.lock` (an image codec if not already present), the provider list, the role matrix, the locale bundles, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S4 | Files: `crates/ats-ee/` (`OcrEngine`, its adapters), `crates/ats-ee/Cargo.toml` and `Cargo.lock` (the OCR engine), `crates/ats-workers/src/lib.rs` (the validation job), `.github/workflows/` (fetching the pinned OCR models for the adapter's test, if A5 keeps them out of the repository; the CTO owns that change), `docs/deployment/`. |
| S5 | Files: the application drawer (`frontend/src/routes/_app/jobs/` and the S4 board components of ATS-004; ATS-004 S5, ATS-011, and ATS-012 add sections there), the router tree (a new `offers` route and the public `/offer/open` route), the header navigation, the locale bundles. |
| S6 | Files: the application drawer, the router tree (`/onboarding` and the public `/onboarding/open`), the locale bundles, the E2E fixtures (`frontend/e2e/fixtures/`, the OCR fixture images). |

### S1. Offers API, approval gate, and the dispatch lock (backend; full gate)

Depends on: ATS-003 S3, ATS-004 S1. Delivers the staff offer contract that S5 builds against.

1. Migration adds `job_offers` (with S2's columns, all nullable or defaulted, so S2 adds no migration for them) and `offer_approvals` per §5.1 and §5.2, under forced row-level security, with the `CHECK` constraints and the two partial unique indexes; the schema test covers both tables.
2. The operations of §7.2 with their locks, validations, and `audit_logs` actions; `offers.read`, `offers.manage`, and `offers.approve` in the role matrix, its snapshot, the multi-tenant spec §6.2 table, and `GET /v1/roles`; an admin API key gets `offers.read` and `offers.manage` and never `offers.approve` (property test).
3. The state machine of §7.3: every transition a conditional update; separation of duties with the owner exception and `self_approved`; an approver who lost `offers.approve` gets `403 not-an-approver`; races (two approvals of the last pending row, approve against recall, reject against approve) leave exactly one winner (tests with two connections); **key submission:** a non-owner recruiter creates an API key, submits through it naming themselves as approver, and gets `422 offer.self_approver_not_allowed`; named by another submitter's key and approving after the key's submission, the key's creator gets `403 self-approval-not-allowed`; an owner who created the key may approve with `self_approved: true`.
4. The offer letter of §7.5: the pack templates in `en-US` and `pt-BR` for every pack, the placeholders, the formatting rules, `offer.unknown_placeholder`, `offer.placeholder_without_value`, and `offer.term_missing_from_letter` (one test per term), rendering, `terms_snapshot`, and the canonical offer snapshot digest at submission, bound by every approval (determinism test; a test vector per pack and language with the canonical bytes and the digest; the test of §7.5 that a change of only the sign-on bonus changes the digest while the letter bytes stay equal, and approvals of the earlier digest do not count).
5. Pay findings of §7.4 (one test per finding).
6. The guards of §7.14 on the ATS-003 transitions, each with a test, including the two-connection test.
7. **A live offer and the `rejected` stage (§7.15):** the move guard in the pipeline move function (single and bulk, `409 offer-live` naming the offer), create, submit, and send refused for an application in a `rejected`-category stage, and tests (a), (c), and (d) of §7.15 with two connections; **the application revision of §7.15**: the `revision` column, `expected_revision` required on single and bulk moves, `409 stage-conflict` carrying the current `revision`, `revision` on the card, the application response, and the candidate's application list, and the board's and the drawer's move calls sending it (their existing tests and E2E pass); `GET /v1/me/offer-approvals` filtered on the unit access and `offers.approve` held now, with tests (a), (b), and (c) of §7.2.
8. **Candidate data from S1 (§7.13):** the provider claiming `job_offers` and `offer_approvals` (the schema test of unclaimed `candidate_id` tables passes), export of sent offers only, and only while their provenance is the current address (the four-status canary test of §7.13, with the `sent_to_candidate` offer written by the test-only `send` of item 9, which also writes `provenance_email_sha256`), and erasure with `erased_at` and the `CHECK` rules of §5.1 that hold only while it is null; erasure clears every stored copy of the snapshot digest, on the offer and on every approval row (the test of §7.13 that the earlier digest is found nowhere); erasure withdraws a live offer (`candidate_erased`), supersedes its pending approvals, and releases its opening; the PII canary test over a `draft`, a `pending_approver`, an `approved`, and a `withdrawn` offer, approval comments included.
9. **Dispatch lock property test (§7.3)** over the S1 operations, with a test-only `send` that calls the same `ats-core` transition function S2 exposes, and the `CHECK` constraints asserted by direct SQL that tries to write a sent row without an approval (refused with SQLSTATE `23514`).
10. Cross-tenant proptest over the new operations and tables; route coverage; the edition parity transcript gains an offer created, submitted, and approved.

### S2. Sending, the candidate offer page API, e-sign acceptance, and the atomic accept (backend; full gate)

Depends on: S1.

1. `send` and `resend` of §7.6 with the dispatch lock, `OFFER_LINK_KEY` (startup refuses a missing or short key; `docs/deployment` states rotation), the derived token, `recipient_email_sha256`, and `offer_emails` with the `offers.email` job (§7.8, ADR 0008 §2 claim pattern; Mailpit integration test per kind of this slice); the delivery guards of §7.8: the address-change test of §7.6 (old link refused, a delayed email skipped as `recipient_changed`, a resend reaching the new address), the correction of §7.6 in the candidate update (the A to B to A test for the offer link and a queued `offer_sent` row), the attribution test of §7.6 (**Who signs**: `candidate.updated` with `email_changed`, `offer.sent`, and `offer.resent` each naming the acting user) and the unit-membership test of §7.8 (a queued `approval_request` skipped as `recipient_no_access`).
2. The public operations of §7.6 with `OfferContext`: token verification in constant time; one `invalid-token` body for every refused case (unknown, tampered, older version, withdrawn, anonymized, past the 30-day read window), asserted equal byte for byte; rate limits; `Origin` checks; `offer.viewed` once per version.
3. Expiry against the database clock (tests with the injectable clock and a stopped worker); decline allowed after expiry; resend revives.
4. Acceptance of §7.7: the signature binds the canonical offer snapshot of §7.5 (`OfferState` reads `terms` from `terms_snapshot`; the end-to-end test of §7.5: after a sign-on bonus change and a new submission, an accept with the earlier digest or with the SHA-256 of the letter alone gets `422`, and `signed_letter_sha256` is the new snapshot's digest; the receipt shows the snapshot's terms), the signature evidence with the disclosure pack, version, and locale, the immutable disclosure versions and their lock file (§6.4), the hash check before every render (fails closed), the delayed receipt test across a new disclosure version, a locale change, and a change of the job's country to another pack, the hash checks, the idempotent retry; **the atomic accept**: fill, the move to `hired` with the `candidate` principal kind, the seam's `launch` (Community: nothing), the email rows, and `audit_logs`, all or nothing (failure injection after each step); accept racing withdraw; accept racing a move to `rejected` (test (b) of §7.15, two connections), the already-hired case (test (b′) of §7.15: the accept adds 1 to the application's `revision` without a move, and a move prepared before it gets `409 stage-conflict`), and accept refused with `409 offer-state-conflict` for an application in a `rejected`-category stage; the job becomes `filled` when the reserved opening was its last `open` one, and stays `open` otherwise (tests).
5. Decline with reason and note; `offer_answered` without the note.
6. The candidate data provider of §7.13 extended to `offer_emails` and the answer columns: export by provenance (the offer half of the provenance test of §7.13: A to B, a resend to B, a portal session at B exports no earlier offer and `status: "partial"`; corrected back to A, the offer returns), erasure (fields cleared, rows kept, the snapshot digest and the provenance null afterwards, `signed_letter_sha256` included), the legal hold, and the erasure tests of §7.13 over all seven statuses, including a `sent_to_candidate` offer withdrawn with its opening released and an `accepted` offer erased without a constraint failure, with the canary in the letter, the signature name, the decline note, and an approver's `comment`, each absent after erasure while the approval row's decision stays; `recipient_email_sha256` is null afterwards on an email row in each of `pending`, `sending`, `sent`, `skipped`, and `failed`, and a delivery whose fenced result write runs after the erasure leaves it null.
7. The dispatch lock property test extended with send, accept, and decline; the edition parity transcript gains send and accept; cross-tenant proptest; route coverage.

### S3. Onboarding checklists, the room, uploads, and staff review (backend, EE; full gate)

Depends on: S2, ATS-005 S2 (the tax ID digest, A6).

1. Migration adds `digital_onboarding_checklists`, `onboarding_items`, and `onboarding_documents` per §5.4 to §5.6 (with S4's check columns), under forced row-level security; the schema test covers them.
2. The pack data of §6 for `us`, `eu`, `br`, and `generic` (`checklists.toml`, `markers.tsv`, `vectors.tsv`), the `en-US` and `pt-BR` labels and hints in the locale bundles, and `checklist_version`.
3. The `Onboarding` seam in `Extensions` with the Community implementation (§7.9) and the Enterprise implementation in `ats-ee` (`launch`, `resolve`), composed by `talvoro-ee`; the accept of S2 launches a checklist in the Enterprise build and none in the Community build (tests in both builds).
4. **Completeness proptest (§6.3)**, both properties, in `cargo test -p ats-ee --features enterprise`.
5. The room operations of §7.10 with `OnboardingContext`: answers, the declared tax ID (digest only; a canary test finds the value nowhere in the database, logs, or responses), uploads with magic bytes, the metadata-free re-encoding (test: an uploaded JPEG with EXIF GPS data is stored without any EXIF segment), the durable upload intent with `onboarding.upload_reconcile` and its tests (§7.10), the confirm that verifies the link again (the correction and resend tests between the storage write and the confirm), superseding, the link bound to `recipient_email_sha256` (an address change ends it; a staff resend writes the new digest and `onboarding.resent`), and the correction of §7.6 extended to `in_progress` checklists (the A to B to A test for the onboarding link, and `invitation_sent_to_sha256` cleared), and the `invalid-token` cases.
6. Staff review of §7.11: list, read, download with `onboarding.document_downloaded`, `sensitive` items limited to `onboarding.manage`, accept with `item_revision` and `409 onboarding-answers-open` while a question is open (the test that a checklist reviewed early still completes), request re-upload, resend, cancel, completion; `onboarding.read` and `onboarding.manage` in the role matrix (users only).
7. The onboarding email kinds of S3 (Mailpit tests), with the delivery binding of §7.8 (the A to B to A test: a re-upload request before a resend reaches A with no link, the one after a resend with a link that works). Every onboarding operation answers `403 enterprise-feature` in the Community build (test over the route list).
8. The candidate data provider of §7.13 for onboarding: export with signed URLs (confirmed documents only, and only while the document's `provenance_email_sha256`, written by the upload intent, is the current address: the document half of the provenance test of §7.13, with an API key changing the address from A to B, a resend to B, no URL for the document uploaded under A and `status: "partial"`, a document uploaded under B listed with its URL, and back to A the reverse), erasure (objects queued and hard-deleted, every version, `pending` intents included with their delayed second deletion; `answers` empty with a `yes` answer to `eu_eea_ch_national` absent afterwards, `declared_tax_id_digest` and `recipient_email_sha256` null, and a `reupload_note` carrying the candidate's full name as a canary absent after erasure; the item rows deleted, with the test of two applicants who gave opposite answers to `eu_eea_ch_national` and keep equal rows), legal hold; cross-tenant proptest; route coverage.

### S4. `validate_onboarding_docs_job` and the OCR engine (backend, EE; full gate)

Depends on: S3.

1. `OcrEngine` with `FixtureOcrEngine`, the real local adapter of A5, and `OCR_ENGINE` (`fixture`, the adapter's name, `disabled`); the adapter's contract test reads committed sample images (a clear one, a blurred one) and asserts readable text and a low confidence respectively; no network call (test with the network disabled for the process, as A5 decides).
2. The job of §7.12: enqueued in the upload transaction, claim and fenced write, the 30-second limit, 3 attempts, the skips (superseded, cancelled, erased), and the text dropped (a canary in a fixture's text is absent from the database, the logs, and every response).
3. The checks of §7.12 in order, with one test per outcome and per item kind, and a re-check of tax-checked documents when the declared tax ID changes.
4. `tax_ids::find_in_text` in `ats-core` and the **tax ID mismatch proptest** of §7.12.
5. The alert: item `needs_attention`, the `onboarding_document_alert` email (Mailpit) with the delivery binding of §7.8 (after an A to B to A correction and before a resend, the alert reaches A with no link or token), **one result-neutral `onboarding.document_checked`** (§7.12) for every terminal outcome (`passed`, `failed`, `unsupported`, `not_checked` after the last attempt), each with the same shape and IDs only, and no `offer.email_sent` event for the alert; the erasure tests: after a failed check and the candidate's erasure, the `onboarding.document_checked` event remains and its details contain no outcome code (each code of §7.12 searched for in the details), the alert row is deleted, and the result-neutral test of §7.12 (a passed and a failed check, alert delivered, both candidates erased) finds their retained `audit_logs` and `offer_emails` rows equal apart from IDs and times; a staff acceptance of a document whose check failed writes the same `onboarding.item_accepted` as any other (§7.11).
6. `docs/deployment` states `OCR_ENGINE`, the model files and their checksums, and the limits.

### S5. Offer pages and the candidate offer page (frontend)

Depends on: S1 and S2 (the staff offer contract and the send and candidate page contract); ATS-004 S4 (the application drawer). It runs in parallel with S3 and S4.

1. The application drawer gains an **Offer** section (`offers.read`): the live offer with its status, terms, letter, approvers and their decisions, pay findings, and answer; "Create offer" (`offers.manage`) when there is none, with the job's open openings to choose from.
2. The **offer editor**: opening, contract type (from the job profile), start date, currency, amounts entered in major units and converted to minor units with the currency's exponent (no floating point), period, sign-on bonus, variable pay target, additional terms, the letter with a placeholder list and a live preview, approvers picked from the unit's member directory among users with `offers.approve`, and the answer window; server `422` pointers shown on their fields, translated.
3. **Actions** by status, each with confirmation where it ends something: submit, recall, reopen, send, resend, withdraw; an approver sees approve and reject (comment required) on the current revision; "Send" is shown only in `approved`, and a `409 offer-state-conflict` from a stale page shows the current status.
4. `/offers` lists the active unit's offers with status filters, and a **My approvals** view of `GET /v1/me/offer-approvals`; both link to the drawer.
5. **The candidate offer page** `/offer/open#token=…` (public, outside the app shell, in the offer's language, Light and Dark): the token handling of §7.6; the organization, job, terms with amounts formatted by `Intl`, and the letter; the e-signature disclosure; the typed-name field and the agreement checkbox; accept and decline (reason, optional note); the expired, answered, and invalid-link states, translated.
6. Every interactive element has a deterministic `data-testid` (REL-07); semantic tokens only.
7. Playwright E2E (`frontend/e2e/offers.spec.ts`), with two browser contexts: a recruiter creates and submits an offer with a hiring manager as approver; **the approval gate**: the recruiter sees no "Send" while it is pending, and a forced send through the API answers `409 offer-state-conflict`; the hiring manager, in the second context, approves from My approvals; the recruiter sends; the candidate's email reaches Mailpit; the candidate opens the link, **signs and accepts**; the application shows in `hired`, and the job page shows the opening `filled` and the job `filled` (its only opening). In `en-US` and `pt-BR`, Light and Dark.

### S6. Onboarding room and review pages, and the epic's journey (frontend, EE)

Depends on: S3, S4, S5. Runs against the Enterprise origin (`enterpriseAppOrigin`) with `OCR_ENGINE=fixture`.

1. **The onboarding room** `/onboarding/open#token=…` (public, outside the app shell, in the candidate's locale, mobile-first, Light and Dark): the token handling of §7.10; the questions; the tax ID field labelled for its kind; one card per applicable item with its label, hint, accepted formats, status, and an upload control that offers the camera on a phone; the document-check notice; while an item is `checking`, a progress state polled per §7.12; each outcome's translated message with "Upload again"; re-upload notes from staff; the completed and invalid-link states.
2. **Staff review**: the drawer's **Onboarding** section and `/onboarding` (the unit's checklists): items with status, outcomes, and the document opened through the download route; accept (with a confirmation that names a failed check when there is one), request re-upload with a note, resend, cancel. Hidden in the Community build (`Me.edition`), with the translated Enterprise note.
3. `data-testid`s and semantic tokens as in S5.
4. **Playwright E2E, the epic's journey** (`frontend/e2e/onboarding.spec.ts`, Enterprise origin): the offer approval gate and the e-sign acceptance as in S5 for a US `full_time` job; the opening and the job are `filled`; the onboarding invitation reaches Mailpit; the candidate answers `i9_list_a = yes`, declares an SSN, and uploads a W-4 fixture whose text holds a different valid SSN: the room shows the **tax ID mismatch alert** within the poll window and the alert email arrives; a blurred fixture shows the **unreadable** alert; the candidate **uploads a valid W-4** and the item becomes ready for review; the remaining items are uploaded; the recruiter accepts each and the checklist shows `completed`. In `en-US` and `pt-BR`, Light and Dark.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. New dependencies (an image codec in S3 if none is present, the OCR engine in S4) go to the CTO before they land, with their licenses on the `deny.toml` allow list.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- `proptest`: the dispatch lock (S1, S2); zero cross-tenant access (S1 to S4); **Country Pack checklist completeness** (S3, §6.3); **tax ID mismatch** (S4, §7.12).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: **offer approval gate, e-sign acceptance, and the opening marked `filled`** (S5); **the full journey with the OCR mismatch alert and the valid re-upload** on the Enterprise origin (S6).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-015 S1 | Offers API: `job_offers` and `offer_approvals`, multi-currency pay, Country Pack offer letters rendered at submission, 1 to 3 named approvers with `offers.approve` and separation of duties, the dispatch lock in conditional updates and `CHECK` constraints, pay findings, guards on openings held by an offer | `cargo test -p ats-core -p ats-api` (dispatch lock proptest, approval races, letter vectors, opening guards, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-015 S2 | Offer dispatch and acceptance: send and resend with the derived offer link, the public offer page API, the e-signature evidence, expiry, decline, and the atomic accept that fills the opening, moves the application to `hired`, and launches onboarding | `cargo test -p ats-core -p ats-api -p ats-workers` (atomic accept with failure injection, token refusals, expiry, Mailpit, erasure canary, dispatch lock proptest) | Full (existing E2E suite) |
| ATS-015 S3 | Digital onboarding (EE): Country Pack checklists for `us`, `eu`, `br`, and `generic`, the onboarding seam, the onboarding room API with metadata-free uploads and the declared tax ID digest, staff review and completion | `cargo test -p ats-core -p ats-api`; `cargo test -p ats-ee --features enterprise` (checklist completeness proptest, Community `403 enterprise-feature`, uploads, review, erasure) | Full (existing E2E suite) |
| ATS-015 S4 | `validate_onboarding_docs_job` (EE): the `OcrEngine` with the fixture engine and a local adapter, readability, document type, and tax ID cross-check, the candidate alert | `cargo test -p ats-core -p ats-workers`; `cargo test -p ats-ee --features enterprise` (tax ID mismatch proptest, check outcomes, OCR text canary, Mailpit) | Full (existing E2E suite) |
| ATS-015 S5 | Offer pages: the drawer's offer section, the offer editor, approvals and My approvals, the offers list, and the candidate offer page with e-sign acceptance | `frontend/e2e/offers.spec.ts` | Full (UI) |
| ATS-015 S6 | Onboarding pages (EE): the onboarding room with live check results, staff review, and the epic's journey from offer approval to a completed checklist | `frontend/e2e/onboarding.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

**Q1. Who signs an offer (P14).** A signature proves that its signer controls the address on file at the send, the trust level of the privacy portal's magic link. Staff can correct that address, so the correction and the resend are each recorded with the acting user (§7.6, **Who signs**). Option A (recommended, in this spec): keep that level, with the attribution. Option B (Phase 2, §12): a verified identity step before the signature that staff cannot satisfy (for example a code to a second, independently verified contact, or a qualified provider). Raised with the CEO on the epic issue.

Every acceptance criterion of the epic is in a slice. For the Board's information, reported on the epic issue: HRIS and payroll export, named in the epic's license scope but not in its deliverables or gate, is Phase 2 (§12); the epic's goal names the W-2, which no new hire provides (§3); the e-signature is a native simple electronic signature (P6); the automatic check reads photos (PNG, JPEG), and PDF uploads go to a person (P10). On the edition split: the AGPL crates carry the onboarding tables, routes, uploads, staff review plumbing, and the checklist data of every pack; only checklist resolution and the document checks are in `ats-ee`. A fork of the Community Edition could implement the seam itself; that is a consequence of keeping the data and routes in one OpenAPI contract for both editions (§8), stated here so the Board decides it knowingly.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The offer state machine and the dispatch lock: the transition functions in `ats-core`, the `CHECK` constraints and their `erased_at` condition (§5.1), approvals bound to a revision and its offer snapshot digest (§7.5); the move guard of §7.15 inside the pipeline move function; the lock order with offers and checklists inserted into ADR 0008 §3; the guards of §7.14 on the ATS-003 transitions without a deadlock. | Conditional updates in one `ats-core` module; the order candidate, application, offer, checklist, job, opening, stage; job-side guards take the job lock and read live offers without locking them. | S1, S2 |
| A2 | The atomic accept: one guarded `TenantTx` composing `jobs::openings::fill`, the pipeline move function, the onboarding seam's `launch`, and the transactional enqueue; the `candidate` principal kind in `stage_transitions.moved_by` and `audit_logs`. | The functions take the caller's `TenantTx`; `moved_by` gains `{ kind: "candidate", id }`; nothing is sent before the commit. | S2, S3 |
| A3 | The candidate links: the derived tokens under `OFFER_LINK_KEY` with domain-separated labels, `OfferContext` and `OnboardingContext` (what each may read and write), the binding of links and candidate emails to `recipient_email_sha256` under the candidate lock, rate limits, multipart limits on a public route, the durable upload intent and its reconcile job, and the client IP used for the signature evidence. | As the scheduling link of ATS-012 (its A5), one key for both links, contexts minted by `ats-core` per request; the address binding as ATS-011's assessment link (its A1); the upload intent as ATS-008's screening audio (its §7.10). | S2, S3 |
| A4 | The onboarding seam: the `Onboarding` trait in `Extensions`, the Community and Enterprise implementations, how `ats-ee` reads checklist data that lives in `ats-core`'s pack directories, the file formats, and `checklist_version`. | Data files compiled into `ats-core` and exposed as typed data; resolution and checks only in `ats-ee`; `checklist_version` a hash of the pack's onboarding files. | S3, S4 |
| A5 | The OCR engine: the real local adapter (engine, models, where they come from, how the test gets them without a network call at test time), keeping `fixture` out of production, image decoding limits (pixels, decompression bombs), the blocking pool and the time limit. | The `ocrs` engine (pure Rust, permissive licence) in `ats-ee`, models in `OCR_MODEL_DIR` pinned by SHA-256 and fetched by CI; `fixture` only with an explicit test setting; at most 40 megapixels decoded. | S4 (and S3 for decoding) |
| A6 | The tax ID side: reuse of ATS-005's keyed digest (its A3) for the declared tax ID, and `tax_ids::find_in_text` (patterns per kind, separators OCR keeps). | The same digest function and key as ATS-005; `find_in_text` in the Country Pack tax ID module. | S3, S4 |

This spec is security-sensitive (public token routes, uploads of identity documents, tax IDs, an e-signature record): its pull request gets the one adversarial pass before any code.

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | One live offer per application, and each live offer reserves one opening; the opening cannot be filled, cancelled, or closed under it (§7.14). |
| P2 | 1 to 3 named approvers per offer, every one must approve the submitted revision, in any order; any rejection returns the offer to `draft`. Separation of duties follows the Board's answer for jobs (an owner may self-approve, recorded). |
| P3 | Only `draft` is editable; any change after a submission is a new revision that every approver signs off on again. The letter is rendered and frozen at submission, so approvers approve the exact text the candidate signs. |
| P4 | Offers may be in a currency different from the job's range; without exchange rates the difference is shown, never converted. |
| P5 | Expiry is checked on every request, not by a sweep; an expired offer can still be declined, and a resend revives it. |
| P6 | The e-signature is a native simple electronic signature: typed name, agreement to sign electronically, the letter and disclosure hashes, time, address, and user agent, with a receipt to the candidate. Provider integrations are Phase 2. |
| P7 | Accepting moves the application to `hired` as well as filling the opening, so the board and the job agree; declining moves nothing, and the team decides what follows. |
| P8 | Onboarding is an Enterprise feature (the epic's license scope); the Community build still fills the opening and moves the application on accept. |
| P9 | A document check never rejects: it alerts the candidate at once, and a person accepts every document, also one whose check failed (recorded). This keeps the positioning rule that integrity signals never reject automatically. |
| P10 | The automatic check runs locally on Talvoro's servers and sends nothing to any outside service, so identity documents never leave the deployment; the text read is discarded. It is not AI scoring and needs no `ai_scoring` consent: the room tells the candidate what is checked and why. PDF uploads are not checked automatically in v1. |
| P11 | A person tax ID declared for onboarding is stored only as a keyed digest, like the tax ID of an application. |
| P12 | Image uploads are stored without metadata (no location data from a phone camera). |
| P13 | A live offer and a rejection exclude each other: staff withdraw the offer before they reject, and an application in `rejected` cannot get an offer sent or accepted (§7.15). An accepted offer is not live: a later staff move is not blocked, and the opening stays filled; hire cancellation is Phase 2. |
| P14 | Offer and onboarding links and candidate emails go to the address the candidate has now: correcting the address raises the version of every link that can still work and stops queued mail, so an older link never works again (also after A to B to A), and a staff resend reaches the new one. A signature proves control of the address on file at the send, the trust level of the portal's magic link; the correction and the resend are each attributed to the acting user, and an accepted offer keeps the digest of the address it was sent to (§7.6). |
| P15 | Erasing a candidate withdraws their live offer and releases its opening; the offer row stays, without its free text, for counts. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `jobs::openings::fill`, the opening and job transitions (`fill`, `cancel`, `unpublish`, `close`) that S1 guards, and `jobs.approve` as the pattern for `offers.approve` | ATS-003 S3 | S1, S2 |
| `applications`, the stage move function with its locks (single and bulk), its request and `409 stage-conflict`, the card and the application response, the `hired` and `rejected` stage categories, and `409 pipeline-conflict` | ATS-004 S1 (and S4 for the board's move calls) | S1 (the move guard and the application `revision` of §7.15), S2 |
| The transactional enqueue and the claim, send, and fenced result write of queued emails (ADR 0008 §2 is on `main`; its first implementation) | ATS-004 S2 | S2 (pattern only; S2 does not wait for it) |
| The live board event a move records | ATS-004 S6 | S2 (only once merged) |
| The application drawer | ATS-004 S4 | S5, S6 |
| The keyed tax ID digest (`IDENTITY_DIGEST_KEY`) | ATS-005 S2 (its A3) | S3, S4 |
| The image re-encoding without metadata | ATS-006 S2 | S3 (whichever lands first provides it) |
| Portal links and sessions that end when the candidate's email changes | `talvoro-gil` (ATS-002 follow-up) | S1, S3 (the export to a portal session) |
| The guarded `TenantTx` | ATS-001 S8a1 | every slice (through ATS-004 S1) |
| The durable upload intent pattern (the async screening spec §7.10) and the address binding of candidate links (the assessments spec, `recipient_email_sha256`) | ATS-008 and ATS-011 specs, open pull requests | S2, S3 (wording only; no code of those epics is needed, so no ticket waits on them) |

Already on `main`: tenancy, `AuthContext`, `TenantTx`, and the cross-tenant proptest harness (ATS-001 S1, S4); the Country Pack engine and person tax ID rules (ATS-001 S3); `Extensions` with `PiiMasker` and the `talvoro-ee` binary (ATS-001 S10); candidates, the consent ledger, `audit_logs`, export, erasure, legal holds, and the retention sweeper (ATS-002 S2, S3, S6, S7); jobs, openings, and contract types (ATS-003 S1); object storage with magic bytes and signed URLs (ATS-000 S3); email with the Mailpit harness (ATS-000 S6); ADR 0008 (lock order, claim pattern).

## 12. Phase 2

Beyond the epic's acceptance criteria; no ticket in this epic.

- **HRIS and payroll export (EE):** a typed export of the accepted offer and the accepted onboarding data to HRIS and payroll systems, behind a pluggable trait.
- Third-party e-signature providers (DocuSign, Clicksign) and advanced or qualified signatures (eIDAS, ICP-Brasil).
- Reusable offer letter templates per business unit, and PDF letters.
- Ordered and rule-based approval chains, delegation, and reminders.
- Exchange rates for cross-currency comparisons.
- OCR of PDF files (text layer and scanned pages) and HEIC photos; PDF metadata removal.
- Employer-side steps: Form I-9 Section 2, E-Verify, US state withholding forms, eSocial S-2200.
- Rescinding an accepted offer; counter-offers; hire cancellation (releasing the filled opening and ending onboarding when a hired application is moved on, §7.15).
- A verified identity step before the signature, independent of the address staff can edit (§11.1, Q1, option B).
- Onboarding tasks beyond documents.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Offers and onboarding" section.

- **Offer**: a proposal of employment or engagement to the candidate of one application, with pay, a start date, a contract type, and a letter; `draft`, `pending_approver`, `approved`, `sent_to_candidate`, `accepted`, `declined`, or `withdrawn`.
- **Live offer**: an offer that is not `declined` or `withdrawn`; an application has at most one.
- **Offer revision**: one submitted version of an offer; approvals belong to a revision, and any change after a submission makes a new one.
- **Offer approver**: a user named on an offer who holds `offers.approve` and must approve its current revision before it can be sent.
- **Dispatch lock**: the rule that an offer reaches the candidate only from `approved`, after every approver of its current revision has approved it, enforced in code and by database constraints.
- **Offer letter**: the plain-text letter of an offer, rendered from placeholders and frozen at submission; the candidate signs its hash.
- **Offer snapshot**: the rendered offer letter and every displayed term of an offer (pay and its period, bonus, variable pay, start date, contract type, additional terms), frozen at submission; its canonical digest is what approvers approve and the candidate signs.
- **Pay finding**: a non-blocking note on an offer's pay against the job's salary range, shown to approvers.
- **Offer link**: the private link that lets a candidate read and answer one offer; derived from a key, never stored.
- **E-signature evidence**: what Talvoro records when a candidate accepts: the typed name, the agreement to sign electronically, the offer snapshot digest, the version, locale, and hash of the disclosure, the time, the address, and the user agent.
- **Atomic accept**: the one transaction that accepts an offer, fills its opening, moves the application to `hired`, and launches onboarding.
- **Onboarding checklist**: the documents and questions a new hire completes for the job's Country Pack and contract type (Enterprise).
- **Onboarding item**: one document of a checklist, with its status from `missing` to `accepted`.
- **Onboarding room**: the new hire's private page to answer the checklist's questions, declare a tax ID, and upload documents.
- **Legal minimum**: the items a Country Pack's vectors say the law requires for a contract type, against which the checklist completeness test checks the checklist.
- **Declared tax ID**: the person tax ID a new hire gives in the onboarding room, stored only as a keyed digest and compared with the tax IDs found on documents.
- **Document check**: the automatic reading of an upload for readability, document type, and the declared tax ID; it alerts, never rejects.
- **OCR engine**: the pluggable reader that turns a document image into text for the document check: a deterministic fixture engine in tests and a local engine in production.
- **Document marker**: a word or phrase that identifies a document type when it appears on the document.
