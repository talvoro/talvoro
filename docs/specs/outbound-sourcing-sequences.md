# Outbound Sourcing Sequences and Cross-Channel Auto-Stop

- **Status:** Draft (revision 2: the CTO's review of the spec pull request; an import that creates a candidate defers the privacy notice to the first outreach email or SMS, with the privacy notice email at 30 days as the backstop (§6.1, §6.7); a correction of an address an enrollment uses ends the enrollment `recipient_changed` (§6.5); and the adversarial review of the same head: an opt-out covers every known address of the person and every active enrollment holding one, and the pre-send check reads the opt-out list again (§5.6, §7.6); an unconfirmed public submission pauses an enrollment and only its confirmation stops it (§7.8); sending is off until the stop handlers exist (§7.6); a sender who lost access ends the enrollment (§7.6); the final text passes the guardrail at the claim (§7.6); a bounce is routed only by a signed Message-ID and only a recipient rejection is a hard bounce (§7.6, §7.8); the one-click token cannot read, and no telemetry records it (§7.7)); revision 3: the second adversarial review: the privacy notice backstop ships in S1 and is scheduled before its due date (§6.7); staff writes cannot set the notice fields (§7.2); S3 refuses to start with sending on (§7.6); an opt-out link is bound to the address it was delivered to (§7.7); enrollment and opt-out are serialized on the address (§5.6, §7.4); a stop keyword reaches every enrollment holding the number (§7.8); no WhatsApp step goes before the notice (§6.7); erasure clears the step-text snapshot (§7.10)). Slices S1 to S5 are ready to file once this spec is merged. S1 builds on the guarded `TenantTx` of ADR 0007 §1 (ATS-001 S8a1); S2 builds on ATS-008 S1b (the suppression list and the keyed address hash); S3 on ATS-004 S2 (the claim, send, and fenced write of ADR 0008 §2) and ATS-008 S1a (the `MessagingChannel` trait); S4 on ATS-004 S1 (intake), ATS-005 S2 (the public intake), and ATS-008 S2 (the WhatsApp adapter and the channel inspector). None of them is on `main` yet (§11.4). Every backend slice builds on the architecture decisions B1 to B8 (§11.2), which the CTO answers in an ADR before that slice's own code starts.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement of this spec (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-009. Depends on ATS-000 (`docs/specs/shared-core-infrastructure.md`: email, the Underway worker), ATS-008 (`docs/specs/async-messaging-screening.md`, pull request #75: the `MessagingChannel` trait, channel accounts, the suppression list, inbound webhooks, the channel inspector), ATS-007 (`docs/specs/talent-pool-search-and-rediscovery.md`, pull request #74: the "Sourced" label of the board's leading column; no contract of ATS-007 is used, §3), ATS-005 (`docs/specs/career-site-and-fast-apply.md`, pull request #68: the public intake and identity resolution), ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008: applications, intake, the claim pattern), ATS-003 (`docs/specs/job-requisitions.md`: jobs and the legal guardrail), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004: candidate data, erasure, export), and ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003: tenancy, roles, Country Packs).

## 1. Why

Most hires for hard roles are people who never applied. A sourcer finds a profile, writes to the person, follows up two or three times, and switches channel when email gets no answer: WhatsApp in Brazil and much of Europe, a text in the United States. Doing this by hand in a spreadsheet loses track of who was contacted when; doing it with a generic marketing tool keeps sending follow-ups after the person already answered on another channel, or applied on the career site, which is the fastest way to burn a candidate and a sender's reputation.

Talvoro runs the sequence inside the ATS, over the same `candidates` table the pipeline uses, so that:

- a profile found anywhere is captured in seconds into the job's **Sourced** list;
- a **sequence** of steps (email, WhatsApp, SMS) goes out only in the recipient's business hours, never on a weekend or a public holiday of their country, and never faster than each sender's daily cap;
- every message says only true things about the person, taken from their stored profile facts, and carries a one-click opt-out;
- a reply on **any** channel, or an application on the career site, **stops the whole sequence at once**: the enrollment becomes `replied`, and every pending step of every channel is cancelled.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Tables (CE).** `outreach_sequences`, and `outreach_enrollments` with the five statuses of the epic (`active`, `replied`, `bounced`, `unsubscribed`, `completed`); with them the tables the enrollments need: the steps sent and received (`outreach_messages`), the candidate's sourcing profile facts, the job's Sourced list (`job_prospects`), and the outreach opt-out list (§5).
2. **Import (CE).** `POST /v1/business-units/{business_unit_id}/crm/import-profile`: the epic's `POST /api/v1/crm/import-profile` under the repository's route convention (no `/api` prefix; unit-owned resources under the unit's path). It captures a passive candidate in one call into a job's **Sourced** list (§6.1, §7.2).
3. **Business-hours scheduler (CE).** Every step is sent inside the recipient's business hours, in the time zone of the recipient, on a business day of the recipient's Country Pack (no weekend, no public holiday), and no sender sends more than its daily cap (default 40) in any 24 hours (§6.3, §6.4, §7.6).
4. **Cross-channel stop (CE).** A reply by email, by WhatsApp, or by SMS, or a direct application on the career site, sets the enrollment `replied` and cancels every pending step of every channel in the same transaction (§6.5, §7.8).
5. **Message generation (CE).** Factual, profile-anchored messages: every personal detail in a message is a stored fact of the candidate's profile, named in the step's template, never invented; and every message carries a one-click opt-out (§6.2, §7.7).
6. **Frontend (CE).** The pages the capability needs: the job's Sourcing page (the Sourced list, import, enrollment), the sequence editor with a preview, the enrollment timeline with its status badge and its cancelled steps, and the public opt-out page (§9).
7. **Verification (CE).** `proptest` proving business-hours compliance across time zones, weekends, and holidays, and zero dispatches after `CandidateReplied`; Playwright E2E through Mailpit and a mock webhook that confirms the auto-stop badge and the cancelled steps (§10).

## 3. Out of scope

- **AI-written messages.** No LLM reads a sourced person's data in this epic. A passive candidate has never given Talvoro a consent, and the consent guard of every AI feature reads the ledger (consent and privacy spec §7.5); message generation is deterministic over stored facts (§6.2, P2, §11.1 Q2).
- **A seventh pipeline stage.** The **Sourced** list is the job's pre-pipeline list of prospects, not a stage of `pipeline_stages`: a prospect has not applied, has no application, and no stage-entry automation ever runs for it (P1, §11.1 Q1).
- **Talent pool search and rediscovery (ATS-007).** Enrolling a talent pool result or a rediscovery suggestion from their own pages is Phase 2 (§12). ATS-009 uses no ATS-007 contract; its prospects are imported or added from an existing candidate (§7.2).
- **Open and click tracking.** No tracking pixel, no rewritten link, no read receipt is used for email. WhatsApp and SMS delivery receipts update a message's delivery status only (§7.6).
- **A two-way inbox.** The reply that stops a sequence is shown on the timeline; continuing the conversation from Talvoro is Phase 2.
- **Any automatic decision about a person.** No reply, bounce, or opt-out moves, rejects, or hides an application.
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, the job requisitions spec, the pipeline spec, and the messaging screening spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext` (or a scope minted from a payload's organization), the guarded `TenantTx` of ADR 0007 §1 for every write, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `OutreachSequenceId`, `OutreachEnrollmentId`, `OutreachMessageId`, `JobProspectId`, and `OutreachStepId` are distinct newtypes over UUID.
- **Business-unit-owned.** Sequences, prospects, enrollments, and messages belong to the job's business unit and live under `/v1/business-units/{business_unit_id}/…` (`…` below).
- **One lock order.** Outreach rows extend the order of ADR 0008 §3 and the messaging screening spec §4: **candidate row, application row, enrollment row, outreach message row**, rows of one kind in ascending ID order. Nothing locks a candidate or an application while it holds an enrollment or an outreach message row. Every write of an enrollment or its messages locks the candidate row first and checks `anonymized_at` under it, so erasure and an outreach write are ordered.
- **Addresses are PII; their hash is the lookup key.** An enrollment snapshots the recipient's email and, when a step needs it, phone, and stores the keyed hash of each (`address_hash` of the messaging screening spec §5.3, same key and normalization, its A6). Every lookup by an inbound sender or recipient uses the hash.
- **Candidate text is untrusted.** A reply, a bounce report, or any field a provider sends is stored as data and shown as plain text; it never reaches a log, a metric label, Problem Details, `audit_logs`, a job payload, or the LLM gateway.
- **No stored link secret.** The opt-out token and the reply address token are derived from the enrollment ID by HMAC under `OUTREACH_LINK_KEY` when a message is built for the provider, and are never stored (as the screening page token, messaging screening spec §7.13). The stored body keeps the placeholders `{opt_out_link}` and the reply address is not stored at all.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `outreach-recipient-unavailable` | 409 | An enrollment cannot start: the body lists per address kind (`email`, `phone`) the reason, `opted_out`, `suppressed`, `no_address`, `no_channel_account`, `enrolled_elsewhere` (organization-wide caller) or `unavailable` (unit-scoped caller, §7.4). |
| `outreach-enrollment-active` | 409 | The candidate already has an `active` enrollment in this unit. The body carries that enrollment's ID only. |
| `outreach-missing-fact` | 422 | A step's template names a fact the candidate's profile does not hold and gives no fallback (§6.2). The body lists the step IDs and placeholder names, never a value. |
| `outreach-sending-disabled` | 409 | An enrollment while `OUTREACH_SENDING_ENABLED` is off (§7.6). |
| `outreach-sequence-state` | 409 | A write that the sequence's status does not allow (§6.6). |
| `webhook-signature-invalid` | 401 | Reused from the messaging screening spec: the inbound email webhook's signature is missing, malformed, or wrong (§7.8). |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `conflict`, `candidate-anonymized`, `job-state-conflict`, `application-exists`, `pipeline-not-ready`, `rate-limited`, `csrf-rejected`, `payload-too-large`, `invalid-token`, and the retryable `503` of a lock timeout (ADR 0007 §1).

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `candidate_sourcing_profiles` (CE, S1)

The facts a sourcer captured about a candidate. One row per candidate (primary key `candidate_id`). Every column but the keys is candidate PII.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `organization_id`, `business_unit_id`, `candidate_id` | uuid | Composite foreign key to `candidates`; row-level security. |
| `headline` | text, nullable | 1 to 200 characters. |
| `current_title` | text, nullable | 1 to 120 characters. |
| `current_company` | text, nullable | 1 to 120 characters. |
| `skills` | text[] | 0 to 20 entries, each 1 to 60 characters, trimmed, unique case-insensitively, in the order given. |
| `profile_url` | text, nullable | An `https` URL, at most 500 characters. Shown as text; never fetched by the server. |
| `timezone` | text, nullable | An IANA zone name that the time zone database knows (§6.3). |
| `source_label` | text, nullable | Where the profile was found: `[a-z0-9_-]{1,40}` (for example `linkedin`, `github`, `event`). |
| `privacy_notice_due_at` | timestamptz, nullable | Set only when an import **created** the candidate: the creation time plus 30 days, or plus one calendar month when that is earlier, so it never exceeds one month (§6.7). Null when the import attached to an existing candidate, whose notice was given at its own creation. Never changed by a later import. |
| `privacy_notice_given_at` | timestamptz, nullable | When the deferred notice was given (§6.7). Null while it is pending. |
| `privacy_notice_via` | text, nullable | Set exactly when `privacy_notice_given_at` is: `outreach_email` or `outreach_sms` (the footer of a sent step) or `notice_email` (the backstop). |

The three `privacy_notice_*` columns are system-owned: only the import (the due date) and a recorded delivery (§6.7: a provider-accepted send of the notice email or of an email or SMS step) write them. No staff or API-key write sets or changes them (§7.2).
| `updated_by` | jsonb | The principal, `{ kind, id }`. |
| `created_at`, `updated_at` | timestamptz | |

### 5.2 `job_prospects` (CE, S1)

The job's **Sourced** list. One row per (job, candidate) (unique).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `candidate_id` | uuid | Composite foreign keys to `jobs` and to `candidates`; row-level security. |
| `status` | text | `sourced`, `added` (to the pipeline; S4), or `dismissed`. |
| `application_id` | uuid, nullable | Set exactly when `added`; composite foreign key to `applications` (S4). |
| `created_by` | jsonb | The principal. |
| `created_at`, `updated_at` | timestamptz | |

### 5.3 `outreach_sequences` (CE, S1)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`; row-level security. A sequence is written for one job. |
| `name` | text | 1 to 120 characters. Staff text. |
| `locale` | text | `en-US` or `pt-BR`: the language of every message of the sequence, its footer included (§6.2). |
| `status` | text | `draft`, `active`, or `archived` (§6.6). Only an `active` sequence takes enrollments. |
| `steps` | jsonb | 1 to 5 steps, in order: `[ { id, channel, wait_days, subject, body, whatsapp_template } ]` (§6.2). `channel` is `email`, `whatsapp`, or `sms`; `wait_days` is 0 for the first step and 1 to 30 for the others (calendar days after the previous step was sent, §6.3); `subject` 1 to 200 characters for `email`, null otherwise; `body` 1 to 5,000 characters for `email`, 1 to 1,000 for `sms`, null for `whatsapp`; `whatsapp_template` `{ name, language, parameters: [ placeholder ] }` for `whatsapp` only (§6.2). Step IDs are UUIDs the server assigns when missing; typed in Rust with unknown members rejected (REL-02). |
| `created_by` | jsonb | The principal. |
| `created_at`, `updated_at` | timestamptz | |

### 5.4 `outreach_enrollments` (CE, S2)

One run of one sequence for one prospect.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `sequence_id`, `prospect_id`, `candidate_id` | uuid | Foreign keys; row-level security. Never cascades a delete. |
| `status` | text | `active`, `replied`, `bounced`, `unsubscribed`, or `completed` (§6.5). |
| `end_reason` | text, nullable | Set exactly when `completed`: `all_steps_sent`, `cancelled`, `added_to_pipeline`, `job_not_open`, `recipient_changed`, `sender_revoked`, `candidate_erased`. |
| `reply_channel` | text, nullable | Set exactly when `replied`: `email`, `whatsapp`, `sms`, or `application`. |
| `steps_snapshot` | jsonb | The sequence's steps at enrollment; later edits never change an enrollment. |
| `locale` | text | The sequence's locale, copied. |
| `email_address`, `phone_address` | text, nullable | Snapshots of the candidate's email and, when a step uses `whatsapp` or `sms`, E.164 phone at enrollment. Every send uses them (as messaging screening P11). A correction of the candidate's address that a snapshot holds ends the enrollment (§6.5); a snapshot is never rewritten. PII; null after erasure. |
| `email_hash`, `phone_hash` | bytea (32), nullable | Keyed hashes of the two addresses (§4). Null after erasure. |
| `recipient_country` | text | ISO 3166-1 alpha-2: the candidate's `country_code`, else the job's `location_country_code` (§6.3). |
| `recipient_timezone` | text | IANA zone (§6.3). |
| `sender_user_id` | uuid | The user who enrolled: the email steps are sent in their name and count against their cap (§6.4). |
| `contact_permission` | jsonb, nullable | Set exactly when a step uses `whatsapp` or `sms`: `{ basis: "staff_attestation", attested_by, attested_at, text: { pack, version, sha256, locale } }`, as the messaging screening spec §7.5 (P4). |
| `enrolled_at`, `ended_at` | timestamptz | `ended_at` null while `active`. |
| `replied_at` | timestamptz, nullable | The time of the event that stopped it with `replied`. |

Partial unique indexes over `active` rows: one per (organization, business unit, candidate); one per (organization, `email_hash`); one per (organization, `phone_hash`) where not null. So an inbound reply maps to at most one active enrollment per address (§7.8), as a screening reply maps to one session.

### 5.5 `outreach_messages` (CE, S2; sending S3; inbound S4)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. Also the idempotency key of an email send. |
| `organization_id`, `business_unit_id`, `enrollment_id`, `candidate_id` | uuid | Foreign keys; row-level security. |
| `direction` | text | `outbound` or `inbound`. |
| `step_id`, `step_index` | uuid, smallint, nullable | For an outbound step. |
| `channel` | text | `email`, `whatsapp`, `sms`, or, for an inbound row, also `application` (the reply was an application: no body). |
| `status` | text | Outbound: `scheduled`, `sending`, `sent`, `delivered`, `failed`, `skipped`, `cancelled`. Inbound: `received`. |
| `earliest_at` | timestamptz, nullable | Outbound: when the step may go at the earliest (`wait_days` after the previous step's send, §6.3). |
| `send_at` | timestamptz, nullable | Outbound: the planned send time, the first instant at or after `earliest_at` inside the recipient's business window and under the sender's cap (§6.3, §6.4). Recomputed at the claim. |
| `subject`, `body` | text, nullable | Outbound: the rendered text with `{opt_out_link}` kept as a placeholder (§4). Inbound: the reply's text, at most 10,000 characters. PII; null after erasure. |
| `facts_used` | jsonb, nullable | Outbound: `[ { placeholder, fact } ]`, which stored fact filled each placeholder (`fact` is a field name of §5.1, `full_name`, or `fallback`), never the value (§6.2). |
| `provider_message_hash` | bytea (32), nullable | Keyed hash of the provider's message ID (WhatsApp, Twilio) or of the email `Message-ID`. Unique on (`organization_id`, `channel`, `direction`, `provider_message_hash`) where not null: the deduplication key (§7.8). Null after erasure. |
| `outcome_code` | text, nullable | Outbound `failed`, `skipped`, or `cancelled`: `send_failed`, `hard_bounce`, `missing_fact`, `no_channel_account`, `suppressed`, `opted_out`, `address_busy`, `replied`, `bounced`, `unsubscribed`, `cancelled_by_staff`, `added_to_pipeline`, `job_not_open`, `recipient_changed`, `sender_revoked`, `guardrail_block`, `notice_not_given`, `candidate_erased`. Never a provider's error text. |
| `claimed_until`, `claim_token`, `attempts` | | The delivery claim of ADR 0008 §2 (§7.6). |
| `sent_at`, `received_at` | timestamptz, nullable | |
| `created_at`, `updated_at` | timestamptz | |

### 5.6 `outreach_opt_outs` (CE, S3)

The outreach opt-out list. One row per (organization, address kind, `address_hash`). It holds no address, no candidate ID, and no message, so erasure keeps it: forgetting an opt-out on erasure would let a later import message the person again (as messaging screening P6).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `organization_id` | uuid | Row-level security. |
| `address_kind` | text | `email` or `phone`. |
| `address_hash` | bytea (32) | As in §4. |
| `business_unit_id` | uuid, nullable | The unit of the enrollment whose link or reply made it; decides only who sees the reason `opted_out` (§7.4). |
| `source` | text | `link` (the one-click opt-out), `keyword` (a stop keyword in a WhatsApp or SMS reply), `provider` (the provider reported an opt-out on a send). |
| `created_at` | timestamptz | |

An opt-out made by any path covers **every known address of the person**: the snapshotted `email_address` and `phone_address` of the enrollment that received it, and the candidate's current `email` and `phone`, read under the candidate lock (one row per address kind and hash; an email-only enrollment's opt-out still covers the candidate's phone). The person asked the organization to stop recruiting outreach, not one channel. In the same transaction it ends **every** `active` enrollment of the organization that holds one of the covered hashes `unsubscribed`, not only the token's own: it finds them by hash, then locks their candidates and the token's candidate in ascending ID order, then the enrollments (§4), so a newer enrollment reached from an older link stops too.

**Address locks** (B5). An opt-out and an enrollment are serialized on the organization and each address hash they cover: both take a transaction-scoped lock per (organization, address kind, `address_hash`), in ascending order, after their candidate locks and before any enrollment row. An enrollment takes the locks of the addresses it snapshots and runs its opt-out, suppression, and one-owner checks under them (§7.4); an opt-out takes the locks of every covered address, then writes its rows and finds the enrollments to end by hash under them. So an enrollment either sees the opt-out and is refused, or commits first and is found and ended, whatever unit it is in and whichever of its addresses the opt-out covers. When the enrollments found under the address locks name a candidate the opt-out did not lock, it rolls back and starts again (the ADR bounds the retries; the last one answers the retryable `503`). Every outreach path that writes `messaging_suppressions` or `outreach_opt_outs` takes the same locks. The screening suppression list (`messaging_suppressions`, messaging screening §5.6) is read as well: a channel suppressed for screening is suppressed for outreach. An outreach opt-out does not suppress screening: a candidate who later applies can still be screened about their own application (P5).

### 5.7 `applications.source` (CE, S4)

`outreach` becomes a value of `applications.source` (pipeline spec §5.2, with the values of ATS-005, ATS-006, and ATS-007): an application created by **Add to pipeline** from a prospect (§7.9).

### 5.8 Organization setting (CE, S3)

`organizations.outreach_daily_cap`: smallint, default 40, 1 to 200. The cap of every sender of the organization (§6.4). Read and written through `GET` and `PATCH /v1/organization` with `organization.manage` (multi-tenant spec §7.2).

## 6. Rules

### 6.1 Import into the Sourced list (CE, S1)

1. **Identity.** Inside the unit, the normalized email (trimmed, lower-cased) finds the candidate who is not anonymized and holds it (`candidates_unit_email_idx`). With one, the import attaches to it; without, it creates a candidate (`created_by` the principal, `locale` from the request or `en-US`, `country_code` from the request), as `POST …/candidates` does (consent and privacy spec §7.1), with `candidate.created` in `audit_logs`, **except that no privacy notice email is sent**: the notice of a candidate an import creates is deferred (§6.7). An email is required: `candidates` holds one for every candidate that is not anonymized.
2. **Facts.** The sourcing profile is created or updated with the fields present in the request; a field absent from the request keeps its stored value, and a field sent as `null` clears it. The candidate's `full_name`, `phone`, and `country_code` are set only when the candidate is new, or, for `phone` and `country_code`, when the stored value is null: an import never overwrites what the candidate or staff entered.
3. **Sourced.** A `job_prospects` row `sourced` for (job, candidate) is created when none exists; an existing row is returned unchanged, whatever its status. The job must be `open` (`409 job-state-conflict` otherwise), as every enrollment needs it (§6.5).
4. **No message is sent and no automation runs.** An import sends nothing: no outreach, no stage automation, and no privacy notice email at once. The one task it enqueues is the deferred notice of a candidate it created, scheduled for later (§6.7).
5. **Activity.** An import is candidate activity: it sets `last_activity_at` and recomputes `retention_until` (pipeline spec §4), so a sourced profile is kept only as long as the unit's retention rule allows.
6. **Lock order:** the candidate `FOR UPDATE` (or the unit's email key, for a new one, by the unique index), then the job `FOR SHARE`.

### 6.2 Message generation: facts, placeholders, and the footer (CE, S1)

Messages are generated by filling the step's template with **stored facts** of the candidate. Nothing else is personal in a message, and no model writes any of it (P2).

- **Placeholders** allowed in `subject`, `body`, and `whatsapp_template.parameters`: `{first_name}` (the first word of `full_name`), `{full_name}`, `{current_title}`, `{current_company}`, `{headline}`, `{skill}` (the first entry of `skills` that equals, case-insensitively, a name of the job's criteria, else the first entry of `skills`), `{job_title}`, `{organization_name}` (the unit's display name), and `{sender_name}` (the sender user's display name). Any other `{…}` refuses the write with `422` and the pointer to the step's field.
- **Fallback.** A placeholder may carry a fallback text: `{current_company|your team}` (1 to 60 characters, no `{`, `}`, or `|`). A placeholder without a fallback whose fact is missing makes the candidate **ineligible** for that step: an enrollment is refused with `422 outreach-missing-fact` (§7.4), and a step that finds the fact gone at send time is `skipped` (`missing_fact`) (§7.6). A message is never sent with an empty or guessed value.
- **`facts_used`.** Each rendered message records which fact (or `fallback`) filled each placeholder, never the value, so the timeline shows what the message says about the person and where it came from (clickable explainability, §9 S5).
- **The footer** is a Country Pack message file appended to every email and SMS body, in the sequence's locale: `crates/ats-core/src/country_packs/<pack>/outreach/footer_email.<locale>.txt` and `footer_sms.<locale>.txt`. It says who is writing (`{organization_name}`), why (a recruiting opportunity for `{job_title}`), where the profile was found (`{source_label}` translated, or a generic phrase when null), how to reach the unit's privacy contact (`{privacy_contact}`), and how to stop: the one-click link `{opt_out_link}` and, for SMS, the reply keyword `STOP`. The pack chosen is the recipient's (`recipient_country`'s pack, §6.3). Staff cannot remove or edit it. The email footer is the first communication's notice to a person whose data was not obtained from them (P6); counsel reviews the texts per pack before production use.
- **WhatsApp steps** are always approved templates, because the person has never written to the business number (messaging screening §7.7): `whatsapp_template` names the template and its language and maps each body parameter, in order, to one placeholder. The template must carry a quick-reply button whose text is a stop keyword of its locale (messaging screening §6.3); the account check of S3 refuses one that is missing, not approved, has another number of parameters, or has no such button (§7.6). A tap on that button is a stop keyword (§7.8).
- **Limits.** An SMS body with its footer, every placeholder filled at its maximum length and the link at its fixed length, fits in 1,600 characters, checked on write (`422` with the pointer `/steps/<i>/body`).
- **The legal guardrail** (job requisitions spec §6.3) runs on every `subject` and `body` with the rules of scope `all` of the job's language and country, as for a job ad: a `block` finding refuses the write with the pointer `/steps/<i>/subject` or `/steps/<i>/body`; `warn` findings are returned with the stored sequence (P7).
- **Preview.** `POST …/outreach-sequences/{sequence_id}/preview` renders every step for one prospect of the job, with the footer, `facts_used`, and the missing facts, and writes nothing (§7.3).

### 6.3 Business hours, time zones, and holidays (CE, S2)

A pure function decides when a step may go:

`outreach::calendar::next_send_time(earliest: Timestamp, zone: TimeZone, calendar: &BusinessCalendar) -> Timestamp` returns the first instant `t >= earliest` that is inside the **business window**: a local time in `[09:00, 17:00)` in `zone`, on a local date that is a **business day** of `calendar` (not a weekend day, not a public holiday).

- **The recipient's zone** is, in order: the sourcing profile's `timezone`; else the enrollment request's `timezone` (staff may set it at enrollment, §7.4); else the default zone of `recipient_country` from the committed table `crates/ats-core/src/country_packs/country_timezones.tsv` (one IANA zone per officially assigned ISO 3166-1 code, its source and date in the header, like `countries.tsv`). It is snapshotted on the enrollment (`recipient_timezone`).
- **The recipient's country** is the candidate's `country_code`, else the job's `location_country_code`. Its Country Pack (`for_country`) gives the calendar.
- **The calendar** of each pack is `CountryPack::business_calendar(country) -> &BusinessCalendar`, built from the pack's `outreach/holidays.tsv` (REL-06): weekend days (Saturday and Sunday in every pack of this epic) and national public holidays as rules: `fixed MM-DD`, `nth <n> <weekday> <month>` (`n = -1` for the last), and `easter <±days>` (Western Easter, computed), each with an optional observance shift (`us_observed`: a Saturday holiday is observed on the Friday, a Sunday one on the Monday). `us`: the federal holidays. `br`: the national holidays, Carnival Monday and Tuesday and Corpus Christi included. `eu`: the national public holidays of each member state, keyed by country. `generic`: none (weekends only, §12). The rules cover every year; no list of dates expires.
- **Daylight saving time** is handled by the time zone database: the window is a local-time window, so it moves with the clock change, and `[09:00, 17:00)` never falls in a skipped or repeated local hour in any zone (asserted by the proptest over every zone of the database).
- **Where it holds.** The window decides `send_at` when a step is scheduled (§6.5) and is checked again with the database clock at the claim (§7.6): a step whose claim finds it outside the window (a slow queue carried it past 17:00) is not sent; its `send_at` is recomputed and it waits.

**Properties** (the S2 proptest): for arbitrary `earliest` instants (2000 to 2100, to the microsecond), every zone of the time zone database, and every country of every pack: the result is inside the window; no instant in `[earliest, result)` is inside the window (it is the first); the result's local date is neither a weekend day nor a holiday of the calendar; applying the function to its own result returns it unchanged; and for every Saturday, Sunday, and holiday of the committed test vectors (`outreach/holiday_vectors.tsv` per pack: the dates of 2026 to 2030 from each country's official source), no result falls on that local date.

### 6.4 The sender's daily cap (CE, S3)

- **Senders.** An email step's sender is the enrollment's `sender_user_id`. A WhatsApp or SMS step's sender is the organization's active channel account of that kind (messaging screening §5.1).
- **The cap.** No sender has more than `outreach_daily_cap` (default 40) outbound messages **claimed for sending** in any 24-hour period (a rolling window, so it holds whatever the time zone). A step that finds its sender at the cap at the claim is not sent; its `send_at` becomes the first instant when the sender's count over the previous 24 hours drops below the cap, then the next business window (§6.3).
- **Counting.** A claim counts whether the send then succeeds or fails (an attempt costs reputation either way); a retry of the same message does not count again. The count and the claim are decided under one lock per sender (B1), so two dispatchers never both take the last slot.

**Property** (the S3 proptest): for arbitrary sets of enrollments, senders, caps from 1 to 50, due times, and interleavings of concurrent dispatchers on the injectable clock, the number of messages claimed by any sender within any 24-hour interval never exceeds its cap; and every message claimed is inside its recipient's business window at the claim.

### 6.5 Enrollment lifecycle (CE, S2; sending S3; stops S4)

| From | Event | To | Effects |
| :--- | :--- | :--- | :--- |
| — | Staff enroll a prospect (§7.4) | `active` | The enrollment; the first step `scheduled` with `earliest_at` = now and `send_at` from §6.3 and §6.4; nothing is sent in the request. |
| `active` | A step is sent (§7.6) | `active` | The next step `scheduled` with `earliest_at = sent_at + wait_days`; after the last step, `completed` (`all_steps_sent`). |
| `active` | A step is `skipped` (§6.2, §7.6) | `active` | As a sent step: the next one is scheduled from the skip time. |
| `active` | **`CandidateReplied`**: an inbound email reply, a WhatsApp or SMS message that is not a stop keyword, an application through the public intake by a confirmed submission, or the confirmation of a submission that was unconfirmed (§7.8) | `replied` | `reply_channel`, `replied_at`; the inbound row; every `scheduled` message `cancelled` (`replied`). |
| `active` | An email hard bounce: a permanent rejection at send, or a delivery status notification for one of its messages (§7.6, §7.8) | `bounced` | Every `scheduled` message `cancelled` (`bounced`). |
| `active` | An unconfirmed submission of the public intake (§7.8) | `active` (paused) | No step is claimed while the submission is pending (at most 48 hours); its confirmation is `CandidateReplied`; its expiry resumes the sequence. Nothing terminal is written. |
| `active` | The one-click opt-out, a stop keyword or the template's stop button, or a provider opt-out on a send | `unsubscribed` | `outreach_opt_outs` rows for every known address (§5.6); this and every other active enrollment holding a covered address ends, and every `scheduled` message is `cancelled` (`unsubscribed`). |
| `active` | Staff cancel | `completed` (`cancelled`) | `scheduled` messages `cancelled` (`cancelled_by_staff`). |
| `active` | Add to pipeline, or a staff intake of the candidate to any job of the unit (§7.9) | `completed` (`added_to_pipeline`) | `scheduled` messages `cancelled` (`added_to_pipeline`). |
| `active` | **A correction of the recipient:** a write of the candidate (`PATCH …/candidates/{candidate_id}` by staff or an API key, or any later path that changes a contact key) changes or clears the email, or changes or clears the phone while the enrollment holds a `phone_address`, so that the keyed hash of the new normalized value differs from the enrollment's (a change of case or spaces only is not a correction) | `completed` (`recipient_changed`) | Every `scheduled` message `cancelled` (`recipient_changed`), for **every** active enrollment of the candidate, in the correction's own transaction, under the candidate lock it already takes `FOR UPDATE`, then the enrollment and message rows in the order of §4. The snapshot is not rewritten: staff enroll again on the corrected address. |
| `active` | The claim finds the sender deactivated, or without `outreach.manage` in the enrollment's unit (§7.6) | `completed` (`sender_revoked`) | `scheduled` messages `cancelled` (`sender_revoked`). |
| `active` | The claim finds the job no longer `open` | `completed` (`job_not_open`) | `scheduled` messages `cancelled` (`job_not_open`). |
| `active` | The candidate is erased | `completed` (`candidate_erased`) | §7.10. |

Terminal statuses never change. Every transition runs under the candidate and enrollment locks (§4) and writes `audit_logs` `outreach.status_changed` with the enrollment ID, the two statuses, `end_reason`, and `reply_channel`, never a message. The transition to `replied` also writes `outreach.candidate_replied` (the **`CandidateReplied`** event) with the enrollment ID and `reply_channel`.

**What a stop guarantees** (the S4 proptest, "zero dispatches after `CandidateReplied`"). A **dispatch** is the claim of an outbound message for sending (§7.6): the decision that commits before the provider call. For every sequence of up to 100 events (enrollments, due times, dispatcher runs interleaved at any point, replies on each channel, duplicated and reordered webhook deliveries, applications, bounces, opt-outs, cancels, corrections of the recipient, erasures): after the transaction that writes `CandidateReplied` (or any other terminal transition) commits, no message of that enrollment is claimed; every message that was `scheduled` is `cancelled`; a terminal status never changes; and the provider is called for at most the messages whose claim committed before the stop **and** whose pre-send check (§7.6) read the enrollment `active` before the stop committed: at most one per enrollment, because a sequence has one step pending at a time.

### 6.6 Sequence lifecycle (CE, S1)

`draft` → `active` (activate; the steps pass validation and the guardrail) → `archived` (archive). An `active` sequence's steps may still be edited; edits change future enrollments only (`steps_snapshot`). An `archived` sequence takes no enrollment (`409 outreach-sequence-state`) and its active enrollments run to their end. There is no delete: an enrollment names its sequence.

### 6.7 The privacy notice of an imported candidate (CE, S1; first outreach S3)

A candidate an import creates was not the source of their data (GDPR Art. 14, LGPD Art. 9). Creating a candidate any other way sends the privacy notice email at once (consent and privacy spec §7.1 and §7.3). An import does not, because that email would reach a sourced person outside the business window, the sender's cap, and the opt-out list this epic enforces, and before anyone decided to contact them. Instead:

1. **The backstop is scheduled at the import (S1)** (Art. 14(3)(a)). The import transaction that creates the candidate sets `privacy_notice_due_at` (§5.1) and enqueues the Underway task `outreach.privacy_notice` (`{ organization_id, candidate_id }`: IDs only), scheduled for `privacy_notice_due_at` minus 48 hours, so its retries finish before the due date. The task locks the candidate `FOR UPDATE`; when the candidate is erased or the notice was already given, it does nothing; otherwise it sends the consent and privacy spec's **privacy notice email** (§7.3, the same email and link as at creation, in the candidate's locale, through `EmailSender` with an idempotency key per candidate) and, once the sender accepted it, sets `privacy_notice_given_at` and `privacy_notice_via = 'notice_email'`. A transient failure retries at most 5 times within the 48 hours. An hourly sweep re-enqueues a pending notice whose scheduled time has passed with no live task, so a lost task still runs before its due date. Two runs send it once. It is sent whether or not the prospect was dismissed, never enrolled, or opted out of outreach: a privacy notice is not outreach (P5). S1 delivers all of this, so a deployment that has S1 and no later slice of this epic still gives every imported candidate the notice before the due date.
2. **The first outreach is the notice when it comes first (S3)** (Art. 14(3)(b), P6). The fenced result write of the first `sent` email or SMS step of any enrollment of the candidate (§7.6) sets `privacy_notice_given_at` and `privacy_notice_via` (`outreach_email` or `outreach_sms`) when they are null: its footer names the controller, the purpose, the source, the privacy contact, and how to stop (§6.2). The scheduled task then finds the notice given and sends nothing.
3. **No WhatsApp step before the notice (S3)** (Art. 14(3)(b): at the latest at the first communication). A WhatsApp step carries no footer and gives no notice. The claim of a WhatsApp step for a candidate whose notice is pending (`privacy_notice_due_at` set, `privacy_notice_given_at` null) takes no claim: it moves the candidate's `outreach.privacy_notice` task to now, and the step's `send_at` is recomputed once the notice is given. When the notice task fails permanently, the step is `skipped` (`notice_not_given`) and the next step is scheduled.
4. **Only a recorded delivery** writes `privacy_notice_given_at` and `privacy_notice_via` (§5.1): the notice email accepted by the sender in step 1, or a sent email or SMS step in step 2.
5. **Erasure** deletes the sourcing profile and with it a pending notice (§7.10); the task then finds the candidate erased and sends nothing about them.
6. `audit_logs`: `privacy_notice.sent` with the candidate and `channel` (`outreach_email`, `outreach_sms`, or `email`), never an address.

When the consent and privacy spec's revision 7 (pull request #89, the candidate without an email) is merged, this deferral moves onto its candidate `privacy_notice` record and its due date (that spec §7.12), and these three columns are dropped from §5.1; the amendment of §6.1 step 1 that follows ADR 0010 makes that change (§11.4).

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `outreach.manage` | unit | **new:** owner, admin, recruiter. Imports profiles, writes sequences, enrolls and cancels, dismisses prospects. Enrolling also needs `candidates.pii.read` (an enrollment sends to the person's addresses). |
| `outreach.read` | unit | **new:** owner, admin, recruiter, hiring_manager. Reads prospects, sequences, enrollments, and their timelines, replies included. Never `client_reviewer` or `interviewer`. |
| `applications.manage` | unit | unchanged grants (pipeline spec §7.1). Add to pipeline needs it together with `outreach.manage` (§7.9). |

- **API keys.** A key whose role grants `outreach.manage` may import (§7.2) and read; enrolling, cancelling, and Add to pipeline are user operations (a key gets `403`): an enrollment sends messages in a person's name, and its WhatsApp and SMS steps need a person's contact attestation.
- S1 adds both permissions; the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot change in S1.

### 7.2 Import and the Sourced list (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST …/crm/import-profile` | `outreach.manage` | `{ job_id, full_name, email, phone?, country_code?, locale?, timezone?, headline?, current_title?, current_company?, skills?, profile_url?, source_label? }` | `201` (candidate created) or `200` `{ candidate_id, candidate_created, prospect: JobProspect }` | `409 job-state-conflict`, `422 validation-failed`, `429 rate-limited`, `404` (job of another unit) |
| `POST …/jobs/{job_id}/prospects` | `outreach.manage` | `{ candidate_id }` | `201` `JobProspect` (an existing candidate of the unit, for example one found in the talent pool) | `409 job-state-conflict`, `410`, `404` |
| `GET …/jobs/{job_id}/prospects` | `outreach.read` | `?status&cursor` | `200 { items, next_cursor }`, newest first, keyset-paged by (`created_at`, `id`) | `404` |
| `POST …/prospects/{prospect_id}/dismiss` | `outreach.manage` | — | `200` | `409 conflict` (not `sourced`; or an `active` enrollment exists: cancel it first) |
| `GET` / `PUT …/candidates/{candidate_id}/sourcing-profile` | `candidates.read` + `candidates.pii.read` / `outreach.manage` | `PUT`: `{ headline?, current_title?, current_company?, skills?, profile_url?, timezone?, source_label? }` | `200` (the `GET` also returns the three `privacy_notice_*` fields, read-only) | `404`, `422` |

- `JobProspect` = `{ id, job_id, candidate: { id, full_name, email, country_code, anonymized }, sourcing_profile: { headline, current_title, current_company, skills, profile_url, timezone, source_label } | null, status, application_id, enrollment: { id, status, reply_channel, sequence_name, next_send_at } | null, created_at }`, where `enrollment` is the prospect's latest. `candidate` and `sourcing_profile` pass through `PiiMasker`.
- **Editable sourcing facts.** The seven fields of the `PUT` (and the same fields of the import) are the only sourcing facts a staff member or an API key writes. A request to either route that names `privacy_notice_due_at`, `privacy_notice_given_at`, or `privacy_notice_via` gets `422 validation-failed` with the field's pointer and writes nothing; any other unknown member is refused as well (REL-02).
- **Validation** of the import is per field (§5.1) with pointers; `email` 3 to 254 characters with one `@`; `phone` E.164; `country_code` an assigned code; `timezone` a zone the database knows; `skills` deduplicated case-insensitively before the limit is checked.
- **Rate.** Import accepts at most 600 requests per principal per hour (`429 rate-limited`), enough for a browser extension and a bulk script, and a bound on a leaked key.
- `audit_logs`: `outreach.profile_imported` (subject: the candidate; the job, prospect, `candidate_created`, and the names of the fields set, never their values), `outreach.prospect_added`, `outreach.prospect_dismissed`.

### 7.3 Sequences (CE, S1)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/jobs/{job_id}/outreach-sequences` | `outreach.read` | — | `200 { items }` | `404` |
| `POST …/jobs/{job_id}/outreach-sequences` | `outreach.manage` | `{ name, locale, steps }` | `201` sequence (`draft`), with `findings` | `422` (validation, placeholders, limits, guardrail `block`) |
| `GET …/outreach-sequences/{sequence_id}` | `outreach.read` | — | `200` | `404` |
| `PATCH …/outreach-sequences/{sequence_id}` | `outreach.manage` | `{ name?, locale?, steps? }` | `200` with `findings` | `409 outreach-sequence-state` (archived), `422` |
| `POST …/outreach-sequences/{sequence_id}/activate` | `outreach.manage` | — | `200` | `409 outreach-sequence-state`, `409 job-state-conflict` (job not `open`), `422` |
| `POST …/outreach-sequences/{sequence_id}/archive` | `outreach.manage` | — | `200` | `409 outreach-sequence-state` |
| `POST …/outreach-sequences/{sequence_id}/preview` | `outreach.read` + `candidates.pii.read` | `{ prospect_id }` | `200 { steps: [ { step_id, channel, subject, body, whatsapp_parameters, facts_used, missing_facts, footer_included } ] }` | `404` |

- The preview renders `{opt_out_link}` as a visibly fake example link, never a real token.
- `audit_logs`: `outreach.sequence_created`, `outreach.sequence_updated` (field names only), `outreach.sequence_activated`, `outreach.sequence_archived`.

### 7.4 Enrollments (CE, S2)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/prospects/{prospect_id}/enrollment-check` | `outreach.manage` + `candidates.pii.read` | `?sequence_id` | `200 { email: { available, reason }, phone: { available, reason } \| null, missing_facts, recipient_timezone, recipient_country, first_send_at }` | `404` |
| `POST …/prospects/{prospect_id}/enrollments` | `outreach.manage` + `candidates.pii.read`, user only | `{ sequence_id, timezone?, contact_attestation? }` | `201` `OutreachEnrollment` | `409 outreach-recipient-unavailable`, `409 outreach-enrollment-active`, `409 outreach-sequence-state`, `409 job-state-conflict`, `410 candidate-anonymized`, `422 outreach-missing-fact`, `422 validation-failed` (no attestation when a step uses `whatsapp` or `sms`), `404` |
| `POST …/outreach-enrollments/{enrollment_id}/cancel` | `outreach.manage`, user only | — | `200` | `409 conflict` (already ended) |
| `GET …/outreach-enrollments/{enrollment_id}` | `outreach.read` | — | `200` `OutreachEnrollment` | `404` |
| `GET …/candidates/{candidate_id}/outreach-enrollments` | `outreach.read` | — | `200 { items }`, newest first | `404` |

- **Enrolling** locks the candidate `FOR UPDATE` (checks `anonymized_at`), then the job `FOR SHARE` (must be `open`), checks the sequence is `active` and for this job, the prospect is `sourced`, and the candidate has no `active` enrollment in the unit; snapshots the addresses and takes their address locks (§5.6, B5); under them, checks each address the steps use: **not opted out** (§5.6), **not suppressed** for the step's channel (`messaging_suppressions`), **present**, a **channel account** active for `whatsapp` and `sms`, and **not enrolled elsewhere** in the organization (§5.4 indexes); checks every step's facts (§6.2); and writes the enrollment and its first `scheduled` message in one transaction. A start that fails any check writes nothing.
- **No cross-unit signal** (as messaging screening §7.2). The reasons `opted_out` and `enrolled_elsewhere` are shown only to a caller whose scope is the whole organization, or, for `opted_out`, covers the opt-out's `business_unit_id`; any other unit-scoped caller gets `unavailable` with a byte-identical body, so a caller learns only that the address cannot be used now, never which unit holds it or why. **The residual signal is stated:** one active enrollment per address in the organization (P10) and an organization-wide opt-out (P5) mean a unit-scoped caller who can read a prospect learns one bit about it, `available` or `unavailable`, and that bit changes when another unit enrolls the address or the person opts out there. Nothing else in either answer depends on a unit the caller cannot read: `missing_facts`, the zone, the country, and `first_send_at` come from the caller's own job and prospect, and `first_send_at` is null when an address is unavailable. Both routes need `candidates.pii.read` on the prospect's unit, so the caller already holds the address.
- **Sending switch.** While `OUTREACH_SENDING_ENABLED` is off, enrolling answers `409 outreach-sending-disabled` and writes nothing (§7.6).
- **Permission to contact (P4).** When a step uses `whatsapp` or `sms`, the request must carry `contact_attestation: true`: the staff member attests that the person agreed to be contacted by messages on that number. The text is the Country Pack file `outreach/contact_attestation.<locale>.txt` of the recipient's pack, shown in the enrollment dialog (S5). It is stored as `contact_permission` and in `outreach.enrolled`. An email-only sequence needs none.
- **`OutreachEnrollment`** = `{ id, prospect_id, candidate_id, job_id, sequence: { id, name }, status, end_reason, reply_channel, replied_at, recipient_timezone, recipient_country, sender: { user_id, display_name }, enrolled_at, ended_at, timeline: [ { id, direction, step_index, channel, status, outcome_code, earliest_at, send_at, sent_at, received_at, subject, body, facts_used } ] }`. Bodies pass through `PiiMasker`; the reply body is shown as plain text.
- `audit_logs`: `outreach.enrolled` (subject: the candidate; the enrollment, sequence, channels, and for `whatsapp` and `sms` the attestation's basis, principal, and text identity), `outreach.cancelled`.

### 7.5 Pack data (CE, S2)

`CountryPack::business_calendar` (§6.3) and the pack files `outreach/holidays.tsv`, `outreach/holiday_vectors.tsv`, `outreach/contact_attestation.<locale>.txt`, `outreach/footer_email.<locale>.txt`, `outreach/footer_sms.<locale>.txt`, and `outreach/source_labels.<locale>.tsv` (the translated labels of known `source_label` values), for every pack in `en-US` and `pt-BR`; `country_timezones.tsv` for every assigned code. A test over every pack checks that each file exists, uses only its allowed placeholders, and that every zone of `country_timezones.tsv` resolves in the time zone database.

### 7.6 Dispatch (CE, S3)

Each outbound message is sent by the job `outreach.dispatch` (`{ organization_id, message_id }`: IDs only), enqueued for its `send_at` (B1), with the claim, send, and fenced result write of ADR 0008 §2 and the messaging screening spec §7.8:

1. **Guard and claim** (one transaction): lock the candidate `FOR SHARE`, then the enrollment `FOR SHARE`, then the message `FOR UPDATE SKIP LOCKED`. Skip with `candidate_erased` when the candidate is erased. When the enrollment is not `active`, the message is `cancelled` with the enrollment's reason (no claim). **The sender's authority:** when the enrollment's `sender_user_id` is deactivated or no longer holds `outreach.manage` in the enrollment's unit (multi-tenant spec §6.2, read in the same transaction), the enrollment ends `completed` (`sender_revoked`), as for `job_not_open` below, for every channel: the sender's authority is what started the sequence. **A pending submission pauses:** when the candidate has an unconfirmed submission of the public intake in the unit at most 48 hours old (§7.8), no claim; `send_at` becomes that submission's expiry, then the next window. When the job is no longer `open`, the enrollment ends `completed` (`job_not_open`) (taking the enrollment `FOR UPDATE` in a new transaction in the lock order). **A WhatsApp step waits for the notice:** when the candidate's privacy notice is pending (§6.7 step 3), no claim; the candidate's notice task is moved to now and the step waits for it. Re-render the message from the stored facts (`missing_fact` → `skipped`) and run the legal guardrail (§6.2) on the **final** subject and body, the footer excluded, so a fact changed after activation cannot carry a blocked phrase (a `block` finding → `skipped`, `guardrail_block`; the finding's rule ID in `audit_logs`, never the text); check the address is not opted out or suppressed (→ `skipped`, `opted_out` or `suppressed`) and, for `whatsapp` and `sms`, that an account is active (→ `skipped`, `no_channel_account`) and no open screening session holds the address on it (→ `skipped`, `address_busy`, so a reply has one owner, messaging screening §5.3). Check the business window at the database clock (§6.3) and the sender's cap (§6.4); when either fails, recompute `send_at`, re-enqueue, and claim nothing. Otherwise claim with `claim_token` and `claimed_until`, counting the attempt and the cap slot in the same statement.
2. **Pre-send check, then send** after the commit and never under a lock: read the enrollment's status once more, and the opt-out list and the suppression list for the address the step uses; when the enrollment is no longer `active`, write the message `cancelled` with its reason, and when the address is opted out or suppressed, `skipped` (`opted_out` or `suppressed`), fenced on the token, and call no provider. Otherwise send only when the claim leaves time for the send deadline (ADR 0008 §2 step 3).
3. **Write the result** fenced on the token: `sent` with `sent_at` and `provider_message_hash`, and schedule the next step (§6.5); or a retry (at most 5 attempts per message, counted at the claim); or, on a permanent failure, `failed`: only an email `Rejected { permanent: true, cause: Recipient }` (B6: an SMTP `5.1.x` reply to `RCPT TO`, or the provider's own invalid-recipient code; every adapter maps its codes in one tested table) is a **hard bounce** (`hard_bounce`) and ends the enrollment `bounced`; any other permanent rejection (the message, the sender, the configuration) is `failed` (`send_failed`) and the next step is scheduled, so a configuration fault never marks a valid recipient bounced; a `MessagingChannel` `OptedOut` writes the opt-outs and ends it `unsubscribed`; any other permanent failure of a WhatsApp or SMS step marks it `failed` and the next step is scheduled (another channel may still reach the person). A result written after a stop (an early reply or bounce, §7.8) records the message `sent` and schedules nothing.

- **Email.** Through the shared `EmailSender`, `text/plain` in the sequence's locale, the footer appended, `{opt_out_link}` filled with `PUBLIC_ORIGIN/outreach/opt-out#token=…`. `OutboundEmail` gains two optional members (B6): `from_name` (the sender user's display name followed by "via" and the unit's display name; the address stays `EMAIL_FROM`) and `list_unsubscribe` (the opt-out URL `PUBLIC_ORIGIN/v1/outreach/opt-out?token=…`), which every sender renders as `List-Unsubscribe: <url>` and `List-Unsubscribe-Post: List-Unsubscribe=One-Click` (RFC 8058). `reply_to` is the enrollment's reply address `r+<token>@OUTREACH_REPLY_DOMAIN` (§7.8). The message ID is the idempotency key. The `Message-ID` header is `<o.<message_id>.<mac>@OUTREACH_REPLY_DOMAIN>`, with `mac` = `base64url(HMAC-SHA256(OUTREACH_LINK_KEY, "outreach-message-id" ‖ message_id))`, so it is known before the send and a bounce names its message without a lookup by hash (§7.8). Nothing tracks opens or clicks (§3).
- **WhatsApp and SMS.** Through `MessagingChannel::send` with the organization's active account of the kind (messaging screening §7.2): WhatsApp as the step's template with its parameters filled, the window decision `TemplateRequired` always (§6.2); SMS as the body with the SMS footer. Delivery receipts update `delivered` forward only, keyed by the provider message hash.
- **The template check (S3).** On `activate` and on a `PATCH` of an `active` sequence's steps, each WhatsApp step's template is read from the account's business account (the Graph API, messaging screening §7.3) and compared: approved, the step's language, the number of body parameters, and the stop button, and the template's fixed text (header, body, footer, and buttons) passes the legal guardrail of §6.2 as a step body does; otherwise `422` with the pointer `/steps/<i>/whatsapp_template` and nothing changes.
- **Delivery guarantee** as the messaging screening spec §7.8: at least once and at most 5 sends per message; a send repeats only when a claim expires without its result written (a crash).
- **Sweep.** A message left `scheduled` past its `send_at` by more than 15 minutes, or `sending` with an expired claim, with no live `outreach.dispatch` task, is enqueued again (as the stage-entry sweeper of ADR 0008 §2); the claim makes a duplicate a no-op.
- **Sending switch.** `OUTREACH_SENDING_ENABLED` (typed configuration, default off). While it is off, enrolling is refused (§7.4) and the dispatcher claims nothing. **Until S4 is delivered, startup refuses `OUTREACH_SENDING_ENABLED = true`**: S3 accepts only `false`, and the API and the worker exit naming the reason, so no deployment sends before replies, bounces, applications, and stop keywords can stop a sequence. S4 replaces that refusal with its own: startup refuses it on unless `OUTREACH_REPLY_DOMAIN` and `OUTREACH_INBOUND_SECRET` are set. S3's dispatch tests build the dispatcher in process with the typed configuration value set by the test harness, never through startup or an environment variable; no production path turns sending on in S3.
- `audit_logs`: `outreach.message_sent` after every successful send (the enrollment, message, step index, channel), never the body or the address.

### 7.7 The one-click opt-out (CE, S3)

| Operation | Auth | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST /v1/outreach/opt-out` | the token | `?token=…` with the body `List-Unsubscribe=One-Click` (RFC 8058), or `{ token }` from the page | `200` | `401 invalid-token` |
| `GET /v1/outreach/opt-out/current` | `Authorization: Outreach <token>` | — | `200 { organization_name, job_title, locale, opted_out }` | `401 invalid-token` |

- **Two tokens** of the form `base64url(enrollment_id ‖ kind ‖ HMAC-SHA256(OUTREACH_LINK_KEY, <label> ‖ kind ‖ enrollment_id))`, computed when the message is built and never stored (§4), where `kind` is the address kind the message was delivered to (`email` for an email step, `phone` for an SMS step): the **page token** (label `"outreach-opt-out"`), in the body link's fragment, may read `current` and opt out; the **one-click token** (label `"outreach-one-click"`), in the `List-Unsubscribe` URL's query string, may only `POST` the opt-out: `current` refuses it with the same `401`, so a token copied from a query string reveals nothing about the organization, the job, or the person. It stays valid after the enrollment ends, so a person can opt out from any message they kept; an unknown or malformed token, or one whose enrollment's candidate was erased, gets the same `401`.
- **Bound to the delivered address.** A token is valid only while the candidate's current address of its `kind`, read under the candidate lock, hashes to the enrollment's snapshot hash of that kind (`email_hash` or `phone_hash`), the address the link was delivered to. After a correction of that address (§6.5), both routes answer the same `401 invalid-token` and write nothing, so a link delivered to a mistyped address can neither read the page nor opt the corrected address out. The person at the corrected address opts out from a message of the new enrollment.
- **One click.** A mail client's `POST` opts out at once. The body link opens the public page `/outreach/opt-out#token=…` (outside the app shell, in the sequence's locale), which reads the token from the fragment and removes it from the address bar and history, shows who is writing and for which job, and has one button, "Stop contacting me", which posts it. A `GET` never opts out, so a link scanner cannot.
- **Effect** (one transaction, the candidate and address locks of §5.6): `outreach_opt_outs` rows for every known address of the person (§5.6, `source = 'link'`); this enrollment, when `active`, and every other `active` enrollment holding a covered address become `unsubscribed` and their `scheduled` messages are cancelled. Opting out again changes nothing and answers `200`.
- **The token in a URL.** RFC 8058 needs the token in the `List-Unsubscribe` URL's query string, so every telemetry Talvoro emits for `/v1/outreach/opt-out` records the path without its query string: the request log, trace spans (`url.query` and `http.target` attributes), metrics, and error reports (B7; a test reads the captured log lines and spans). A reverse proxy's access log is the deployer's: `docs/deployment/outreach.md` gives the setting that drops the query string for this path in the bundled proxy configuration, and says the one-click token can only opt out. The page itself sends the token only in the body or the `Authorization: Outreach` header.
- No session, no cookie; `Origin` is not required on the `POST` (a mail client sends none), so the operation changes nothing but the opt-out of the token's own enrollment; 60 requests per IP per minute.
- `audit_logs`: `outreach.opted_out` with the enrollment ID and `source`.

### 7.8 Replies and the cross-channel stop (CE, S4)

**Email replies and bounces.**

| Operation | Auth | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST /v1/webhooks/email/inbound/{adapter}` | adapter signature | the adapter's payload, at most 1 MiB | `200` empty | `401 webhook-signature-invalid`, `413` |

- **The trait** `ats_core::outreach::inbound_email::InboundEmailSource` (B2): `verify(headers, raw_body)` in constant time, then `parse(raw_body) -> Vec<InboundEmailEvent>`, where an event is a `Message { recipients, from, subject, text, message_id, in_reply_to }` or a `Bounce { original_message_id, permanent }`. v1 ships one adapter, `generic_json`: a documented JSON shape signed with `X-Talvoro-Signature: sha256=<hex>` = `HMAC-SHA256(OUTREACH_INBOUND_SECRET, raw body)`, which any provider's inbound route or a small relay can produce (`docs/deployment/outreach.md`), and a deterministic `FakeInboundEmail` in the testing module. The signature is checked before the body is parsed; every failure gets the same `401` and writes nothing.
- **Routing a reply.** For each recipient of the form `r+<token>@OUTREACH_REPLY_DOMAIN`, the token (`base64url(enrollment_id ‖ HMAC-SHA256(OUTREACH_LINK_KEY, "outreach-reply" ‖ enrollment_id))`, never stored) is verified in constant time and names the enrollment; the organization scope is minted from it (B2). A token that does not verify is ignored. The `From` address is not trusted: a reply from another address still stops the sequence (a stop is the safe direction), and the timeline marks it `sender_differs`.
- **Routing a bounce.** A `Bounce` event comes only from the relay's delivery status channel, never from the content of an inbound email: a message that looks like a delivery report but arrives as a `Message` is routed as a message. Its `original_message_id` must have the form of §7.6 with a `mac` that verifies in constant time; the message ID names the outbound message, and the organization scope is minted from it (B2). The event's `recipient` must hash to the message's address. Anything else is ignored. A permanent bounce of an email step ends the enrollment `bounced`, also while the message is still `sending` (the result write then schedules nothing, §7.6); a transient one changes nothing.
- **An automatic reply** (an `Auto-Submitted` header other than `no`, or a `Precedence` of `auto_reply`, `bulk`, or `list`, parsed by the adapter) is stored on the timeline as `received` and does **not** stop the sequence: an out-of-office message is not an answer.

**WhatsApp and SMS replies.** S4 extends `messaging::inbound::receive` (messaging screening §7.6): when no open screening session matches the sender on the account, it looks up the **active** enrollment whose `phone_hash` is the sender's hash and that has at least one step claimed (`sending`) or sent through that account: the claim commits before the provider call (§7.6), so a reply that arrives before the send's result is written still finds its enrollment. A stop keyword (or the template's stop button) ends it `unsubscribed` (and the screening suppression row is written as before); any other message (text, a button, audio, an image) ends it `replied` with `reply_channel` the channel and stores the text (no media) as an inbound `outreach_messages` row with its `provider_message_hash`. Duplicates are deduplicated on that key, so a replayed webhook changes nothing. A message for no active enrollment and no open session is stored nowhere, as before.

**A stop keyword reaches outreach whatever owns the reply.** A stop keyword (or a template's stop button) from a number applies to every `active` enrollment of the organization whose `phone_hash` is the sender's hash, whether or not an open screening session took the message: after `receive` handles it for the session as before (the screening suppression row), the same transaction takes the address locks of §5.6, writes the outreach opt-outs, and ends each such enrollment `unsubscribed`, cancelling its `scheduled` messages on every channel. Reply ownership decides only where a message that is not a stop keyword goes.

**Applications.** The pipeline's intake function (pipeline spec §7.3) gains one step, after it locks the candidate and creates or attaches the application: every `active` enrollment of the candidate in the unit is ended in the same transaction, `replied` (`reply_channel = 'application'`) when the intake is the public intake of ATS-005 (sources `career_site`, `job_board`, `referral`, a resubmission included) **and its submission is confirmed**, and `completed` (`added_to_pipeline`) when it is a staff intake (staff, `talent_rediscovery`, `outreach`). Candidates are per unit (ATS-005 §3), so an application in another unit stops nothing there: no unit learns of another unit's applicant.

**An unconfirmed submission pauses; its confirmation stops.** An unconfirmed submission proves no control of the address (ATS-005 §7.6), so it must not end someone's sequence or record a reply in their name. While the candidate has an unconfirmed public submission in the unit at most 48 hours old, the claim takes no step (§7.6). ATS-005's confirmation transaction (candidate, then application, as there) gains one step: it ends every `active` enrollment of the candidate in the unit `replied` (`application`). When the submission expires unconfirmed, the paused steps are claimed at their recomputed `send_at`. One residual, as for every stop: a submission made after a step's claim committed does not recall that step.

**`CandidateReplied` is one transaction.** Every path above locks the candidate, then the enrollment `FOR UPDATE` (§4), checks it is `active`, writes the status, the inbound row, and the cancellation of every `scheduled` message together, and writes `outreach.candidate_replied`. The dispatcher's claim takes the enrollment `FOR SHARE` (§7.6), so a claim and a stop are ordered.

### 7.9 Add to pipeline (CE, S4)

`POST …/prospects/{prospect_id}/add-to-pipeline` (`outreach.manage` + `applications.manage`, user only): runs the pipeline's staff intake (pipeline spec §7.3: its locks, `accepts_applications`, the first active stage, dispatch `Enqueue`) with `source = 'outreach'`, sets the prospect `added` with the application ID, and ends an `active` enrollment `completed` (`added_to_pipeline`), in one transaction. `409 application-exists` when the candidate already has an application to the job (the prospect is then set `added` with it). The application is created by staff: never held, never unconfirmed (ATS-005 §7.6). Board cards show the `outreach` source badge.

### 7.10 Candidate data (CE, S1 to S4)

- **Provider.** S1 registers a `CandidateDataProvider` (consent and privacy spec §7.6, ADR 0004 §7) claiming `candidate_sourcing_profiles` and `job_prospects`; S2 adds `outreach_enrollments` and `outreach_messages`. `outreach_opt_outs` holds no `candidate_id`.
- **Export.** An `outreach` section: the sourcing profile, each prospect with its job title and status, and each enrollment with its sequence name, status, reasons, times, and every message with its subject, body (the footer and the placeholder `{opt_out_link}` as stored), `facts_used`, and status.
- **Erasure** (the provider's `erase`, under the candidate lock): the sourcing profile row is deleted, and with it a pending privacy notice (§6.7); `active` enrollments end `completed` (`candidate_erased`); addresses, address hashes, provider message hashes, subjects, and bodies are set to null; each enrollment's `steps_snapshot` is reduced to its identifiers and counts (each step's `id`, `channel`, and `wait_days`), its `subject`, `body`, and `whatsapp_template` removed, because a step's text can name the person; `scheduled` and `sending` messages are `cancelled` or `skipped` (`candidate_erased`); prospects, enrollments, and messages keep their rows for counts; `outreach_opt_outs` keeps its rows.

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Import, the Sourced list, sequences, enrollments, the calendar, dispatch, opt-out, replies, every page of this epic | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/`, `ats-channel-inspector` (test only) |

No requirement needs the Enterprise Edition. `client_reviewer` (EE) holds neither outreach permission and gets `403` on every outreach operation. The edition parity transcript gains an import and a sequence (S1) and an enrollment (S2).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1 → S2 → (S3, S5) → S4**. S1 delivers the API contract of import, the Sourced list, and sequences; S2 the contract of enrollments; the frontend slice S5 starts against them and does not wait for S3 or S4. S4, the cross-channel stop, carries the epic's end-to-end journey, so it also needs S5's pages.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1 Import, the Sourced list, and sequences (the contract) | ATS-001 S8a1 (the guarded `TenantTx`) | the ADR for B7 (placeholders and footer rendering only) |
| S2 Enrollments and the business-hours calendar (the enrollment contract) | S1, ATS-008 S1b (`messaging_suppressions`, the keyed address hash, channel accounts) | the ADR for B4, B5 |
| S3 Dispatch, the sender cap, and the one-click opt-out | S2, ATS-004 S2 (claim, send, fenced write; transactional enqueue), ATS-008 S1a (`MessagingChannel`, `FakeChannel`) | the ADR for B1, B5, B6, B7 |
| S4 Cross-channel auto-stop: replies, bounces, applications, and Add to pipeline | S3, S5, ATS-004 S1 (intake), ATS-005 S2 (public intake), ATS-008 S2 (`receive` over WhatsApp, the channel inspector) | the ADR for B2, B3, B5, B8 |
| S5 Sourcing page, sequence editor, and enrollment timeline | S1, S2 | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-004, ATS-005, ATS-006, ATS-007, ATS-008, ATS-010 to ATS-012, ATS-015, ATS-020, ATS-021, ATS-023 |
| :--- | :--- |
| S1 | Tables: `candidates` (create and activity update), `jobs` (read, composite keys), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004 S1, S3, ATS-008 S1a), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the provider list (`crates/ats-core/src/privacy/registry.rs`), the guardrail entry points (`crates/ats-core/src/jobs/`), the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`), the route coverage test, the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Tables: `messaging_suppressions`, `messaging_channel_accounts` (read; ATS-008 S1a, S1b). Files: the `CountryPack` trait and every pack's directory (`crates/ats-core/src/country_packs/`; ATS-005 S2, ATS-006 S2, ATS-008 S1a, ATS-015), `country_packs/country_timezones.tsv` (new), the keyed hash module of ATS-008 A6, the provider list, the cross-tenant proptest harness, the parity transcript, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S3 | Tables: `organizations` (`outreach_daily_cap`). Files: `OutboundEmail` and every `EmailSender` (`crates/ats-core/src/email/`; ATS-005 S2, ATS-015), `crates/ats-core/src/messaging/` (ATS-008 S2 to S4), `crates/ats-workers/src/lib.rs` (ATS-004 S2, ATS-005 S2, ATS-008, ATS-012), the API router (public opt-out routes) and the rate-limit layer, `docs/deployment/`, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S4 | Tables: `applications` (`source` value; ATS-005 S2, ATS-006 S2, ATS-007 S3), `messaging_messages` (none written; the routing order of `receive`). Files: `messaging::inbound::receive` (ATS-008 S1b, S2, S4), the pipeline intake (`crates/ats-core/src/pipeline/`; ATS-004 S1, ATS-005 S2, ATS-007 S3), the public intake (ATS-005 S2), the channel inspector crate (ATS-008 S2, S4), the API router (a public webhook route), the board card's source badge (ATS-004 S4, ATS-007 S5), `openapi/openapi.json`, the generated types, the Playwright fixtures, a new file in `migrations/`. |
| S5 | Files: the job page and its tabs (`frontend/src/routes/_app/jobs/$jobId.tsx`; ATS-003, ATS-004 S4, ATS-005, ATS-006 S5, ATS-008 S5), the candidate page (ATS-002 S9, ATS-007 S4), the organization settings page (`frontend/src/routes/_app/settings/`), the frontend router (a public route outside the app shell; ATS-005 S4, ATS-008 S4), the locale bundles `frontend/src/locales/en-US.json` and `pt-BR.json`, the Playwright fixtures (`frontend/e2e/`). |

### S1. Import, the Sourced list, and sequences (backend; full gate)

Depends on: ATS-001 S8a1 (§11.4). Waits for: the ADR answering B7 for rendering. Delivers the API contract S5 starts on.

1. Migration adds `candidate_sourcing_profiles`, `job_prospects`, and `outreach_sequences` (§5.1 to §5.3) with forced row-level security, the `tenant_isolation` policy, the composite foreign keys, and `CHECK` constraints on every closed set and length. The schema test passes.
2. Import (§6.1, §7.2): a new email creates the candidate, the profile, and the prospect (`201`); the same email again (in any case and with spaces) attaches to the same candidate (`200`, one candidate, one prospect) and updates only the fields sent; `null` clears a fact; an existing candidate's `full_name` and non-null `phone` are never overwritten (tests); a closed job gets `409 job-state-conflict` and writes nothing; per-field validation with pointers; the 600-per-hour limit (test on the injectable clock); an API key with `outreach.manage` imports, and `outreach.profile_imported` names the key; the import updates the candidate's activity and retention; no outreach message is queued and no automation runs (SQL over the Underway tables: the only task is the `outreach.privacy_notice` of a created candidate); **an import that creates a candidate sends no privacy notice email at once** (Mailpit receives nothing) and sets `privacy_notice_due_at` to the creation time plus 30 days, or plus one calendar month when earlier (an import on January 31 is due on February 28 or 29, never in March), an import that attaches to an existing candidate leaves it null and enqueues nothing, and `POST …/candidates` still sends the notice email at once (the consent spec's S3 criterion 4 test stays green) (§6.1, §6.7).
3. The Sourced list operations of §7.2: add an existing candidate, list with keyset paging (equal timestamps), dismiss (and `409` while an enrollment is `active`, tested in S2), the sourcing profile read and write; masked fields for a masking viewer. **The notice fields are system-owned:** a `PUT` of the sourcing profile and an import that name `privacy_notice_due_at`, `privacy_notice_given_at`, or `privacy_notice_via` each get `422` with the field's pointer, by a user and by an API key, and change no row; the `GET` returns them read-only.
4. **The privacy notice backstop** (§6.7 steps 1, 4, 5), in a deployment with S1 and no later slice of this epic: an import that creates a candidate enqueues one `outreach.privacy_notice` task scheduled 48 hours before the due date; on the injectable clock, nothing is sent before that time, and the notice email reaches Mailpit once, before the due date, also for a dismissed prospect; a due date that falls between two runs of the hourly sweep, with the task lost (deleted from the Underway tables), is still met: the sweep re-enqueues it and the email is sent before the due date; two runs send one email; a transient sender failure is retried and still lands before the due date; nothing is sent for a candidate erased before the scheduled time; **only a recorded delivery sets the marker:** `privacy_notice_given_at` and `privacy_notice_via` stay null after a sender failure, after every staff and API-key write, and after an import that attaches, and are set only by the accepted send (`notice_email`); `privacy_notice.sent` is written with its channel.
5. Sequences (§6.2, §6.6, §7.3): create, edit, activate, archive; 1 to 5 steps with every limit; an unknown placeholder, a fallback with `|` or braces, and a `whatsapp` step without a template are refused with the pointer; the SMS length check at maximum lengths; **the guardrail on outreach text:** a body asking for "young, energetic digital natives" (a `block` phrase of the baseline rules) is refused in `en-US` and its `pt-BR` equivalent, with the pointer `/steps/<i>/body`; a `warn` finding is returned and stored (tests).
6. **Rendering** (`outreach::render`, pure): every placeholder from its fact; `{first_name}` from a single-word and a multi-word name; `{skill}` prefers a skill matching a job criterion; a fallback is used when the fact is missing and `facts_used` says `fallback`; a missing fact without fallback is reported, never rendered empty; the footer of the recipient's pack is appended in the sequence's locale; **proptest:** for arbitrary facts (empty, Unicode, maximum lengths, text containing `{`, `}`, and placeholder-like strings) and arbitrary valid templates, the rendered text contains no unfilled placeholder except `{opt_out_link}`, every personal value it contains is a stored fact or a fallback of the template, and a fact's text is never interpreted as a placeholder.
7. The preview (§7.3) for a prospect with complete facts and one with a missing fact; it writes nothing.
8. `outreach.manage` and `outreach.read` join the role matrix per §7.1 (snapshot, `GET /v1/roles`, the multi-tenant spec table); an interviewer and a `client_reviewer` (EE) get `403` on every operation of the slice.
9. The candidate data provider claims the two candidate tables; the export has the `outreach` section; erasure deletes the sourcing profile (tests calling `erase`). `audit_logs` rows with IDs and field names only (canary over every fact and template text).
10. **Proptest, zero cross-tenant access:** the harness covers the three new tables and every new operation, with foreign organization, unit, job, candidate, prospect, and sequence IDs in the path and the body. The edition parity transcript gains an import and a sequence.

### S2. Enrollments and the business-hours calendar (backend; full gate)

Depends on: S1, ATS-008 S1b (§11.4). Waits for: the ADR answering B4 and B5. Delivers the enrollment contract.

1. Migration adds `outreach_enrollments` and `outreach_messages` (§5.4, §5.5) with forced row-level security, `CHECK` constraints on every closed set (`end_reason` set exactly when `completed`, `reply_channel` exactly when `replied`, `contact_permission` exactly when a step uses `whatsapp` or `sms`), the three partial unique indexes of §5.4, and the deduplication key of §5.5 (no column holds a raw provider ID). The schema test passes.
2. **The calendar** (§6.3, §7.5): `country_timezones.tsv` with a row for every assigned code; `business_calendar` per pack from `holidays.tsv`; the rule kinds and the `us_observed` shift; the committed vectors of 2026 to 2030 per pack (for example US Independence Day 2026 observed on Friday, July 3; Brazilian Carnival Tuesday 2027, February 9; Good Friday in Germany; a member state's own national day); **the proptest of §6.3** over every zone of the time zone database and every country of every pack; DST tests: a step due on the Friday before a spring-forward weekend and one due during the repeated hour of a fall-back night in `America/Sao_Paulo` (a zone without DST today, as a control), `America/New_York`, and `Europe/Berlin` land in the window.
3. Enrollment (§7.4): the check route and the enroll route with every reason of `409 outreach-recipient-unavailable`; `409 outreach-enrollment-active`; an archived sequence and a sequence of another job refused; `422 outreach-missing-fact` naming the step and the placeholder; `422` without the contact attestation when a step uses `whatsapp` or `sms`, and none needed for email; the zone resolution order (profile, request, country default) and `first_send_at` equal to `next_send_time` from now; a start that fails a check writes nothing (test hook after the writes leaves no enrollment or message); **no cross-unit signal:** for an address opted out from an enrollment of unit A, or enrolled in unit A, a caller scoped to unit B gets `unavailable` with a body byte-identical to the one for an address enrolled in another unit, and an organization-wide caller gets `opted_out` or `enrolled_elsewhere`; a change confined to a unit the caller cannot read changes no answer of either route except `available` to `unavailable` and back, with `first_send_at` null whenever unavailable (tests over the hidden state changing); enrolling with `OUTREACH_SENDING_ENABLED` off answers `409 outreach-sending-disabled` and writes nothing.
4. Cancel; the reads with the timeline (the first step `scheduled` with its `send_at`); dismissing a prospect with an `active` enrollment gets `409`.
5. **A correction ends the enrollment** (§6.5): staff correct the candidate's email after enrollment; in the same transaction every active enrollment of the candidate is `completed` (`recipient_changed`) and its scheduled messages `cancelled` (`recipient_changed`), and the old address gets no step claimed after the correction (the dispatcher run on the injectable clock past the next `send_at` claims nothing for it); a phone correction ends an enrollment that holds a phone and not one that does not; a change of case or spaces only ends nothing; a test hook that fails the correction after its writes leaves the enrollment `active`; staff then enroll the candidate again on the corrected address (`201`), and the new snapshot holds it.
6. An interviewer gets `403`; an API key gets `403` on enroll and cancel and reads an enrollment; a `client_reviewer` (EE) gets `403`.
7. The provider claims the two new tables; the export lists enrollments and messages; erasure ends an active enrollment `completed` (`candidate_erased`), nulls the addresses, hashes, subjects, and bodies, reduces `steps_snapshot` to step IDs, channels, and waits, and cancels scheduled messages (tests calling `erase`; canary over addresses, bodies, and a canary placed in the snapshot's subject, body, and template parameters, none left in any row after erasure, while the enrollment and message counts are unchanged).
8. **Proptest, zero cross-tenant access** covers the two tables and the enrollment operations. The parity transcript gains an enrollment.

### S3. Dispatch, the sender cap, and the one-click opt-out (backend and frontend; full gate)

Depends on: S2, ATS-004 S2, ATS-008 S1a (§11.4). Waits for: the ADR answering B1, B5, B6, and B7. A public token-authenticated route and sends to external providers: its pull request gets the adversarial review.

1. Migration adds `outreach_opt_outs` (§5.6) under forced row-level security and `organizations.outreach_daily_cap` (default 40, `CHECK` 1 to 200); the organization routes read and write it.
2. `OutboundEmail` gains `from_name`, `list_unsubscribe`, and the `Message-ID` of §7.6 (B6), and a permanent `Rejected` carries its `cause`: the code tables map an SMTP `5.1.1` to `RCPT TO` and Resend's invalid-recipient error to `Recipient`, and a request validation error, a sender-policy rejection, and an SMTP `5.7.x` to `Other` (tests per adapter); `SmtpSender` writes `List-Unsubscribe` and `List-Unsubscribe-Post: List-Unsubscribe=One-Click` and the display name with the configured address (a Mailpit test reads the headers); `ResendSender`'s request snapshot carries them; a CR or LF in either is refused before sending; existing callers are unchanged.
3. Dispatch (§7.6) with `RecordingEmailSender` and `FakeChannel`: a `Rejected { cause: Other }` marks the step `send_failed` and the enrollment stays `active`, only `cause: Recipient` ends it `bounced`; a sender deactivated, or removed from the unit, between enrollment and the next claim ends the enrollment `completed` (`sender_revoked`) and nothing is sent; a fact changed after activation to a `block` phrase makes the step `skipped` (`guardrail_block`); a step claimed before a correction of the recipient whose pre-send check runs after it is `cancelled` and not sent (§6.5); a step claimed before an opt-out of its address made from another enrollment is `skipped` (`opted_out`) at the pre-send check; while the candidate has an unconfirmed public submission no step is claimed, and after the submission expires the step is claimed at its recomputed `send_at`; with `OUTREACH_SENDING_ENABLED` off nothing is claimed; **WhatsApp first contact:** a WhatsApp-only sequence for a newly imported candidate sends the privacy notice email first (Mailpit receives it before `FakeChannel` records the template), and its first template is sent only after the notice is recorded; a notice task that fails permanently makes the WhatsApp step `skipped` (`notice_not_given`) and nothing reaches `FakeChannel` for it; **the sending switch at startup:** an S3-only deployment refuses to start the API and the worker with `OUTREACH_SENDING_ENABLED = true`, naming the reason, and starts with `false` (test over the startup configuration); an enrolled three-step sequence (email, WhatsApp, SMS) sends each step once at its `send_at` on the injectable clock, renders its facts and footer, fills `{opt_out_link}` only in what is sent (a test searches every row, response, and log line for the token and finds none), and completes the enrollment after the last; `missing_fact`, `suppressed`, `opted_out`, `no_channel_account`, and `address_busy` skips; a job closed before a step ends the enrollment `completed` (`job_not_open`); a hard bounce at send ends it `bounced`; `OptedOut` from the channel ends it `unsubscribed` with both opt-out rows; a permanent WhatsApp failure lets the next step go; the reliability tests of ADR 0008 §2 adapted to outreach messages (concurrent dispatchers send once; a claim expired before the send sends nothing; at most 5 attempts counted at the claim; the sweep re-enqueues a lost message); **the window at the claim:** a step whose task runs at 17:00:00 local is not claimed and its `send_at` moves to the next business day's 09:00 (test).
4. **The cap** (§6.4): 45 enrollments due at the same instant for one sender with the default cap send 40 and schedule 5 for when the oldest claims are 24 hours old, inside the window; two senders are counted apart; a retry does not count twice; the cap changed to 10 applies to the next claim; **the proptest of §6.4** with concurrent dispatchers.
5. **The template check** (§7.6) against `FakeChannel`'s template list: a missing template, one with another parameter count, and one without a stop button are refused with the pointer.
6. **The one-click opt-out** (§7.7): a `POST` with the RFC 8058 body opts out at once; a `GET` of the page's API changes nothing; the opt-out rows are written and the enrollment is `unsubscribed` with its scheduled messages cancelled; a second opt-out is a no-op; an ended enrollment's token still opts out; unknown, malformed, and erased tokens get the same `401`; a later enrollment for either address gets `409 outreach-recipient-unavailable` (`opted_out`); **coverage:** the opt-out of an email-only enrollment of a candidate with a phone also opts the phone out, and a later SMS enrollment is refused; an opt-out through an older, ended enrollment's link ends the candidate's newer `active` enrollment and cancels its scheduled step, and a step of it already claimed is `skipped` at the pre-send check; **the one-click token** opts out by `POST` and gets `401` from `current`, and the page token does both; **a link after a correction:** an email step is sent to a mistyped address, staff correct the email, and the old message's page token and one-click token each get `401` from both routes, no opt-out row is written, and the corrected address can still be enrolled; **an enrollment racing an opt-out:** a candidate of unit A opts out (email `e`, phone `p1`) while a candidate of unit B with the same email `e` and another phone `p2` is enrolled in an email and SMS sequence, in both commit orders (test hooks hold each transaction at its address locks): either the enrollment is refused `409 outreach-recipient-unavailable`, or it is ended `unsubscribed` with every scheduled message cancelled, so no step of it is claimed on email or on SMS; the one-click token is absent from the request log, trace spans, and error reports of a request that fails (test reads all three); the per-IP limit.
7. **The first outreach as the notice** (§6.7 step 2): the first sent email step sets `privacy_notice_given_at` with `outreach_email`, and the scheduled notice task then sends nothing; a first sent SMS step sets it with `outreach_sms`; a step that fails or is skipped sets nothing and the task still sends the notice email before the due date, also for an opted-out address; `privacy_notice.sent` is written with its channel.
8. **The opt-out page** `/outreach/opt-out#token=…` (public, outside the app shell): reads and removes the token from the URL, shows the organization and the job, one "Stop contacting me" button, and a confirmation; translated in `en-US` and `pt-BR`; deterministic `data-testid`s (REL-07), semantic tokens only, keyboard reachable. Playwright E2E (`frontend/e2e/outreach-opt-out.spec.ts`): S3 does not start with sending on, so the fixture seeds an enrollment and builds its page token with the E2E server's `OUTREACH_LINK_KEY`; opening `/outreach/opt-out#token=…` shows the organization and the job, and clicking the button shows the confirmation; the enrollment is `unsubscribed`. The `List-Unsubscribe` headers in Mailpit are criterion 2's test. In `en-US` and `pt-BR`, Light and Dark.
9. `docs/deployment/outreach.md`: `OUTREACH_LINK_KEY` and its rotation (old links stop working), `OUTREACH_REPLY_DOMAIN` and the inbound route to configure, `OUTREACH_INBOUND_SECRET`, the `generic_json` payload, the daily cap, the delivery guarantee, the WhatsApp template requirements, why no open tracking is used, `OUTREACH_SENDING_ENABLED` (on only in a release that contains S4), and the proxy setting that drops the opt-out query string from access logs.

### S4. Cross-channel auto-stop: replies, bounces, applications, and Add to pipeline (backend and frontend; full gate)

Depends on: S3, S5, ATS-004 S1, ATS-005 S2, ATS-008 S2 (§11.4). Waits for: the ADR answering B2, B3, B5, and B8. Webhook authentication, a change to `receive`, and to the pipeline intake: its pull request gets the adversarial review.

1. The inbound email route and `generic_json` (§7.8). **Signature tests:** a valid signature is accepted; one changed byte of body or signature, a truncated signature, a missing prefix, and a missing header each give the same `401` and write nothing; the body is not parsed before the check (invalid JSON with a wrong signature gets `401`); the comparison is constant time (a source test fails on `==` between signature values in the module).
2. **Email replies:** a reply to the reply address ends the enrollment `replied` (`email`), stores the text, and cancels every scheduled step of every channel; a reply from another `From` stops it too and is marked `sender_differs`; an auto-reply is stored and stops nothing; a token that does not verify is ignored; a duplicate delivery (same `Message-ID`) changes nothing. **Bounces:** a permanent bounce for an email step ends it `bounced`, also when it arrives before the send's result is written (the result then schedules nothing); a transient one changes nothing; a bounce whose `original_message_id` does not verify, names another organization's message with a forged `mac`, or whose recipient does not match the message's address is ignored, and a delivery-report-shaped email arriving as a `Message` is routed as a reply, never as a bounce. From S4, startup refuses `OUTREACH_SENDING_ENABLED` without `OUTREACH_REPLY_DOMAIN` and `OUTREACH_INBOUND_SECRET`.
3. **WhatsApp and SMS replies** through `receive` with `FakeChannel`: a text, a button, an audio, and an image from the enrolled number each end the enrollment `replied` with the channel; a stop keyword and the template's stop button end it `unsubscribed` with both opt-out rows; an open screening session on the number takes a message that is not a stop keyword first and the enrollment is untouched; **a stop keyword absorbed by screening:** after an SMS step is sent, a screening session is opened on the same number, and the person sends `STOP` while an email follow-up is scheduled: the screening suppression row is written, the enrollment ends `unsubscribed` with the outreach opt-out rows, and the email follow-up is `cancelled` and never claimed; a number with no active enrollment stores nothing; a replayed delivery changes nothing; a reply that arrives while the first step is `sending` (before its result is written) ends the enrollment `replied` and no later step is sent.
4. **Applications:** a public application (`career_site`) of the enrolled candidate ends the enrollment `replied` (`application`) in the intake's transaction (a test hook that fails the intake after its writes leaves the enrollment `active`); an unconfirmed submission pauses it (no step claimed, the enrollment still `active`, no `outreach.candidate_replied` row) and its confirmation ends it `replied` (`application`) in the confirmation's transaction, while its expiry after 48 hours resumes it; a staff intake to another job of the unit ends it `completed` (`added_to_pipeline`); an application in another unit (another candidate record with the same email) stops nothing.
5. **Add to pipeline** (§7.9): the application in the first active stage with `source = 'outreach'`, not held, the prospect `added`, the enrollment `completed`; `409 application-exists`; a key gets `403`; the board card shows the source badge.
6. **Proptest, zero dispatches after `CandidateReplied`** (§6.5): sequences of up to 100 events over the real dispatcher with `RecordingEmailSender` and `FakeChannel`, interleaving dispatcher claims, pre-send checks, and sends with replies on every channel, applications, bounces, opt-outs, unconfirmed submissions with their confirmation or expiry, duplicated and reordered webhooks, corrections of the recipient, and erasure; after any stop commits, no claim of the enrollment commits, every scheduled message is `cancelled`, the terminal status never changes, and the providers record at most one send whose claim and pre-send check both preceded the stop.
7. The channel inspector (B8) gains `POST /inspector/email/inbound` (`{ to, from, subject, text, auto_submitted? }` and `{ bounce_of, permanent }`), which builds and signs a `generic_json` delivery and posts it to Talvoro; an integration test runs an email step to Mailpit, a reply through the inspector, and the stop.
8. **The epic's journey, Playwright E2E** (`frontend/e2e/outreach-auto-stop.spec.ts`), with Mailpit, the channel inspector, and S5's pages: a recruiter imports two profiles into an open BR job's Sourced list, writes a three-step sequence (email, WhatsApp, email) with facts and a fallback, previews it, activates it, and enrolls both (ticking the contact attestation); on the injectable clock moved to the next business window, the first email of each reaches Mailpit with the facts and the footer; the first candidate replies to the email through the mock webhook (the inspector), and the second sends a WhatsApp reply through the inspector after its template step; each prospect's row shows the **Replied** auto-stop badge with its channel, and each timeline shows the reply and the remaining steps **Cancelled**; no further message reaches Mailpit or the inspector after another clock advance; the Underway queue has no pending `outreach.dispatch` task for either enrollment (SQL through the test database). In `en-US` and `pt-BR`, Light and Dark.

### S5. Sourcing page, sequence editor, and enrollment timeline (frontend)

Depends on: S1, S2. Criteria 1 to 3 can be built as soon as S1 is on `main`.

1. **The job's Sourcing page** (`/jobs/{job_id}/sourcing`, a tab of the job page, `outreach.read`): the Sourced list in a `TanStack Table` with name, current title and company, source, enrollment status badge (`Active`, `Replied` with its channel icon, `Bounced`, `Unsubscribed`, `Completed`), next send time in the recipient's zone and the viewer's, and a "Why" popover listing the facts used; filters by status; keyset infinite scroll; empty state.
2. **Import** (`outreach.manage`): a dialog with the fields of §7.2 (skills as chips, the time zone as a searchable list); after import, the row appears; field errors on their field.
3. **The sequence editor** (`outreach.manage`): add, reorder, and remove up to 5 steps; per step the channel, the wait, the subject and body for email and SMS with placeholder insertion from a list (with fallback text), and the WhatsApp template name, language, and parameter mapping; a live character count for SMS including the footer; the guardrail's findings on their step, translated; **the preview** for a chosen prospect, each fact highlighted and labelled with its source field, missing facts listed; activate and archive with confirmation.
4. **Enrollment** (`outreach.manage` and `candidates.pii.read`): "Enroll" on a prospect opens a dialog with the sequence, the result of the enrollment check (each address available or its translated reason, `unavailable` and `enrolled_elsewhere` included), the resolved time zone (changeable), the first send time, missing facts, and, when a step uses WhatsApp or SMS, the pack's contact attestation text with a checkbox that must be ticked before "Enroll" is enabled.
5. **The enrollment timeline** (in a drawer from the row, and on the candidate page): every step with its channel, status, planned and actual times, rendered text (the opt-out link shown as a label, never a URL), `facts_used`; skipped and **cancelled** steps with their translated reason; the reply (plain text, `sender_differs` marked) and the auto-stop banner stating which channel stopped the sequence; "Cancel sequence" with confirmation. While the enrollment is `active`, the drawer refetches on an interval with the header `X-Talvoro-Background: 1` (ADR 0009 §4).
6. **Organization settings:** the daily cap per sender (`organization.manage`), 1 to 200.
7. Users without `outreach.read` see no Sourcing tab; without `outreach.manage`, no import, editor, enroll, or cancel action. Deterministic `data-testid`s (REL-07), semantic tokens only, keyboard reachable.
8. Playwright E2E (`frontend/e2e/outreach-sequences.spec.ts`): a recruiter imports a profile, writes and previews a two-step email sequence with a fallback, activates it, enrolls the prospect, and sees the timeline with the first step scheduled inside the recipient's business hours; cancels it and sees the step cancelled; a hiring manager sees the page read-only; an interviewer has no tab. In `en-US` and `pt-BR`, Light and Dark.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. This epic adds no dependency: `jiff` (already in the workspace) supplies the time zone database (B4); any new crate goes to the CTO before it lands.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- `proptest`: rendering never sends an unfilled placeholder or an unstored personal value (S1); business-hours window compliance across every time zone, weekends, holidays, and DST (S2); the sender cap under concurrent dispatchers (S3); zero dispatches after `CandidateReplied` (S4); zero cross-tenant access (S1, S2).
- Integration tests: import identity and facts, sequences with the guardrail (S1); enrollment checks and the no-cross-unit-signal rule (S2); dispatch reliability, the cap, the template check, the opt-out (S3); signed inbound email, `receive` routing, the intake stop, Add to pipeline (S4).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: the opt-out page (S3); import, sequence, preview, enroll, and cancel (S5); the auto-stop journey through Mailpit and the mock webhook with the Replied badge and cancelled steps (S4).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-009 S1 | Passive-candidate import into a job's Sourced list (`POST …/crm/import-profile`) with email identity and sourcing facts, outreach sequences with factual placeholders, fallbacks, the Country Pack footer, the legal guardrail, and a preview, the scheduled privacy notice of an imported candidate, `outreach.manage` and `outreach.read` | `cargo test -p ats-core -p ats-api` (import identity, privacy notice backstop, rendering proptest, sequence guardrail, role matrix, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-009 S2 | Outreach enrollments with snapshotted addresses, opt-out, suppression and one-owner checks without a cross-unit signal, contact attestation, and the business-hours calendar per Country Pack (time zones, weekends, public holidays) | `cargo test -p ats-core -p ats-api` (business-hours proptest over every zone, holiday vectors, enrollment checks, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-009 S3 | Sequence dispatch over email, WhatsApp, and SMS inside business hours with a per-sender daily cap, hard bounces, the WhatsApp template check, and the one-click opt-out (RFC 8058) with its public page | `frontend/e2e/outreach-opt-out.spec.ts`; `cargo test -p ats-core -p ats-api -p ats-workers` (sender cap proptest, dispatch reliability, opt-out) | Full (UI) |
| ATS-009 S4 | Cross-channel auto-stop: email replies and bounces through a signed inbound webhook, WhatsApp and SMS replies, career-site applications, `CandidateReplied` cancelling every pending step, and Add to pipeline | `frontend/e2e/outreach-auto-stop.spec.ts`; `cargo test -p ats-core -p ats-api -p ats-workers` (zero dispatches after `CandidateReplied` proptest, inbound signature, intake stop) | Full (UI) |
| ATS-009 S5 | Job Sourcing page with the Sourced list and status badges, profile import, the sequence editor with preview, enrollment with the contact attestation, the enrollment timeline with cancelled steps, the daily cap setting | `frontend/e2e/outreach-sequences.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board decisions

- **Q1. What the "Sourced stage" is.** **Option A (decided, what this spec ships):** the job's pre-pipeline **Sourced** list (`job_prospects`): a prospect has not applied, holds no application, and triggers no stage-entry automation (a first-stage "candidate email" automation would otherwise write to a person who never applied); Add to pipeline makes the application (§7.9). **Option B:** a seventh default pipeline stage `sourced` before `applied`: a data migration of every existing job's pipeline, a change to ATS-004's intake (applications must not land in it) and to its six-stage tests, and prospects counted in the application funnel.
- **Q2. Personalization without AI on a sourced person's data.** **Option A (decided, what this spec ships):** messages are generated deterministically from stored facts with placeholders and fallbacks (§6.2), so nothing is invented and no LLM processes the data of a person who never consented. **Option B:** an LLM writes a personal line per candidate from their profile: it needs a legal basis the consent model does not have for sourced people (no ledger grant exists for them), and a factuality check of its output; Phase 2 (§12).

The Board decided option A of each on 2026-12-05. The Sourced list is a pre-pipeline list per job, no existing pipeline is migrated, and the funnel counts applicants only. Outbound messages are built deterministically from stored facts, and a missing fact without a fallback blocks the step. An LLM-written line stays in Phase 2 (§12) and needs its own legal basis first.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| B1 | Dispatch scheduling and the cap lock: one Underway task per message scheduled for its `send_at` (as this spec assumes) or a periodic sweep; the claim, pre-send check, and fenced write of ADR 0008 §2 for `outreach_messages`; the lock that serializes the cap count per sender (an advisory lock keyed by organization and sender, or a sender row). | §7.6, §6.4: a task per message with a 15-minute lost-task sweep; the cap counted in the claim statement under a per-sender lock. | S3, S4 |
| B2 | Inbound email ingress: the `InboundEmailSource` trait, the `generic_json` shape and signature, the reply token's derivation, minting the organization scope from a verified token, the auto-reply rule, and the bounce events: only from the relay's delivery status channel, routed by the signed `Message-ID` of §7.6 and the recipient's hash. | §7.8. | S4 |
| B3 | `messaging::inbound::receive` with outreach: the routing order (an open screening session first, then an active enrollment by `phone_hash` on that account), the deduplication key of `outreach_messages`, and the locks. | §7.8, §4: candidate, application, enrollment, outreach message. | S4 |
| B4 | The time zone database and calendars: `jiff`'s database source (bundled for reproducible results, or the system's `tzdata`), the `holidays.tsv` rule format and Easter computation, and the default zone table's source. | §6.3: rules, not date lists; one default zone per country; the proptest over every zone. | S2 |
| B5 | The lock order and the intake hook: enrollments after the application row (ADR 0008 §3), the stop inside the intake transaction for the public and staff intakes, the enrollment `FOR SHARE` at the claim, and the address locks that serialize an enrollment with an opt-out or a suppression (the lock kind, its key, and the bounded retry of an opt-out that finds an unlocked candidate). | §4, §5.6, §7.4, §7.6, §7.8. | S2, S3, S4 |
| B6 | `OutboundEmail` additions: `from_name`, `list_unsubscribe`, and a caller-set `Message-ID`, their validation, the RFC 8058 headers in `SmtpSender` and `ResendSender`; the `cause` of a permanent `Rejected` (`Recipient` or `Other`) and each adapter's code table. | §7.6. | S3 |
| B7 | Link tokens and rendering: `OUTREACH_LINK_KEY` (required when outreach is used), the derivations for the page, one-click, reply, and `Message-ID` tokens, rotation, where `{opt_out_link}` is filled so no row or log holds it, and the query-string redaction across logs, spans, metrics, and error reports. | §4, §7.6, §7.7, §7.8. | S1, S3, S4 |
| B8 | The channel inspector's email side (in the inspector crate of ATS-008 A8) and how the E2E servers start it. | §9 S4 criterion 7. | S4 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | The Sourced list is not a pipeline stage (Q1, option A): a prospect becomes an application only by applying or by Add to pipeline, so no stage automation writes to someone who never applied and the funnel counts applicants only. |
| P2 | Factual, profile-anchored generation is deterministic (Q2, option A): every personal detail is a stored fact named by a placeholder, a missing fact without a fallback blocks the step, and each message records which facts it used. |
| P3 | A stop is the safe direction: any reply (from any address), any confirmed application through the public intake, and any opt-out stops the sequence at once; only an automatic reply does not. An unconfirmed submission proves nothing about who sent it, so it pauses the sequence until it is confirmed (a stop) or expires (the sequence resumes). |
| P4 | Permission to contact on WhatsApp and SMS comes from a staff attestation with the pack's text, as in the messaging screening spec (P9 there). Email needs none, and its footer says where the profile was found and how to stop. |
| P5 | An outreach opt-out covers every address of the person for outreach, and survives erasure; it does not block screening about an application the person later submits. A screening suppression of a channel also blocks outreach on it. |
| P6 | The first message is the notice to a person whose data came from elsewhere: the footer names the controller, the purpose, the source, the privacy contact, and the opt-out. An import therefore sends no privacy notice email at creation; a candidate never sent an email or SMS step gets the privacy notice email before 30 days (and never later than one month) have passed, from a task scheduled at the import, and no WhatsApp step goes to them before it (§6.7). Counsel reviews the footers and attestation texts per pack before production use. |
| P7 | Outreach text passes the job ad's legal guardrail, because it speaks for the employer about the job. |
| P8 | Business hours are 09:00 to 17:00 on business days in the recipient's zone and country, not the sender's; the cap is a rolling 24 hours per sender, so it holds across zones. |
| P9 | No open or click tracking: the sequence stops on what the person does (reply, apply, opt out), not on what their mail client loads. |
| P10 | One active enrollment per person and address in an organization, so an inbound reply has exactly one owner; a unit-scoped caller learns only that the address is unavailable, never where or why. That one bit is the stated cost of an organization-wide owner and opt-out (§7.4). |
| P11 | A sequence speaks for the user who enrolled it: when that user is deactivated or loses `outreach.manage` in the unit, it ends. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| The guarded `TenantTx` constructor and `DbError::LockTimeout` (ADR 0007 §1) | ATS-001 S8a1 | every write of S1 to S4 |
| `messaging_suppressions`, the keyed address hash (ATS-008 A6), `messaging_channel_accounts`, and `messaging::inbound::receive` | ATS-008 S1a, S1b (spec pull request #75) | S2, S3, S4 |
| The `MessagingChannel` trait, `send` with templates, `capabilities`, `FakeChannel` | ATS-008 S1a | S3 |
| The WhatsApp adapter's webhook, the account's template read, and the channel inspector crate | ATS-008 S2 | S3 criterion 5 (shape only; tested with `FakeChannel`), S4 |
| The claim, send, and fenced write of ADR 0008 §2 and the transactional enqueue on a `TenantTx` in code | ATS-004 S2 | S3 |
| `applications`, the intake function with its dispatch modes, the board card's source | ATS-004 S1, S4 | S4 |
| The public intake, identity resolution per unit, and the `applications.source` values `career_site`, `job_board`, `referral` | ATS-005 S2 (spec pull request #68) | S4 |
| The candidate's `privacy_notice` record and its due date (consent and privacy spec revision 7, §7.12), which replace the three notice columns of §5.1 | ATS-002 revision 7 (spec pull request #89, ADR 0010 pull request #88), not a dependency: §6.7 works on `main` as written, and the amendment that follows ADR 0010 moves it onto that record | S1, S3 |
| `applications.source` value `talent_rediscovery` | ATS-007 S3 (spec pull request #74), not a dependency: S4's `CHECK` change keeps every value present on `main` when it lands | S4 |

Already on `main`: `candidates` with `email`, `phone`, `country_code`, and `locale`; `PiiMasker`, `audit_logs`, the provider registry, the candidate export, and erasure (ATS-002); jobs with `location_country_code` and the legal guardrail (ATS-003 S1, S2); the Country Pack registry and `countries.tsv` (ATS-001 S3); `EmailSender`, Mailpit, and the Underway worker (ATS-000); ADR 0008 and ADR 0009.

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- An LLM-written personal line per candidate, under a legal basis decided by the Board, with a factuality check against the stored facts (§11.1 Q2, option B), and AI drafting of a sequence's templates from the job.
- Enrolling from the talent pool search page and from rediscovery suggestions (ATS-007), bulk enrollment, and showing prospects in the board's leading "Sourced / Rediscovered" column.
- A two-way inbox to continue a conversation from Talvoro after the reply.
- Named inbound email adapters (for example a provider's signed inbound route) beside `generic_json`.
- Holiday calendars and non-Saturday-Sunday weekends for the `generic` pack's countries, subnational holidays (US states, Brazilian states and cities), and per-sequence business hours.
- An automatic warm-up ramp per new sender, and per-sender caps.
- An erasure requested by the person writing an outreach opt-out, so a later re-import cannot message them.
- Re-subscribing after an opt-out, and a staff view of the opt-out list.
- A/B variants of a step, and send-time optimization.
- More channels behind the trait.

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Outbound sourcing" section.

- **Sourced list**: a job's list of prospects: people the team intends to contact about the job who have not applied. It is the epic's "Sourced stage", and it is not a pipeline stage.
- **Prospect**: one candidate on one job's Sourced list, `sourced`, `added` to the pipeline, or `dismissed`.
- **Sourcing profile**: the facts a sourcer captured about a candidate (headline, current title and company, skills, profile URL, time zone, source), used to personalize messages.
- **Profile import**: capturing a passive candidate into a job's Sourced list in one request, matched by email inside the unit.
- **Outreach sequence**: up to five timed steps of email, WhatsApp, or SMS messages written for one job.
- **Enrollment**: one run of one sequence for one prospect, `active` until it is `replied`, `bounced`, `unsubscribed`, or `completed`.
- **Fact placeholder**: a named slot in a step's text, such as `{current_company}`, filled only from a stored fact, with an optional fallback text.
- **Business window**: 09:00 to 17:00 on a business day (no weekend, no public holiday) in the recipient's time zone and country; no step is sent outside it.
- **Business calendar**: a Country Pack's weekend days and public holiday rules for a country.
- **Daily cap**: the most messages one sender may send in any 24 hours; 40 by default.
- **Sender**: the user in whose name an email step goes, or the channel account a WhatsApp or SMS step uses.
- **Dispatch**: the claim of one outbound message for sending; the decision that commits before the provider call.
- **CandidateReplied**: the event that ends an enrollment as `replied` because the person replied on any channel or applied on the career site; it cancels every pending step.
- **Cross-channel stop**: the rule that a reply on any channel, or an application, stops every channel of the sequence at once.
- **One-click opt-out**: the link and the `List-Unsubscribe-Post` header that stop all outreach of the organization to the person in one action.
- **Outreach opt-out**: the record, kept after erasure, that an address asked the organization to stop recruiting outreach.
- **Hard bounce**: a permanent rejection of an email by the recipient's server, at send or in a delivery status notification; it ends the enrollment as `bounced`.
