# Asynchronous Audio and Text Screening over Messaging Channels

- **Status:** Draft (revision 2). Slices S1a, S1b, and S2 to S5 are ready to file once this spec is merged. S1a builds on ATS-001 S8a1 (the guarded `TenantTx` of ADR 0007 §1); S1b also builds on ATS-004 S1 (`applications`) and S2 (the transactional enqueue on a `TenantTx`, ADR 0008 §2); none of them is on `main` yet (§11.4). Every backend slice builds on the architecture decisions A1 to A9 (§11.2), which the CTO answers in an ADR before that slice's own code starts.
- **Edition:** Community Edition (`AGPL-3.0-only`: `ats-core`, `ats-api`, `ats-workers`, `frontend/`) for every requirement of this spec (§8). Every slice builds and passes tests in both editions, and both editions serve one OpenAPI contract.
- **Epic:** ATS-008. Depends on ATS-000 (`docs/specs/shared-core-infrastructure.md`: storage, the LLM gateway, email, the Underway worker), ATS-002 + ATS-017 (`docs/specs/consent-privacy-and-ai-audit.md`, ADR 0004: the consent guard, the AI audit log, erasure), ATS-004 (`docs/specs/pipeline-and-scorecards.md`, ADR 0008, ADR 0009: applications, the application drawer, the transactional enqueue), ATS-003 (`docs/specs/job-requisitions.md`, ADR 0005: jobs and the legal guardrail), and ATS-001 (`docs/specs/multi-tenant-workspaces.md`, ADR 0003: tenancy, roles, Country Packs, encrypted secrets).

## 1. Why

The first screening call is the most repeated task in recruiting: a recruiter calls each applicant, asks the same five questions, takes notes, and tries to remember who said what. Candidates miss the call because they are at work. In Brazil, most of Latin America, and much of Europe, people answer recruiters on WhatsApp, often with a voice note, not by email; in the United States, a text message is the norm.

Talvoro runs that first screen asynchronously on the channel the candidate's market uses. The candidate answers each question when it suits them, by text or by voice note. Talvoro stores the audio, transcribes it, asks at most one follow-up when an answer is too vague, and scores each answer against a rubric the hiring team wrote. The recruiter reads one timeline per candidate: the questions, the audio with its transcript, and a score per question whose every point links to the words that earned it.

Three rules shape the feature:

- **Consent first.** The candidate chooses, in the channel, whether AI may transcribe and score their answers. A candidate who declines still takes part, and a person reviews their answers; no AI touches them.
- **No automatic decisions.** A screening score never moves, hides, or rejects an application. It is information for a person.
- **The channel's own rules are kept by code.** A WhatsApp business message outside Meta's 24-hour service window is always an approved template; a `STOP` always ends the conversation and is remembered.

This epic delivers:

- the **screening session**: a state machine (`initiated`, `awaiting_consent`, `in_question_loop`, `completed`, `opted_out`, `expired`) with its messages;
- the pluggable **`MessagingChannel`** trait, chosen by the job's Country Pack, with a WhatsApp Business Cloud API adapter, an SMS adapter, an email channel with a candidate answer page, and a deterministic test channel;
- **secure webhooks**: constant-time HMAC verification and idempotent deduplication by the provider's message ID;
- **audio**: download, storage, transcription through the LLM gateway, rubric scoring, and at most one probing follow-up per question, all driven by events, with no worker waiting for a reply;
- the staff **screening panel** on the candidate card: the timeline, an audio player, the transcript, and a per-question score panel.

## 2. Scope

The epic's acceptance criteria (the epics pack) and nothing more. Anything beyond them is in §12, Phase 2.

1. **Tables (CE).** `messaging_sessions` with the six statuses of the epic, and `messaging_messages`; with them the tables the sessions need: the channel accounts, the job's screening questions, the answer scores, and the opt-out suppression list (§5).
2. **The `MessagingChannel` trait (CE), routed by the active Country Pack.** `br`, `eu`, and the `generic` pack (which covers Latin America) prefer WhatsApp Cloud API v21 or later; `us` prefers SMS; every pack falls back to email (§7.2).
3. **Webhook security (CE).** Constant-time HMAC-SHA256 verification of `X-Hub-Signature-256` over the raw body, and idempotent deduplication by `wa_message_id` (§7.6). The SMS adapter verifies its provider's signature the same way (§7.12).
4. **The 24-hour service window (CE).** A WhatsApp message sent when the candidate's last message is 24 hours old or older, or when the candidate has never written, is an approved template (HSM) (§7.7).
5. **Audio and the question loop (CE).** `.ogg`/Opus audio downloaded, stored, transcribed, and scored; at most one probing follow-up per vague answer; event-driven turn completion: a worker job finishes as soon as its turn is handled, and nothing polls for a reply (§7.9 to §7.11).
6. **Frontend (CE).** On the candidate card: the audio player, the transcript timeline, and the per-question score panel; plus the pages the loop needs to run: messaging channel settings, the job's screening questions, starting a screening, and the candidate's answer page of the email channel (§9).
7. **Verification (CE).** `proptest` on webhook replay idempotency and on the 24-hour template rule; a differential test proving identical scoring for an audio transcript and for typed web text; Playwright E2E with a local mock WhatsApp and SMS inspector that runs the full Q&A loop and checks that the Underway queue is idle at the end (§10).

## 3. Out of scope

- **Enterprise multi-number routing per subsidiary or RPO client, and bulk hunting campaigns.** The epics pack names them in its license scope, not in its deliverables or its verification gate. In this epic, each organization has at most one active account per channel kind (§5.1), and a screening is started for one application at a time (§12).
- **Outbound sourcing sequences and cross-channel auto-stop (ATS-009).** ATS-009 sends over the channels this epic adds; it reads the suppression list (§5.6) and builds its own sequences.
- **Live AI interviews (ATS-010)** and **interview scheduling (ATS-012).**
- **Any automatic decision.** No score, flag, or opt-out moves, hides, or rejects an application (positioning: integrity signals never auto-reject).
- **Free text written by the AI to the candidate.** Every message a candidate receives is written by staff (a question or its follow-up) or comes from the Country Pack's message files (§6.3). The LLM never writes text that is sent (P3).
- **Audio answers on SMS and email.** These channels carry text only in this epic.
- Everything listed in §12 (Phase 2).

## 4. Conventions for every slice

Everything in §4 of the shared core spec, the multi-tenant spec, the consent and privacy spec, the job requisitions spec, and the pipeline spec applies: typed configuration, no PII in logs, the injectable clock, no `sleep`, tenant-owned tables under forced row-level security with the schema test, `TenantTx` only through `AuthContext` (or a scope minted from a payload's organization, as the retention sweeper does), the guarded `TenantTx` of ADR 0007 §1 for every write, the cross-tenant proptest extended in every slice that adds a tenant table or an operation, `404` for another organization's IDs, and `403` inside the caller's organization. In addition:

- **Typed IDs.** `ChannelAccountId`, `ScreeningQuestionSetId`, `MessagingSessionId`, `MessagingMessageId`, and `AnswerScoreId` are distinct newtypes over UUID.
- **Business-unit-owned sessions.** Sessions, messages, and scores belong to the application's business unit and live under `/v1/business-units/{business_unit_id}/…` (`…` below). Channel accounts belong to the organization (`/v1/messaging/accounts`).
- **One lock order.** Sessions extend the order of ADR 0008 §3: **candidate row, application row, session row, message row**, rows of one kind in ascending ID order. Nothing locks a candidate or an application while it holds a session row. Every write of a session or its messages locks the candidate row first and checks `anonymized_at` under it, so erasure (ADR 0004 §1) and a screening write are ordered.
- **Candidate text is untrusted.** An answer, a transcript, or anything a provider sends is candidate data: it reaches the LLM only through `complete_for_candidate` or `transcribe_for_candidate` with the label `untrusted_candidate_data`, and it never appears in logs, metric labels, Problem Details, `audit_logs`, job payloads, or error text.
- **Provider secrets** (access tokens, app secrets, auth tokens, verify tokens) are encrypted with `SECRETS_ENCRYPTION_KEYS` (ADR 0003 §6), bound to the organization, table, and column, write-only in the API, and never logged.
- **Addresses are PII; their hash is not stored as an address.** A session stores the recipient's address (an E.164 phone or an email) for sending, and a keyed hash of it for lookup (`address_hash`, A6). Lookups by an inbound sender use the hash.
- **Provider HTTP calls** go through one timeout-bounded client per adapter, with base URLs from configuration (`WHATSAPP_GRAPH_BASE_URL`, default `https://graph.facebook.com/v21.0`; `TWILIO_BASE_URL`, default `https://api.twilio.com`), so the channel inspector (§7.15) stands in for the providers in tests. A Graph API version below `v21.0` in the configured URL refuses startup.
- **JSON columns** (`questions`, `questions_snapshot`, `notice_snapshot`, `templates`, `criteria_results`) are typed in Rust, with `#[serde(default)]` on every optional member (REL-02) and unknown members rejected on write.
- **Problem types added by this epic** (RFC 7807, as in shared core §5.3):

| Type slug | Status | When |
| :--- | :--- | :--- |
| `messaging-channel-unavailable` | 409 | No channel of the job's Country Pack can reach the candidate (§7.2). The body lists, per channel kind, the reason: `not_configured`, `no_address`, `suppressed`, and for an open session of another application on the same address `address_busy` (a caller with organization-wide scope) or `unavailable` (a unit-scoped caller, §7.2). |
| `screening-session-active` | 409 | The application already has an open session (§5.3). The body carries that session's ID and nothing else. An open session of another application on the same address is not this type: it makes the channel unavailable (§7.2), with the same body whatever unit the other session belongs to, so the answer never says in which unit or for which job the person is being screened. |
| `screening-not-configured` | 409 | The job has no screening questions. |
| `webhook-signature-invalid` | 401 | A webhook whose signature is missing, malformed, or wrong, or whose account is unknown or disabled. The cases are indistinguishable. |

- **Existing types reused:** `validation-failed`, `forbidden`, `not-found`, `conflict`, `candidate-anonymized`, `consent-required`, `job-state-conflict`, `pipeline-not-ready`, `encryption-not-configured`, `rate-limited`, `csrf-rejected`, `payload-too-large`, and the retryable `503` of a lock timeout (ADR 0007 §1).

## 5. Data model

Column lists are the product contract. The ADR may add technical columns.

### 5.1 `messaging_channel_accounts` (CE, S1a; adapters S2 and S4)

One row per provider account of an organization. At most one `active` account per (organization, `kind`) (a partial unique index).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. It is also the path segment of the account's webhook URL (§7.6). |
| `organization_id` | uuid | Foreign key; row-level security. |
| `kind` | text | `whatsapp` or `sms`. The email channel needs no account: it uses the shared `EmailSender`. |
| `adapter` | text | `whatsapp_cloud` for `whatsapp`, `twilio` for `sms`. |
| `display_name` | text | 1 to 80 characters. Staff text. |
| `sender_id` | text | `whatsapp`: the Cloud API phone number ID. `sms`: the sending number in E.164. |
| `provider_account_id` | text | `whatsapp`: the WhatsApp Business Account ID. `sms`: the Twilio account SID. |
| `access_secret` | bytea | Encrypted. `whatsapp`: the access token. `sms`: the auth token (which also signs its webhooks). |
| `webhook_secret` | bytea, nullable | Encrypted. `whatsapp`: the app secret that signs webhooks. Null for `sms`. |
| `verify_token` | bytea, nullable | Encrypted. `whatsapp`: the token of the subscription handshake, generated by the server (32 random bytes) and shown once. Null for `sms`. |
| `templates` | jsonb | `whatsapp` only: `{ opening: { name, languages: { "en-US": code, "pt-BR": code } }, resume: { … } }`, the approved template names per locale (§7.7). The `opening` template of each locale carries the pack's opening text and two quick-reply buttons, `1` and `2` (§6.2); the account check refuses a name that is not that template (§7.3). `{}` for `sms`. |
| `status` | text | `active` or `disabled`. A disabled account sends nothing and its webhooks get `401`. |
| `created_at`, `updated_at` | timestamptz | |

### 5.2 `screening_question_sets` (CE, S1a)

At most one per job (unique `job_id`). The job's language is the questions' language.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`; row-level security. |
| `questions` | jsonb | `[ { id, text, criteria: [ { id, text } ], follow_up } ]`, 1 to 10 questions. `text` 1 to 500 characters; `criteria` 1 to 5, each `text` 1 to 200 characters (what a good answer contains); `follow_up` null or 1 to 300 characters (the probe sent when the answer is vague; null means the pack's default probe, §6.3). IDs are UUIDs the server assigns when missing. |
| `created_at`, `updated_at` | timestamptz | |

### 5.3 `messaging_sessions` (CE, S1b)

One screening of one application over one channel.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `job_id`, `application_id`, `candidate_id` | uuid | Foreign keys; row-level security. `(organization_id, business_unit_id, job_id, application_id)` is a composite foreign key to `applications`. Never cascades a delete. |
| `channel` | text | `whatsapp`, `sms`, or `email`. |
| `account_id` | uuid, nullable | The channel account; null for `email`. |
| `recipient_address` | text, nullable | E.164 for `whatsapp` and `sms`, the email address for `email`. A snapshot of the candidate's contact at the start: every send of the session uses it, and a later edit of the candidate's contact never changes it (P11). Candidate PII; null after erasure. |
| `address_hash` | bytea (32), nullable | Keyed hash of the normalized address (A6). Null after erasure: a hash of a phone number can be reversed by whoever holds the key by trying every number, so it never stays next to an erased candidate's ID (only `messaging_suppressions`, which has no candidate ID, keeps one, P6). |
| `locale` | text | `en-US` or `pt-BR`: the candidate's locale at the start. |
| `status` | text | `initiated`, `awaiting_consent`, `in_question_loop`, `completed`, `opted_out`, or `expired` (§6). |
| `end_reason` | text, nullable | Set exactly when `status` is `expired`: `no_reply`, `cancelled`, `delivery_failed`, or `candidate_erased`. |
| `ai_review` | text | `pending`, `granted`, or `declined`: the candidate's choice for this session (§6.2). |
| `questions_snapshot` | jsonb | The question set at the start; later edits never change a session. |
| `notice_snapshot` | jsonb | The notices the candidate is shown (privacy, `ai_scoring`, `interview_recording`): `{ pack, version, sha256, locale }` each, at the start. |
| `turn` | integer | Starts at 0; one more for every prompt the session sends (the consent prompt, each question, each follow-up). Fences the turn job (§7.9). |
| `current_question_index` | smallint, nullable | The question being answered; null before the loop and after it. |
| `follow_up_pending` | boolean | True while the current question's follow-up waits for its answer. |
| `resume_pending` | boolean | True from the moment a `resume` template is claimed for sending (§7.7) until the candidate's next inbound message, which is a `resume_reply` (§6.1). |
| `contact_permission` | jsonb, nullable | For `whatsapp` and `sms`: `{ basis: "staff_attestation", attested_by: { kind, id }, attested_at, text: { pack, version, sha256, locale } }`, the permission to message the candidate on that number (§7.5, P9). Null for `email`. |
| `last_inbound_at`, `last_outbound_at` | timestamptz, nullable | Drive the 24-hour window (§7.7). |
| `opening_sent_at` | timestamptz, nullable | When the opening's successful send was written; a choice must come after it (§6.1). |
| `reply_due_at` | timestamptz, nullable | When an open session with no reply expires (§7.9). |
| `started_by` | jsonb | The principal, `{ kind, id }`. |
| `started_at`, `ended_at` | timestamptz | `ended_at` is null while the session is open. |

An **open** session has status `initiated`, `awaiting_consent`, or `in_question_loop`. Two partial unique indexes: one open session per application, and one open session per (`account_id`, `address_hash`) for `whatsapp` and `sms`, so an inbound message from a number reaches exactly one session.

### 5.4 `messaging_messages` (CE, S1b; audio S3)

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. Also the idempotency key of an outbound send where the provider takes one. |
| `organization_id`, `business_unit_id`, `session_id`, `candidate_id` | uuid | Foreign keys; row-level security. |
| `channel` | text | The session's channel, copied; never null. |
| `direction` | text | `inbound` or `outbound`. |
| `role` | text | Outbound: `opening`, `question`, `follow_up`, `resume`, `closing`, `opt_out_ack`, `consent_ack`. Inbound: `choice`, `answer`, `follow_up_answer`, `resume_reply` (the first message after a `resume`, §6.1), `opt_out`, `ignored` (a message of an open session that the state machine does not use: an image, a reaction, or a reply after the two re-prompts). A message for no open session is not stored (§7.6). |
| `turn` | integer | The session turn it belongs to. |
| `question_id` | uuid, nullable | For a `question`, `follow_up`, `answer`, or `follow_up_answer`. |
| `content_kind` | text | `text`, `audio`, or `template`. |
| `body` | text, nullable | The text sent or received. Candidate PII for inbound rows; null after erasure. |
| `template` | jsonb, nullable | For `template`: `{ name, language, parameters }`. |
| `provider_message_hash` | bytea (32), nullable | Keyed hash (A6) of the provider's message ID: `wa_message_id`, the Twilio message SID, or the email `Message-ID`. The raw ID is never stored, because a WhatsApp message ID encodes the sender's phone number. A unique index on (`organization_id`, `channel`, `direction`, `provider_message_hash`) where `provider_message_hash` is not null: the deduplication key (§7.6), also used to match delivery receipts. Every column of the key is non-null in the rows it covers, so an email row is deduplicated like a WhatsApp row. Null after erasure. |
| `media_object_key` | text, nullable | The audio's object key, committed **before** the upload (§7.10), so the object is always named by a row. |
| `media_upload_state` | text, nullable | Set exactly when `media_object_key` is set: `pending` from the key's commit until the transaction after the upload confirms it, then `confirmed` (§7.10). A `pending` key is the durable upload intent: erasure and the stop transition never clear it, and the reconcile step of §7.10 deletes its object. |
| `media_upload_start_by` | timestamptz, nullable | Set with a `pending` key: the database clock at the intent's commit plus `SCREENING_UPLOAD_START_SECONDS`. No upload request starts after it (§7.10). |
| `media_sha256`, `media_bytes`, `media_seconds` | | The audio's digest, size, and duration. |
| `transcript` | text, nullable | The transcript of an audio answer. Candidate PII and AI-derived; null after erasure. |
| `transcript_status` | text, nullable | For inbound audio: `pending`, `done`, `skipped_no_consent`, `too_long`, `failed`. |
| `delivery_status` | text, nullable | Outbound: `pending`, `sending`, `sent`, `delivered`, `read`, `failed`, `skipped`. |
| `claimed_until`, `claim_token`, `attempts` | | The delivery claim of ADR 0008 §2 (§7.8). |
| `outcome_code` | text, nullable | Why an outbound message was skipped or failed: `send_failed`, `window_closed`, `session_ended`, `candidate_erased`, `suppressed`. Never a provider's error text. |
| `received_at` | timestamptz, nullable | Inbound: the provider's timestamp. |
| `created_at`, `updated_at` | timestamptz | |

### 5.5 `screening_answer_scores` (CE, S3)

One row per (session, question) once the question's answer is scored.

| Column | Type | Rules |
| :--- | :--- | :--- |
| `id` | uuid | Primary key. |
| `organization_id`, `business_unit_id`, `session_id`, `candidate_id` | uuid | Foreign keys; row-level security. |
| `question_id` | uuid | Unique per session. |
| `status` | text | `scored`, `not_scored`. |
| `reason` | text, nullable | With `not_scored`: `ai_declined`, `no_consent`, `ai_not_configured`, `capability_unsupported`, `no_answer`, `evaluation_failed`. |
| `score` | smallint, nullable | 0 to 100: the share of the question's criteria met, rounded half up. Set exactly when `scored`. |
| `criteria_results` | jsonb, nullable | `[ { criterion_id, met, unverified, evidence: [ { message_id, start, end } ] } ]`: one entry per snapshot criterion; `met` is true only with at least one evidence entry, and `unverified` marks a criterion the model called met without a quote found in the answer (§7.11); `start` and `end` are character offsets into that message's `body` or `transcript` (§7.11). |
| `vague` | boolean, nullable | Whether the first evaluation found the answer vague. |
| `ai_audit_log_id` | uuid, nullable | The `ai_scoring_audit_logs` row of the evaluation. |
| `scored_at` | timestamptz | |

### 5.6 `messaging_suppressions` (CE, S1b)

The opt-out list. One row per (organization, channel kind, `address_hash`). It holds no address, no candidate ID, and no message, so erasure keeps it: forgetting a `STOP` on erasure would let a later import message the person again (P6).

| Column | Type | Rules |
| :--- | :--- | :--- |
| `organization_id` | uuid | Row-level security. |
| `channel` | text | `whatsapp`, `sms`, or `email`. |
| `address_hash` | bytea (32) | As in §5.3. |
| `source` | text | `keyword` (the candidate wrote a stop keyword), `page` (the candidate's answer page), `provider` (the provider reported an opt-out, for example Twilio error 21610). |
| `created_at` | timestamptz | |

### 5.7 Consent ledger amendment (CE, S1b)

`privacy_consents.source` (consent and privacy spec §5.3) gains the value `screening`: a grant the candidate made in a screening session (§6.2). Its `evidence_message_id` is the Talvoro-generated `id` of the inbound `messaging_messages` row that made the choice, never a provider's ID (a WhatsApp message ID encodes the phone number, and the ledger keeps its rows after erasure). That row names its session, so the grant is attributable to the session, its snapshotted address, and the staff member who attested the permission to contact (P11).

**A ledger row comes only from an authenticated source.** The evidence of a `screening` grant is one of two kinds of row: a `1` received in the chat on a channel whose sender is authenticated (WhatsApp, where Meta authenticates the number) and bound to the session's opening (§6.2), or the inbound `choice` row that the page's choice creates, made with the token that only the session's own message carried (§7.13), on the email and SMS channels. An SMS reply never writes a ledger row: a provider-signed webhook proves that the provider sent it, not who wrote the text, and some routes let a sender claim any number. On SMS, the AI choice is made on the session's page, which the opening SMS links to (§6.2). An SMS answer is kept and scored like any answer, but it is labelled `sender_unverified` wherever it is shown (§7.12).

The ledger on `main` holds `evidence_message_id` to the shape of an email `Message-ID` (a `CHECK` that requires an `@`, migration `20261206000000_consent_ledger_and_audit_trail.sql`), which a row ID does not match. S1b's migration therefore makes two changes to the ledger, and only these two: it adds `screening` to the `source` check, and it replaces the `evidence_message_id` check with a source-specific one: rows with `source = 'portal'` keep the `Message-ID` format, and rows with `source = 'screening'` require a UUID. Existing rows are all `portal` and satisfy the new check unchanged. The notice identity is the session's `notice_snapshot`. Staff still cannot write the ledger.

## 6. The session

### 6.1 States

| From | Event | To | Effects |
| :--- | :--- | :--- | :--- |
| — | Staff start (§7.5) | `initiated` | The session row, the `opening` message `pending`, the delivery job enqueued in the same transaction, `turn = 1`. |
| `initiated` | The opening is sent | `awaiting_consent` | `reply_due_at` set (§7.9); `opening_sent_at` recorded (the database clock of the send's result write). |
| `initiated` | Any inbound message other than a stop keyword | `initiated` | Stored as `ignored`. No choice, answer, or re-prompt. |
| `initiated` | The opening fails for good | `expired` (`delivery_failed`) | |
| `awaiting_consent` | The candidate replies `1` or `2` (§6.2), in a message whose provider timestamp `received_at` is later than `opening_sent_at` and, on WhatsApp, that is bound to an `opening` message of the session (§6.2), or makes the page's choice (§7.13; email and SMS) | `in_question_loop` | `consent_ack`, then the first `question`; `current_question_index = 0`. On SMS, a reply in the chat sets `ai_review = declined` whatever the digit, and writes no ledger row (§6.2). |
| `awaiting_consent` or `in_question_loop` | Any inbound message other than a stop keyword whose provider timestamp `received_at` is earlier than `opening_sent_at`, a choice or not | unchanged | Stored as `ignored`: it was written before this session's opening (the candidate had not seen the notices, or it is a late or replayed delivery from an earlier session on the same number). Never a choice, an answer, a `resume_reply`, or a re-prompt, and no ledger row. |
| `awaiting_consent` | Any other reply, including a word such as `yes`, and on WhatsApp a `1` or `2` not bound to an `opening` (stored `ignored`) | `awaiting_consent` | No ledger row. The prompt is sent again, at most twice per session; after that, other replies are `ignored`. |
| `in_question_loop` | The answer to the current question is handled (§7.9) | `in_question_loop` | A `follow_up` (at most one per question, §7.11), or the next `question`. |
| `in_question_loop` | The last question is handled | `completed` | `closing`. |
| `awaiting_consent` or `in_question_loop`, with `resume_pending` | The candidate's first message after the `resume` (§7.7), unless it is a stop keyword | unchanged | Stored as `resume_reply`; `resume_pending = false`; the turn job sends the current prompt again (the choice prompt, the question, or the follow-up). A `resume_reply` is never an answer, a choice, or a re-prompt, whatever it says, even `1`. |
| any open | A stop keyword, the page's stop action, or a provider opt-out | `opted_out` | A `messaging_suppressions` row; `opt_out_ack` on WhatsApp and email (the SMS provider sends its own). Pending outbound messages of every other role `skipped` (`session_ended`). Every `confirmed` audio of the session is deleted through `object_deletions` and its key set to null; a `pending` upload intent is left to the reconcile step (§7.10). |
| any open | `reply_due_at` passes with no reply | `expired` (`no_reply`) | |
| any open | Staff cancel | `expired` (`cancelled`) | Pending outbound messages `skipped`. |
| any open | An outbound prompt fails for good | `expired` (`delivery_failed`) | |
| any open | The candidate is erased | `expired` (`candidate_erased`) | §7.14. |

Terminal statuses never change. Every transition runs under the candidate, application, and session locks (§4), and writes `audit_logs` `screening.status_changed` with the session ID, the two statuses, and the `end_reason`, never a message.

**Properties** (the S1b proptest): for every sequence of up to 100 events (inbound text in any language, choices, stop keywords, duplicate and reordered deliveries, delivery results, expiry ticks, cancels), the session's status follows the table; a terminal status never changes; at most one `follow_up` is sent per question; questions are sent in order and each at most once outside a `resume`; after a transition to a terminal status, no outbound message of any role is newly claimed except the `closing` of a `completed` session and the `opt_out_ack` of an `opted_out` one, and at most the sends already claimed before the transition committed reach the provider; a message whose `received_at` is earlier than `opening_sent_at` is never a choice, an answer, or a `resume_reply`; the session never has two open prompts; a message that is not exactly `1` or `2` never writes a ledger row; on WhatsApp, a `1` or `2` that is not bound to an `opening` message of the session never writes a ledger row; a chat message on a channel without `sender_authenticated` (SMS) never writes a ledger row; and the first message after a `resume` is never stored as an answer, a choice, or a re-prompt, and is followed by the current prompt (the events include window closures that turn a prompt into a `resume`).

### 6.2 The choice: taking part, and AI review

The opening message names the organization (the unit's display name) and the job title, links to the session's page (§7.13), which shows the privacy notice and the `ai_scoring` and `interview_recording` notices of the session's `notice_snapshot` in the candidate's locale, and asks for one reply. The opening text itself says, in one sentence, what each digit means: `1` lets AI transcribe and score the answers, and `2` keeps the screening to people only. A second sentence says what `1` grants beyond this screening: the `ai_scoring` and `interview_recording` consents, which let the organization use AI to evaluate the candidate's data and transcribe their interviews until the candidate withdraws them in the privacy portal (consent and privacy spec §6.1), and that the page link shows how. On WhatsApp the opening is a template (§7.7), so that sentence is part of the template body registered with Meta.

Only the digits `1` and `2` carry a choice. A grant must come from an unambiguous reply, and a word such as "yes" could answer "do you want to take part?" as well as "may AI score you?": every other reply gets the re-prompt of §6.1 and writes no ledger row.

On WhatsApp, the reply in the chat is the choice, **only when it answers the opening**. The business number also sends the questions, the acknowledgements, and other sessions' messages, so a `1` written in answer to another message, or to a template that does not carry the sentences above, must not grant anything. A WhatsApp message is a choice only when it is bound to an `opening` message of the session:

- a quick-reply **button** of the opening template, whose payload is the session's opaque choice token: `base64url(HMAC-SHA256(SCREENING_PAGE_TOKEN_KEY, "screening-choice" ‖ session_id ‖ digit))`, computed by the delivery job at send time like the page token (§7.13), never stored (the stored `template.parameters` keep the placeholder), and verified by recomputing it in constant time; or
- a text `1` or `2` whose `context` message ID (the message it replies to in the chat) has the keyed hash stored as `provider_message_hash` of an `opening` message of the session.

On WhatsApp, every prompt of the choice is the opening template, with role `opening`: the first one, each re-prompt of §6.1, and the prompt sent again after a `resume`. Any other `1` or `2` (no `context`, a `context` that names another message of the account, or a payload that does not verify) is stored `ignored`, writes no ledger row, and gets the re-prompt of §6.1 within its limit.


- **`1`: take part, with AI review.** For each of `ai_scoring` and `interview_recording` that is not already active, a `granted` ledger row with `source = 'screening'` (§5.7). `ai_review = granted`. The grant is the ledger's ordinary grant, with its ordinary scope and duration, because the consent guard of every AI feature reads the ledger and this epic adds no purpose; the opening says so (above, P10).
- **`2`: take part, with human review only.** No ledger row. `ai_review = declined`. The session runs the same questions; no answer is transcribed or scored, and no follow-up is asked, because deciding that an answer is vague is an AI evaluation. The staff panel says that the candidate chose human review, and a person listens and reads. The choice is never shown as a negative signal (P2).
- **A stop keyword**: `opted_out`.

**On SMS and email, the AI choice is made on the page.** An SMS reply cannot prove who wrote it (§5.7), so on SMS a `1` or `2` in the chat means taking part with human review only (`ai_review = declined`, no ledger row). The SMS opening (its own message file, §6.3) says so in one sentence each: reply `1` to take part with a person reviewing the answers, or open the link to choose AI review, which grants the two consents until withdrawn. The session's page (§7.13) offers the two choices while the session is `awaiting_consent`: its `ai_review` choice writes the grants of `1` above, and its `human_review` choice is `2`. Once the session is in the loop, the choice is made. No consent purpose is added. On the email channel the choice is made on the page as well.

Choosing `2` does not withdraw a consent the candidate granted elsewhere (the portal is the place to withdraw); it only keeps this session free of AI. A consent withdrawn in the portal during the session takes effect at the next guard check (§7.10, §7.11): the answer is stored and marked `no_consent`, and the session continues.

### 6.3 Candidate-facing text

Every system message (the opening, the SMS opening (`opening_sms`, which says that the AI choice is made on the page, §6.2), the prompt, the acknowledgements, the default follow-up, the closing, the `resume` text) is a template in the Country Pack's message files, `crates/ats-core/src/country_packs/<pack>/messaging/<message>.<locale>.txt`, in `en-US` and `pt-BR`, with the placeholders `{organization_name}`, `{job_title}`, `{question_count}`, and `{link}` only. Choices and stop keywords are listed per pack and locale in the same directory:

- **Choices:** only the digits `1` and `2`, the same in every locale. A reply is a choice when, trimmed of white space, it is exactly one of them (§6.2), and on WhatsApp when it is also bound to the opening (§6.2). There is no list of choice words.
- **Stop keywords:** listed per pack and locale in `messaging/stop_keywords.<locale>.txt`, one keyword per line. The `en-US` list is `STOP`, `STOPALL`, `UNSUBSCRIBE`, `CANCEL`, `END`, `QUIT`; the `pt-BR` list holds the Portuguese equivalents, including accented words, and its content is reviewed with the pack's other `pt-BR` texts. A reply matches when, trimmed, case-folded, and accent-folded, it equals one of the keywords. Keywords are matched in every state, in both locales' lists whatever the session's locale.
- **WhatsApp templates** (§7.7) must carry the same text; `docs/deployment/messaging.md` lists the exact template bodies to register with Meta per locale.

Questions and follow-ups are staff text in the job's language, sent as written.

## 7. Contracts

### 7.1 Permissions (amends the multi-tenant spec §6.2)

| Permission | Scope | Granted to |
| :--- | :--- | :--- |
| `messaging.manage` | org | **new:** owner, admin; users only, never a key (it handles provider secrets, like `llm_credentials.manage`). |
| `screening.read` | unit | **new:** owner, admin, recruiter, hiring_manager. Reads sessions, messages, transcripts, audio, and scores. Never `client_reviewer`: audio and free answers cannot be masked (§8). |
| `jobs.manage` | unit | unchanged grants. Now also edits a job's screening questions. |
| `applications.manage` | unit | unchanged grants (pipeline spec §7.1). Now also starts and cancels a screening, together with `candidates.pii.read` (a screening sends to the candidate's address). |

S1a adds both permissions; the role matrix in `ats-core`, the multi-tenant spec's §6.2 table, `GET /v1/roles`, and its snapshot change in S1a. An organization-wide `admin` key gets `screening.read`, never `messaging.manage`.

### 7.2 The `MessagingChannel` trait and routing (CE, S1a; routing S1b)

`ats_core::messaging::MessagingChannel` is the only path from a session to a provider. Its shape is decided by A1; the product contract is:

- **`send(account, message) -> SendResult`**: one message (text or template) to one address; returns the provider's message ID, or a typed failure (`Retryable`, `Permanent { code }`, `OptedOut`). No retries inside: the delivery job retries (§7.8).
- **`fetch_media(account, media_ref) -> AudioMedia`**: the bytes, media type, and size of an inbound audio (WhatsApp only in this epic).
- **`capabilities()`**: `{ audio_inbound, service_window: Option<Duration>, templates, sender_authenticated }`; WhatsApp: audio, a 24-hour window, templates, and an authenticated sender (Meta authenticates the number a message comes from); SMS and email: none of these (some SMS routes let a sender claim any number). Only a chat reply on a channel with `sender_authenticated` can be the evidence of a consent grant (§5.7).
- **Webhook verification and parsing** are per adapter (§7.6, §7.12) and end in the one `ats-core` function `messaging::inbound::receive` that every channel calls (§7.6). The `InboundEvent` carries, besides the sender, the text or media, and the provider timestamp, the keyed hash of the message it replies to (WhatsApp `context`) and a button payload, both optional, so `receive` can bind a choice to the opening (§6.2).
- **`FakeChannel`** (deterministic, in `ats-core`'s testing module): records every send, answers by rule (fail the next N sends, report an opt-out), and serves media from fixtures.

**Routing.** `CountryPack::screening_channels(country) -> &'static [ChannelKind]`, in each pack's directory (REL-06): `br`, `eu`, and `generic`: `[whatsapp, email]`; `us`: `[sms, email]`. The country is the job's `location_country_code`. Starting a session takes the first kind in the list for which (1) the organization has an `active` account (always true for `email` when an `EmailSender` is configured), (2) the candidate has the address (`phone` for `whatsapp` and `sms`, `email` for `email`), (3) the address is not suppressed for that kind, and (4) for `whatsapp` and `sms`, the address has no open session of another application on that account (§5.3). The request may name a `channel` instead; it must be in the pack's list and pass the same four checks. Otherwise `409 messaging-channel-unavailable` with the reason per kind.

**No cross-unit signal.** The reason for check (4) is `address_busy` only for a caller whose scope is the whole organization. A unit-scoped caller gets the generic `unavailable` for check (4), whether the other session is in its own unit or in another, and the bodies of `GET …/screening/channels` and of the start's `409` are otherwise the same for every unit. Routing stays unique (§5.3): that the channel cannot be used now is the one fact a unit-scoped caller learns, and nothing in either answer says which unit, job, application, or session holds the number.

**The one residual bit.** Under unique routing one bit stays observable to a unit-scoped caller: some open session is active on this number in the organization. Nothing else is: no unit, job, session, or candidate is named, and a change in another unit that does not involve this number changes nothing either answer says. The bit stays because a reply must map to exactly one session (§5.3, P8), so a second session on the same account and number cannot start. A stricter rule (for example a number per unit) is a Board decision, not this epic's (§12).

### 7.3 Channel accounts (CE, S1a; adapter checks S2 and S4)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET /v1/messaging/accounts` | `messaging.manage` | — | `200 { items }` | |
| `POST /v1/messaging/accounts` | `messaging.manage` | `{ kind, display_name, sender_id, provider_account_id, access_secret, webhook_secret?, templates? }` | `201` account with `verify_token` (WhatsApp, shown once) and `webhook_url` | `409 conflict` (an active account of that kind exists), `422`, `503 encryption-not-configured` |
| `PATCH /v1/messaging/accounts/{account_id}` | `messaging.manage` | any field of `POST` except `kind`; a secret omitted keeps the stored one | `200` | `422`, `503` |
| `POST /v1/messaging/accounts/{account_id}/disable` | `messaging.manage` | — | `200` | |

- The account response is `{ id, kind, adapter, display_name, sender_id, provider_account_id, templates, status, webhook_url, has_access_secret, has_webhook_secret, created_at, updated_at }`: secrets never come back. `webhook_url` is `PUBLIC_ORIGIN` + `/v1/webhooks/messaging/{adapter}/{account_id}`.
- **The opening template check (S2).** On `POST` and on a `PATCH` that changes `templates`, the WhatsApp adapter reads each named `opening` template from the Graph API (the business account's message templates) and compares its language, its body with the pack's opening text for that locale (placeholders aside), and its two quick-reply buttons `1` and `2`; a template that is missing, not approved, or different is refused with `422` and the pointer `/templates/opening/languages/<locale>`, and nothing is stored.
- Disabling an account expires its open sessions (`delivery_failed`) and refuses its webhooks. There is no `DELETE`: an account's ID stays in its sessions.
- `audit_logs`: `messaging.account_created`, `messaging.account_updated` (field names only), `messaging.account_disabled`.

### 7.4 Screening questions (CE, S1a)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/jobs/{job_id}/screening-questions` | `jobs.read` | — | `200` question set | `404` (none) |
| `PUT …/jobs/{job_id}/screening-questions` | `jobs.manage` | `{ questions }` | `200` question set | `409 job-state-conflict` (job `closed` or `filled`), `422` |

- **The legal guardrail runs on every question** (job requisitions spec §6.3): each question's `text`, each criterion's `text`, and the `follow_up` are checked with the rules of scope `all` and the knockout rules of the job's language and country, as a knockout question is. A criterion is checked like the question because it says what the answer is rewarded for, so a criterion that rewards a protected characteristic is refused as a question about one is. A `block` finding refuses the write with `422` and the findings (pointer `/questions/<i>/text`, `/questions/<i>/criteria/<j>/text`, or `/questions/<i>/follow_up`); `warn` findings are returned with the stored set. A screening question is a question to a candidate like a knockout question, so a question about a protected characteristic is refused here too.
- Edits change future sessions only (`questions_snapshot`).
- `audit_logs`: `screening.questions_updated` with the job ID and the number of questions.

### 7.5 Sessions (CE, S1b)

| Operation | Permission | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET …/applications/{application_id}/screening/channels` | `applications.manage` + `candidates.pii.read` | — | `200 { items: [ { channel, available, reason } ] }` in the pack's order (§7.2) | `404` |
| `POST …/applications/{application_id}/screening-sessions` | `applications.manage` + `candidates.pii.read` | `{ channel?, contact_attestation? }` | `201` session | `409 messaging-channel-unavailable`, `409 screening-session-active`, `409 screening-not-configured`, `410 candidate-anonymized`, `422 validation-failed` (no attestation for `whatsapp` or `sms`), `404` |
| `POST …/screening-sessions/{session_id}/cancel` | `applications.manage` | — | `200` session | `409 conflict` (already ended) |
| `GET …/applications/{application_id}/screening-sessions` | `screening.read` | — | `200 { items }`, newest first, summaries | `404` |
| `GET …/screening-sessions/{session_id}` | `screening.read` | — | `200 ScreeningSession` | `404` |
| `GET …/screening-sessions/{session_id}/messages/{message_id}/audio` | `screening.read` | — | `200 { url, expires_at }`: a signed URL of the audio, valid 10 minutes (shared core §5.5) | `404` (no audio, or erased) |

- **Starting** locks the candidate `FOR UPDATE` (checks `anonymized_at`), then the application `FOR SHARE`, resolves the channel (§7.2) and the address, checks the two unique rules of §5.3, and in one transaction writes the session, the `opening` message, and enqueues its delivery (A2). The session's page token (§7.13) is not generated here: the delivery job derives it at send time, and nothing stores it. A job in any status may be screened, as moves are allowed in any status (pipeline spec §7.4). A second open session for the same application gets `409 screening-session-active`; an open session of another application on the same number makes that channel unavailable (`address_busy`, §7.2), so the answer names no unit, job, or session.
- **Permission to contact (P9).** A WhatsApp template or an SMS sent by a system is an automated message, and both Meta's WhatsApp Business policy and United States law on automated texts require the person's prior permission. When the resolved channel is `whatsapp` or `sms`, the request must carry `contact_attestation: true`: the staff member attests that the candidate agreed to be contacted by messages on that number. The attestation text is a Country Pack message file (`messaging/contact_attestation.<locale>.txt`), shown in the start dialog (S5). Without it, `422 validation-failed` with the pointer `/contact_attestation`, and nothing is written. The attestation is permission to send, never evidence of a consent grant (§5.7). The session stores `contact_permission` (§5.3) with the principal, the time, and the identity of the text shown; `screening.started` carries the same basis, the attesting principal, and the text identity. The address is snapshotted on the session at the start (`recipient_address`, `address_hash`): inbound routing (§7.6) and every send (§7.8) use the snapshot, never the candidate's current contact, so a contact that staff edit after the start neither redirects the session nor lets a reply from the new number reach it (P11). The email channel needs no attestation: an email about the candidate's own application is the channel they gave for it.
- **`ScreeningSession`** = `{ id, application_id, candidate_id, channel, status, end_reason, ai_review, locale, started_by, started_at, ended_at, overall_score, questions: [ { id, text, criteria, follow_up, score: { status, reason, score, criteria_results, vague } | null } ], timeline: [ { id, direction, role, turn, question_id, content_kind, body, template, delivery_status, outcome_code, sender_unverified, audio: { seconds, bytes } | null, transcript, transcript_status, at } ] }`, with `sender_unverified` also on each question's `score`; it is true for every inbound message of an SMS session and for every score of one (§7.12). `overall_score` is the rounded mean of the `scored` questions, null when none is scored. Every inbound `body` and `transcript` passes through `PiiMasker` (§8).
- **Hiring events are candidate activity.** Starting a session and each inbound answer set the candidate's `last_activity_at` and recompute `retention_until` (pipeline spec §4).
- `audit_logs`: `screening.started` (subject: the candidate; the session, application, channel, and for `whatsapp` and `sms` the contact permission's basis, the attesting principal, and the text identity), `screening.cancelled`, `screening.audio_accessed` (each signed URL issued, with the message ID and the principal).

### 7.6 Inbound webhooks and deduplication (CE, S1b core; S2 WhatsApp)

| Operation | Auth | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `GET /v1/webhooks/messaging/whatsapp_cloud/{account_id}` | `hub.verify_token` | `?hub.mode=subscribe&hub.verify_token&hub.challenge` | `200 text/plain` the challenge | `401 webhook-signature-invalid` |
| `POST /v1/webhooks/messaging/whatsapp_cloud/{account_id}` | `X-Hub-Signature-256` | Meta's webhook JSON, at most 1 MiB | `200` empty | `401 webhook-signature-invalid`, `413` |

- **Signature first.** The handler reads the raw body (at most 1 MiB), loads the account by the path's ID outside any tenant scope (A2), and computes `HMAC-SHA256(webhook_secret, raw body)`. The header must be `sha256=` followed by 64 hexadecimal digits; the decoded bytes are compared with the computed MAC in constant time (`ring::hmac::verify` or equivalent, never `==` on strings). Only after a match is the body parsed. A missing, malformed, or wrong header, an unknown account, and a disabled account all get the same `401` with the same body, and no row is written. The handshake compares `hub.verify_token` with the stored token in constant time.
- **Routing.** Each `entry[].changes[].value` whose `metadata.phone_number_id` differs from the account's `sender_id` is ignored. Each message is then handed to `messaging::inbound::receive(scope, account, InboundEvent)`, with the organization scope minted from the account.
- **`receive`** (one guarded transaction per message): it looks up the open session by (`account_id`, `address_hash` of the sender), matched against the session's snapshotted `address_hash` (§7.5), never against the candidate's current contact; with none, it stores nothing about the message (no PII is kept for an unknown sender), except that a stop keyword still writes a suppression row (§5.6). With a session, it locks the candidate, the application, and the session (§4), inserts the inbound message with its `provider_message_hash`, sets `last_inbound_at`, applies the state machine (§6): a stop keyword first; then a message whose provider timestamp `received_at` is earlier than the session's `opening_sent_at`, or that arrives while `opening_sent_at` is null, is stored `ignored`, a choice or not, so a late or replayed delivery from an earlier session on the same number never becomes a choice or an answer; then, when `resume_pending` is set, the message is a `resume_reply` and clears it; otherwise the message is attributed to the session's current turn and question. It then enqueues `screening.turn` for that turn through the queue trait of ADR 0008 §2, on the same transaction (A2).
- **Idempotent by `wa_message_id`.** The insert is `ON CONFLICT DO NOTHING` on the deduplication key (§5.4); a duplicate changes nothing, enqueues nothing, and is not an error. Delivery receipts (`statuses[]`) update the outbound message's `delivery_status` forward only (`sent` → `delivered` → `read`; `failed` from any non-final state), keyed by the hash of the provider's message ID; a receipt for an unknown ID is ignored.
- **Fast answers.** The handler answers `200` after its transactions commit; media download, transcription, and scoring run in the turn job (§7.9), never in the request. A database failure answers `503` so the provider retries.
- **Message kinds.** `text` and `button` replies are text (a button's payload and a message's `context` are passed to `receive` for the binding of §6.2, never stored raw: the `context` ID as its keyed hash only); `audio` (including voice notes) is audio; every other kind (image, video, document, location, reaction) is stored as `ignored` with no body, and the candidate gets nothing back.

**Properties** (the S2 proptest, A2): for every sequence of up to 50 webhook deliveries drawn from a set of messages and receipts, with each delivery repeated 1 to 3 times, reordered, and batched in arbitrary groups, the resulting rows (sessions, messages, suppressions, queued turn tasks, and outbound messages the turns would produce with the fake channel) equal those of delivering each unique message once, in the order of the first arrival of any of its copies (messages are attributed on arrival, §7.6, so distinct messages that arrive in another order may give another result, and that is not a duplicate); and a delivery with a single altered byte of body or signature is refused with no row written.

### 7.7 The 24-hour service window (CE, S1b rule and `resume`; S2 WhatsApp)

- **The rule** (`messaging::window::outbound_kind(now, last_inbound_at, capabilities) -> FreeForm | TemplateRequired`, pure): for a channel with a service window of `W` (WhatsApp, 24 hours), a message may be free-form only when `last_inbound_at` is set and `now - last_inbound_at < W`; at exactly `W` and after, and when the candidate has never written, a template is required. Channels without a window always allow free-form.
- **Where it holds.** The delivery job (§7.8) evaluates the rule with the database clock at the moment it claims the message, not when the message was written. A free-form message whose window has closed by then is not sent: it is marked `skipped` (`window_closed`), and a `resume` template (the account's `templates.resume`, with `{job_title}`) is sent instead, asking the candidate to reply to continue, and `resume_pending` is set in the same transaction. The candidate's next message reopens the window and is a `resume_reply` (§6.1): it is never taken as an answer, a choice, or a re-prompt, because the candidate has not seen the prompt it would answer. The turn job then sends the current prompt again (a `resume` does not count as a second follow-up or a repeated question).
- **The opening** is always a template (`templates.opening`), since the candidate has not written yet.
- **The adapter refuses too.** The WhatsApp adapter's `send` refuses a free-form message when its caller's window decision is `TemplateRequired` (a typed argument, so a caller cannot skip the decision).

**Properties** (the S2 proptest): over arbitrary timelines of inbound and outbound events (times drawn around the 24-hour boundary, to the microsecond, including exactly 24 hours, delivery delays, and retries), every message the WhatsApp adapter sends free-form has an inbound message strictly less than 24 hours before its send time on the injectable clock, and every other message it sends is a template; after every `resume`, the next inbound message is stored as `resume_reply`, and the next outbound message is the prompt the `resume` replaced; for SMS and email, the rule never requires a template.

### 7.8 Outbound delivery (CE, S1b)

Each outbound message is delivered by the job `messaging.deliver` (`{ organization_id, message_id }`: IDs only), with the claim, send, and fenced result write of the pipeline spec §7.5 and ADR 0008 §2: **guard and claim** (lock the candidate `FOR SHARE`, then the message `FOR UPDATE SKIP LOCKED`; skip with `session_ended`, `candidate_erased`, or `suppressed` when the session is no longer open, the candidate is erased, or the address is suppressed, with exactly two exceptions for the session's own terminal status: a `closing` of a `completed` session and an `opt_out_ack` of an `opted_out` session are delivered (the acknowledgement also past the suppression its own stop wrote); every other role of an ended session is skipped; evaluate the window, §7.7; claim with `claim_token` and `claimed_until` and count the attempt in the same statement, so a crash still uses one of the 5), **send** after the commit and never under a lock, and only when the time since the claim's commit plus the send deadline stays inside the claim (ADR 0008 §2 step 3), and **write the result** fenced on the token. At most 5 attempts per message. A message that ends `failed` and was a prompt ends the session `expired` (`delivery_failed`). A sweep like the stage-entry sweeper of ADR 0008 §2 enqueues the job again for a message left deliverable (`pending`, or `sending` with an expired claim) for more than 15 minutes with no live `messaging.deliver` task; the claim makes a duplicate a no-op.

- **Delivery guarantee.** At least once and at most 5 sends per message; two live deliveries send once. A send repeats only when a claim expires without its result written (a crash). The WhatsApp Cloud API and Twilio accept no idempotency key, so such a repeat reaches the candidate; the email channel passes the message ID as the idempotency key. `docs/deployment/messaging.md` states this.
- **Provider opt-out.** A `send` that returns `OptedOut` (for example Twilio error 21610) writes a suppression row (`provider`) and ends the session `opted_out`.
- `audit_logs`: `messaging.message_sent` after every successful send, with the session, message, role, and the outcome `sent` or `sent_after_erasure` (the result write found the message `skipped` by erasure, ADR 0008 §3), never the body or the address.

### 7.9 Turns, event-driven (CE, S1b; audio and AI S3)

- **One job per event, finished at once.** Each inbound message enqueues `screening.turn { organization_id, session_id, turn, trigger_message_id }` in its own transaction (§7.6), scheduled `SCREENING_TURN_DEBOUNCE_SECONDS` (default 10, 0 to 60) later, so a burst of messages is handled once. The job handles the turn and ends; it never waits for, sleeps until, or polls for a reply. Nothing else runs between turns.
- **Only the latest trigger works.** A job whose `trigger_message_id` is not the turn's latest counted inbound message ends at once without any slow work: the newer message's job will decide. So each inbound message causes at most one job that calls a provider.
- **Limits per turn.** At most 5 inbound messages count toward one answer (and 5 toward its follow-up answer); later ones in the same turn are stored as `ignored`, without a body or a media download. Each audio is transcribed at most once: its transcript is committed on the message row by itself, keyed by the message ID and outside the turn fence (§7.10), and a later job reuses it.
- **Last writer wins, fenced by the turn.** The job reads the turn's inbound messages, does the slow work outside any transaction (media, transcription, scoring, §7.10, §7.11), and then, in one guarded transaction under the locks of §4, commits its decision (the next prompt, `turn + 1`, the score) **only if** the session is still open, its `turn` still equals the payload's, and the turn's set of **counted** inbound messages (answers and follow-up answers; never an `ignored` message) is unchanged. An `ignored` arrival therefore does not invalidate a decision, and a cancel, stop, or expiry that commits before the decision means the job commits nothing. Otherwise it commits nothing of its decision and ends: a newer job, enqueued by the newer message, decides with every message. **Every provider call leaves an audit record:** when the job called a provider (a score, or a transcript it could not commit) and the result is discarded because the fence failed, the same transaction writes `ai.discarded_superseded` to `audit_logs`, content-free (the session, the turn, the purpose, and the AI audit `feature`; never a result, a score, or a text), as `ai.discarded_consent_changed` records a result discarded for a consent change (consent and privacy spec §7.2). So each provider call ends in exactly one of: its AI audit row with the stored result, `ai.discarded_consent_changed`, or `ai.discarded_superseded`. A job for a turn that has already advanced is a no-op. So every message that arrives before a turn's decision commits is part of that turn's answer, and no question is skipped or asked twice. A message that arrives after the decision commits belongs to the next turn: two voice notes a few seconds apart are one answer when the second arrives within the debounce or while the first's job is still at work, and the spec promises nothing more.
- **The decision**: with `ai_review = declined`, the next question (or `completed`); with `granted`, the score of §7.11 and, when the answer is vague and the question has had no follow-up, the follow-up, else the next question (or `completed`).
- **Expiry.** An open session whose `reply_due_at` has passed is expired by `screening.expire_sweep`, a scheduled job that runs every 15 minutes, scoped to one organization at a time like the retention sweeper. `reply_due_at` is set to `now + SCREENING_REPLY_DAYS` (default 7 days) at each outbound prompt. The sweep is maintenance, not a wait: no job is held open for a session.
- **Idle at the end.** When a session is `completed`, `opted_out`, or `expired`, no task of `screening.turn` or `messaging.deliver` for it is pending, running, or waiting for a retry; the E2E checks this (§9, S5).
- `docs/deployment/messaging.md` states `SCREENING_REPLY_DAYS` (1 to 30), `SCREENING_UPLOAD_START_SECONDS` (default 60), `SCREENING_UPLOAD_REQUEST_SECONDS` (default 120), and `SCREENING_UPLOAD_RECONCILE_MINUTES` (§7.10).

### 7.10 Audio, storage, and transcription (CE, S3)

- **Download.** For an inbound audio, the turn job calls `fetch_media`: the WhatsApp adapter reads the media URL from the Graph API with the account's access token, then downloads it with the same token. The media URL must use `https` and its host must be in `WHATSAPP_MEDIA_HOSTS` (default: Meta's media download host; tests set the inspector's host); redirects are not followed, so the access token reaches only the Graph base URL and those hosts. At most 16 MiB; the media type must be `audio/ogg` (any `codecs` parameter) and the bytes must pass the OGG magic-byte check of the shared core spec §5.5; the provider's `sha256`, when given, must match. A failure marks the message `failed` for transcription and leaves the answer unscored (`evaluation_failed`), and the session goes on.
- **Storage, recorded before the upload.** The audio is stored before any AI call, through `ObjectStore` under `ObjectKey::for_organization(org, "screening/{session_id}/{message_id}.ogg")`. The key is first committed on the message row (`media_object_key`, with `media_upload_state = pending` and the start deadline `media_upload_start_by`: the durable upload intent) in a short guarded transaction under the candidate lock, which refuses when the candidate is erased or the session has ended. **Start deadline:** immediately before the upload request, the worker reads the database clock and starts the request only while it is before `media_upload_start_by`; it never starts the request after it. A worker past the deadline does not upload and ends; the job's retry commits a new intent (a new deadline on the same key) when the session is still open. The request itself is bounded by `SCREENING_UPLOAD_REQUEST_SECONDS`. After the upload, a second short transaction under the candidate lock checks again: when the candidate was erased or the session `opted_out` meanwhile, it writes an `object_deletions` row for the key and sets the key to null; otherwise it sets `media_upload_state = confirmed`. Erasure and the stop transition never clear a `pending` key, so the intent survives a worker that dies between the upload and the second transaction. **Reconcile:** `screening.expire_sweep` (§7.9) also finds every `pending` intent whose session has ended or whose candidate was erased, once `media_upload_start_by` plus `SCREENING_UPLOAD_REQUEST_SECONDS` has passed and the intent is older than `SCREENING_UPLOAD_RECONCILE_MINUTES` (default 30); it never clears a key before that, so no request that started in time can land after it. In one transaction it writes an `object_deletions` row that deletes every version under the key, a second `object_deletions` row for the same key due `SCREENING_UPLOAD_RECONCILE_MINUTES` later (the further pass, which deletes every version again, for a request that a stalled process started late), and sets the key and its state to null. A turn job that loses its fence (§7.9), dies, or stalls therefore never leaves an object that no row or deletion names. Storing the answer is processing for the application itself (consent and privacy spec §6.1): it needs no consent, and a person can listen to it whatever the candidate chose. Its duration is read from the Ogg Opus headers; an audio longer than 10 minutes is stored and not transcribed (`too_long`). A transcript is committed on its message row as soon as it is made (with its AI audit row, under the consent guard's third step), independent of the turn's decision, so a superseded turn job never pays for it again.
- **Transcription through the gateway (A5).** `LlmGateway::transcribe_for_candidate(ctx, &ConsentTicket, AudioInput { bytes, media_type, seconds, language_hint })` is the only way an audio reaches a provider, under the purpose `interview_recording` and the three steps of the consent guard (consent and privacy spec §7.2): the guard and a ticket in a first transaction, the call outside any transaction, the guard again in the committing transaction, which stores the transcript and appends the AI audit row (`feature = 'screening.transcription'`, `llm_purpose = 'screening.transcription'`), or discards it and writes `ai.discarded_consent_changed`. With `ai_review = declined`, or without an active `interview_recording` consent, nothing is sent: `skipped_no_consent`, and the job writes `ai.skipped_no_consent` only in the second case.
- **Adapters.** `LlmProvider::transcribe` is a capability like embeddings: `OpenAiCompatible` posts the audio to `{base_url}/audio/transcriptions` with the model `LLM_TRANSCRIPTION_MODEL` (default `whisper-1`); `Anthropic`, `Gemini`, and `Ollama` return `Unsupported { capability: "transcription" }` without a network call; the **fake provider** returns the text carried in the fixture's `OpusTags` comment `TALVORO_FAKE_TRANSCRIPT=…` and fails with a typed error when there is none, so tests are deterministic and a real voice is never needed. The gateway counts a fixed token estimate per second of audio against the organization's budget (A5).
- **Transcripts are AI-derived** and labelled as such in the panel.

### 7.11 Rubric scoring and the follow-up (CE, S3)

- **The input is the same for every channel.** `screening::scoring::ScoringInput { question, criteria, answer: Vec<AnswerPart>, follow_up: Option<(String, Vec<AnswerPart>)> }`, where an `AnswerPart` is `{ ordinal, text }`: the typed text of a text message, the transcript of an audio, or the text submitted on the answer page, in the order received, labelled `m1`, `m2`, … in the prompt. The input carries no channel, content kind, message ID, time, or candidate identifier. Building it is one function (`screening::scoring::input_for`) that every path calls.
- **The call.** `complete_for_candidate` with the purpose `ai_scoring`, `llm_purpose = 'screening.score'`, the three steps of the consent guard, and two inputs: the question and criteria with the label `screening_rubric`, and the answer parts with the label `untrusted_candidate_data`. The structured output is `{ criteria: [ { criterion_id, met, evidence: [ { part, quote } ] } ], vague }`, at most 3 quotes per criterion, and at least one for a criterion the model marks met.
- **The server, not the model, decides.** Every snapshot criterion must appear once (else the gateway's repair attempt, then `evaluation_failed`); a quote that is not an exact substring of its part is dropped; **a criterion counts as met only with at least one verified quote**: one the model marks met with no quote left is stored as not met and flagged `unverified` (`criteria_results[].unverified = true`), so an answer that claims "all criteria are met" earns nothing it cannot show; `score = round_half_up(100 × met / total)` over the verified results. `evidence` is stored as offsets into the stored `body` or `transcript` of the part's message, so the panel can highlight it (clickable explainability).
- **The follow-up.** When the first evaluation returns `vague = true` and the question has had no follow-up, the decision is to send the question's `follow_up`, or the pack's default probe when it is null (§6.3). The model only answers `vague`; it never writes the follow-up. The answer to the follow-up triggers a second evaluation over both, whose `vague` is ignored; its result replaces the first. So a question gets at most two committed evaluations and at most one follow-up, whatever the model answers. A scoring call whose job then loses its fence is not committed, and writes `ai.discarded_superseded` (§7.9); with §7.9, the scoring calls for a question are at most the number of its counted inbound messages (at most 10), and the organization's LLM budget bounds them as any call.
- **Results are stored** in `screening_answer_scores` with the AI audit row (`feature = 'screening.score'`) in the committing transaction of §7.9. Without consent, `not_scored` with the reason of §5.5. A score is never sent to the candidate and never changes an application (P1).
- **Differential test (S3, extended in S4):** the same answer text `T` given as an audio whose fake transcript is `T`, as a WhatsApp text message `T`, as an SMS `T` (S4), and as text typed on the answer page (S4) produces byte-identical `screening_rubric` and `untrusted_candidate_data` inputs at the recording fake provider, identical structured outputs, and identical `score`, `criteria_results` (as criterion and quote text), and `vague`; a proptest over arbitrary `T` (Unicode, line breaks, 1 to 4,000 characters, split into 1 to 3 parts) holds the same equality.

### 7.12 SMS (CE, S4)

| Operation | Auth | Request | Success | Errors |
| :--- | :--- | :--- | :--- | :--- |
| `POST /v1/webhooks/messaging/twilio/{account_id}` | `X-Twilio-Signature` | `application/x-www-form-urlencoded`, at most 64 KiB | `200` empty TwiML | `401 webhook-signature-invalid`, `413` |

- **Signature.** `base64(HMAC-SHA1(auth_token, url ‖ sorted key ‖ value pairs))` per Twilio's rule, where `url` is `PUBLIC_ORIGIN` + the request path and query (never a forwarded host header); compared in constant time; the same indistinguishable `401` as §7.6.
- **Deduplication** by `MessageSid`, the same key rule and properties as §7.6; status callbacks update `delivery_status` forward only.
- **Bound to the account's number.** An inbound or status callback whose `AccountSid` is not the account's `provider_account_id`, or whose `To` (for an inbound) is not the account's `sender_id`, is ignored and stores nothing (as a WhatsApp change for another `phone_number_id`, §7.6), so a message to another number of the same Twilio account never reaches a session.
- **Text only.** An inbound with media is stored as `ignored`. Messages are sent through Twilio's Messages API (`TWILIO_BASE_URL`). Every message of this epic fits in Twilio's 1,600-character limit: a question is at most 500 characters and a follow-up 300 (§5.2), and the pack's message files are checked against the limit with their placeholders filled at their maximum lengths (test).
- **No ledger row from an SMS.** The Twilio adapter declares no `sender_authenticated` (§7.2): a `1` or `2` in the chat starts the loop with `ai_review = declined` and writes no ledger row, however the webhook is signed. The AI choice is made on the session's page, which the opening SMS links to (§6.2, §7.13).
- **SMS answers are labelled `sender_unverified`.** An answer received by SMS is stored and scored like any answer, and it is shown as `sender_unverified` in the staff panel and in the export, as is the score built from it, because the sender of an SMS cannot be proven (§5.7). A stop keyword received by SMS is honoured as before.
- The stop keywords of §6.3 are honoured by Talvoro as well as by Twilio; Talvoro sends no acknowledgement on SMS, because Twilio's Advanced Opt-Out sends one.

### 7.13 The email channel and the answer page (CE, S4)

- **The email** (shared `EmailSender`, `text/plain`, in the session's locale) carries the opening text and one link to `/screening/open#token=…`. The keyed hash of its `Message-ID` is the message's `provider_message_hash`.
- **The page token is derived, never stored.** It is `base64url(session_id ‖ HMAC-SHA256(SCREENING_PAGE_TOKEN_KEY, "screening-page" ‖ session_id))`. The delivery job computes it at the moment it builds the outbound message for the provider and puts it only in what it sends; the stored outbound `body` and `template.parameters` keep the placeholder `{link}`, never the link, so no staff response, export, log, or row carries it. The server verifies a presented token by recomputing the MAC (constant-time) and accepts it only while the session is open. A staff member who reads the timeline therefore cannot act as the candidate on the page or forge their choice. The key is a required setting when a channel is configured; rotating it ends the validity of open sessions' links, which `docs/deployment/messaging.md` states (A9). The page reads it from the URL fragment, removes it from the address bar and history at once, and sends it only in the `Authorization: Screening <token>` header, so it never reaches a log or a `Referer`.
- **Operations** (public, no `AuthContext`, the token only; `Origin` checked on unsafe methods; 60 requests per IP per minute):

| Operation | Request | Success | Errors |
| :--- | :--- | :--- | :--- |
| `GET /v1/screening/current` | — | `200 { organization_name, job_title, locale, status, channel, notices: { privacy, ai_scoring, interview_recording } (text in the session's locale), ai_review, current: { kind: "choice" \| "question" \| "follow_up", question_id, text } \| null, answered: number, total: number }` | `401 invalid-token` |
| `POST /v1/screening/current/choice` | `{ choice: "ai_review" \| "human_review" }` | `200` | `401`, `409 conflict` (not awaiting the choice) |
| `POST /v1/screening/current/answers` | `{ turn, text }` (1 to 4,000 characters) | `200` the next state | `401`, `409 conflict` (stale `turn`), `422` |
| `POST /v1/screening/current/stop` | — | `200` | `401` |

  The same page serves WhatsApp and SMS sessions. For a WhatsApp session it is read-only: it shows the notices and tells the candidate to reply in the chat; `choice` and `answers` get `409`. For an SMS session it offers the choice while the session is `awaiting_consent` (§6.2) and tells the candidate to answer the questions in the chat; `answers` gets `409`.
- **The page's choice and answers are inbound messages** of the session's channel (email; SMS for the choice only) with `content_kind = text` and no `provider_message_hash`. The page's `choice` creates one inbound `choice` row through `receive` (§7.6), with the body `1` for `ai_review` and `2` for `human_review`; its Talvoro `id` is the consent ledger's `evidence_message_id`, as on every channel (§5.7), and no email `Message-ID` reaches the ledger. Answers go through `receive` (§7.6) and the turn job (§7.9) like any channel, so the page waits for the next state with TanStack Query refetches after its own `POST`, not a stream. Typed answers are the "web text" of the differential test (§7.11).
- **No enumeration.** An unknown, ended, or malformed token gets the same `401 invalid-token`.

### 7.14 Candidate data (CE, S1b and S3)

- **Provider.** S1b registers a `CandidateDataProvider` (consent and privacy spec §7.6, ADR 0004 §7) claiming `messaging_sessions` and `messaging_messages`; S3 adds `screening_answer_scores`. `messaging_suppressions` holds no `candidate_id`.
- **Export.** A `screenings` section: per session, the job title, channel, status, times, the questions, every message with its body and transcript, the AI choice, and each score with its criteria and evidence quotes, with the `sender_unverified` label of §7.12 on an SMS session's messages and scores (an evaluation of the candidate is their personal data, as the pipeline spec's P5 states). Audio is listed by message with its duration and SHA-256; the portal export adds a signed URL of each audio, valid one hour.
- **Erasure** (the provider's `erase`, under the candidate lock): open sessions end `expired` (`candidate_erased`); every `recipient_address`, `address_hash`, `provider_message_hash`, inbound `body`, and `transcript` is set to null; outbound bodies, which may quote nothing of the candidate's but name them in a greeting, are set to null too; each audio whose key is `confirmed` is deleted through the erasure outbox (`object_deletions`, ATS-002 S7) and its key set to null; a `pending` key is kept, and its object is deleted by §7.10's second check or, when the worker died, by the reconcile step; scores keep `status`, `score`, and `vague` and lose `evidence`; `pending` and `sending` deliveries are marked `skipped` (`candidate_erased`). Sessions, messages, and scores keep their rows (funnel counts depend on them), and `messaging_suppressions` keeps its rows (P6). The AI audit payloads go as ADR 0004 already states.
- **The send window** after erasure is the one of the pipeline spec §7.5: a message claimed before erasure committed can still reach the provider; this epic promises nothing more.

### 7.15 The channel inspector (S2; SMS S4)

A local stand-in for the providers, used by the Rust integration tests and the Playwright E2E: `crates/ats-channel-inspector`, a library and a binary that is never part of a release image (A8).

- **Provider side.** The Graph API subset the WhatsApp adapter uses (send a message, read a media URL, download media, read the business account's message templates) and the Twilio Messages API subset; deterministic message IDs that, like Meta's, encode the sender's number (a counter per run plus the number, base64-encoded), so the erasure canary tests catch any place a provider ID is kept.
- **Test side (JSON):** `GET /inspector/messages` (every message the adapters sent, with its template or body); `POST /inspector/whatsapp/inbound` `{ account_id, from, text | audio_fixture | button, context? }` (`button` taps a quick-reply button of the message named by `context` with that message's payload; `context` is the provider ID of the message replied to) and `POST /inspector/sms/inbound` `{ account_id, from, text }`, which build the provider's webhook payload, sign it with the account's secret given at the inspector's start, and post it to the Talvoro webhook URL; `POST /inspector/replay/{delivery_id}` re-posts a delivery as it was (a duplicate); `POST /inspector/receipts` posts delivery receipts. Audio fixtures are committed `.ogg` files carrying `TALVORO_FAKE_TRANSCRIPT` (§7.10).

## 8. Edition split

| Requirement | Edition | Crate |
| :--- | :--- | :--- |
| Sessions, channels, webhooks, audio, transcription, scoring, every page of this epic, and the inspector | CE | `ats-core`, `ats-api`, `ats-workers`, `frontend/`, `ats-channel-inspector` (test only) |

No requirement needs the Enterprise Edition (§3, §12). `client_reviewer` (EE) holds neither `screening.read` nor `applications.manage`: it gets `403` on every screening operation, and its masker still runs over any inbound `body` and `transcript` should a later grant reach it (§7.5). The edition parity transcript gains a question set saved (S1a) and a session started over the fake channel (S1b).

## 9. Slices and acceptance criteria

Each slice is one ticket and one pull request. Order: **S1a → S1b → (S2, S3) → (S4, S5)**. S1 is split in two because one slice would carry five tables, the trait, encrypted accounts, the guarded question editor, the session state machine, delivery, turns, the consent ledger change, and erasure, far above 2,500 changed lines. S1a (accounts, questions, the trait, the permissions) needs no ATS-004 contract, so it can start before ATS-004 S1 and S2 are on `main`; S1b (sessions and the loop) carries the consent ledger change and the API contract of the sessions. S2 and S3 run in parallel after S1b; S4 (SMS and email, backend and the answer page) and S5 (the staff pages) run in parallel after them. The frontend engineer can build the settings page and the questions editor against S1a's OpenAPI contract and the screening panel against S1b's; S5's E2E needs the WhatsApp loop of S2 and the audio and scores of S3, and S5 does not wait for S4.

"Backend" below means the slice adds no page. Every slice that adds or changes an API operation regenerates `openapi/openapi.json` and `frontend/src/lib/api-types.gen.ts`, so it changes `frontend/` and passes the full gate, existing E2E suite included (§10).

| Slice | Depends on | Waits for |
| :--- | :--- | :--- |
| S1a Channel accounts, screening questions, and the channel trait (the settings contract) | ATS-001 S8a1 (the guarded `TenantTx`, ADR 0007 §1), ATS-003 S2b (the knockout rules) | the ADR for A1 |
| S1b Sessions, the state machine, and the text loop (the sessions contract) | S1a, ATS-004 S1 (`applications`), ATS-004 S2 (the transactional enqueue on a `TenantTx`, ADR 0008 §2) | the ADR for A2 to A4, A6, A7 |
| S2 WhatsApp Cloud API: adapter, webhooks, the 24-hour window, and the inspector | S1b | the ADR for A1, A2, A8 |
| S3 Audio, transcription, rubric scoring, and the follow-up | S1b | the ADR for A5 |
| S4 SMS and the email answer page | S1b, S3 (the differential test) | the ADR for A9 |
| S5 Screening panel and settings pages | S1a, S1b, S2, S3 | — |

### Files and tables shared with epics in flight

Engineers on other epics change these at the same time; each slice rebases on `main` before its gate and keeps its edits to these files additive.

| Slice | Shared with ATS-004, ATS-005, ATS-006, ATS-007, ATS-020, and ATS-002 S8, S10 |
| :--- | :--- |
| S1a | Tables: `jobs` (composite key only), `audit_logs` (new actions). Files: the role matrix and its snapshot (`crates/ats-core/src/auth/permissions.rs`; ATS-004 S1, S3), the `AuditEvent` enum (`crates/ats-core/src/privacy/audit.rs`), the `CountryPack` trait and every pack's directory (`crates/ats-core/src/country_packs/`; ATS-005 S2, ATS-006 S2), the guardrail entry points (`crates/ats-core/src/jobs/`), the cross-tenant proptest harness (`crates/ats-api/tests/isolation/`), the route coverage test (`auth_coverage.rs`), the edition parity transcript (`crates/ats-diff-oracle/`, a `CODEOWNERS` path), `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S1b | Tables: `privacy_consents` (the `source` value, a `CHECK` change; ATS-005 S2 adds `application_form`), `applications` (read and composite keys only; ATS-004 S1 creates it), `candidates` (activity update), `audit_logs` (new actions). Files: the `AuditEvent` enum, the provider list (`crates/ats-core/src/privacy/registry.rs`; ATS-004 S1, S3, ATS-005 S2, ATS-006 S1), the consent ledger writer (ATS-005 S2), every pack's `messaging/` directory, `crates/ats-workers/src/lib.rs` (ATS-004 S2, S6, ATS-005 S2, ATS-006), the cross-tenant proptest harness, the route coverage test, the edition parity transcript, `openapi/openapi.json`, `frontend/src/lib/api-types.gen.ts`, a new file in `migrations/`. |
| S2 | Files: the API router (a public webhook route), `Cargo.toml` and `Cargo.lock` (the new inspector crate in the workspace), `crates/ats-core/src/messaging/`, `docs/deployment/`, `openapi/openapi.json`, the generated types. |
| S3 | Tables: `ai_scoring_audit_logs`, `ai_audit_payloads` (rows only). Files: the LLM gateway, its adapters, and the fake provider (`crates/ats-core/src/ai/`; ATS-006 S2 adds image inputs, ATS-006 S3 `embed_for_candidate`, ATS-007), the AI flow (`crates/ats-core/src/privacy/`), `crates/ats-workers/src/lib.rs`, the provider list, `openapi/openapi.json`, the generated types, a new file in `migrations/`. |
| S4 | Files: the API router (a public webhook route and the public answer page routes), the `Origin` and rate-limit layers (`crates/ats-api/`; ATS-005 S2's public intake), the inspector crate, the frontend router (a public route outside the app shell; ATS-005 S4 adds the public career pages), the locale bundles, `openapi/openapi.json`, the generated types. |
| S5 | Files: the application drawer (ATS-004 S4, S5 in `frontend/src/routes/_app/jobs/`), the job page (`frontend/src/routes/_app/jobs/$jobId.tsx`; ATS-003 S6, S7, ATS-005, ATS-006 S5), the settings sub-navigation (`frontend/src/routes/_app/settings/`), the locale bundles `frontend/src/locales/en-US.json` and `pt-BR.json`, the Playwright fixtures (`frontend/e2e/`). |

### S1a. Channel accounts, screening questions, and the channel trait (backend; full gate)

Depends on: ATS-001 S8a1, ATS-003 S2b (§11.4). Waits for: the ADR answering A1. Provider secrets: its pull request gets the adversarial review.

1. Migration adds `messaging_channel_accounts` and `screening_question_sets` (§5.1, §5.2) with forced row-level security, the `tenant_isolation` policy, the composite foreign key to `jobs`, `CHECK` constraints on every closed set, and the partial unique index of §5.1. The schema test passes.
2. The `MessagingChannel` trait and `FakeChannel` (§7.2); `CountryPack::screening_channels` per pack with the lists of §7.2 (test per pack and for a `generic` Latin American country). Every pack's `messaging/` directory holds the message files of §6.3, `stop_keywords.<locale>.txt`, and `contact_attestation.<locale>.txt` in `en-US` and `pt-BR`; a test over every pack checks that each file exists, uses only the allowed placeholders, and that no stop keyword is `1` or `2`.
3. The account operations of §7.3: secrets encrypted and bound (a ciphertext copied to another organization's row does not decrypt), write-only, never in a response or a log (canary test); `503 encryption-not-configured` without keys; one active account per kind; a disabled account's status.
4. The question set operations of §7.4, with the guardrail: a question that asks about pregnancy, in `en-US` and in `pt-BR`, is refused with the knockout finding; **a criterion that rewards a protected characteristic** (the vector `Men preferred`, a `block` phrase of the baseline rules) is refused with the pointer `/questions/<i>/criteria/<j>/text`; a `warn` finding is returned and stored (tests).
5. `screening.read` and `messaging.manage` join the role matrix per §7.1 (snapshot, `GET /v1/roles`, the multi-tenant spec table); an interviewer gets `403` on the account operations and on the question write; an organization-wide admin key gets `403` on accounts; a `client_reviewer` (EE) gets `403` on the account operations and on the question write.
6. `audit_logs` rows of §7.3 and §7.4 with IDs only (canary over question text and secrets).
7. **Proptest, zero cross-tenant access:** the harness covers the two new tables and every new operation, with foreign organization, unit, job, and account IDs in the path and the body. The edition parity transcript gains a question set.

### S1b. Sessions, the state machine, and the text loop (backend; full gate)

Depends on: S1a, ATS-004 S1, ATS-004 S2 (§11.4). Waits for: the ADR answering A2 to A4, A6, A7, and the token derivation of A9. This slice changes the consent ledger (`privacy_consents.source`), so its pull request is Class B and gets the adversarial review.

1. Migration adds `messaging_sessions`, `messaging_messages`, and `messaging_suppressions` (§5.3, §5.4, §5.6) with forced row-level security, the `tenant_isolation` policy, the composite foreign key to `applications`, `CHECK` constraints on every closed set (the six statuses, `end_reason` set exactly when `expired`, `contact_permission` set exactly for `whatsapp` and `sms`), the partial unique indexes of §5.3, and the deduplication key of §5.4 (a test inserts the same email `Message-ID` twice and gets one row; no column holds a raw provider message ID); and the two ledger changes of §5.7: the `screening` value of `privacy_consents.source` and the source-specific `evidence_message_id` check. **Test on a database upgraded from `main`:** an existing `portal` row stays valid, a new `portal` row still needs the `Message-ID` format (a UUID is refused), and a `screening` row takes a UUID and refuses a `Message-ID`. The schema test passes.
2. Routing (§7.2) with the four checks and every `409 messaging-channel-unavailable` reason, and `GET …/screening/channels` (tests).
3. The session operations of §7.5: start with the channel resolved, the session, the opening, and its delivery job in one transaction (a test hook that fails the start after its writes leaves no session, message, or queued task); `409 screening-session-active` for a second session of the same application; **no cross-unit signal (§7.2):** for an open session of another application on the same number, an organization-wide caller gets `address_busy`, and a unit-scoped caller gets `unavailable` with a byte-identical body of the availability route and of the start route whether that application is in the caller's unit or in another; a change confined to a unit the caller cannot read (a session started, answered, or ended there for another candidate, a question set, a cancel) changes no answer of either route for the caller (tests); **permission to contact:** a start on `whatsapp` or `sms` without `contact_attestation: true` gets `422` and writes nothing, a start with it stores `contact_permission` and `screening.started` carries its basis and text identity, and an `email` start needs none; **the snapshotted address (P11):** on a `whatsapp` session, staff edit the candidate's phone after the start and before the reply; the reply from the original number reaches the session and its choice `1` writes the grant, whose evidence row names the session, whose `screening.started` row names the attesting user and the contact permission's text; the next prompt still goes to the original number; and a message from the new number reaches no session (test); `410` for an anonymized candidate; cancel; disabling an account expires its open sessions; the reads with the timeline.
4. The state machine of §6 through `messaging::inbound::receive` over `FakeChannel`: the choice with `1` and `2`, also with surrounding white space; **`yes`, `no`, `one`, `1.`, and the `pt-BR` word for yes, each get the re-prompt and never write a ledger row** (tests); re-prompts at most twice; stop keywords from both locales' lists (including an accented word of the pack's `pt-BR` list) in every open state, with the suppression row, the acknowledgement, and pending messages skipped; a later start for a suppressed address gets `409 messaging-channel-unavailable` (`suppressed`); an inbound from an unknown number stores nothing, and a stop keyword from it writes a suppression; **an inbound in `initiated`, and a `1` whose `received_at` is before `opening_sent_at`, are stored `ignored` and write no ledger row** (tests, including a `1` that arrives late from a retry); **an old delivery after erasure and restart:** a candidate on a number is erased, a new session starts on the same number, and a delivery from the earlier session, with its earlier provider timestamp, arrives in the loop: it is stored `ignored` and is neither a choice nor an answer (test). **Proptest** of §6.1, with `FakeChannel` declaring a 24-hour window so the events include window closures and `resume`s.
5. **Consent in the channel:** choice `1` writes one `granted` row per purpose that was not active, with `source = 'screening'`, the inbound message row's Talvoro ID as `evidence_message_id` (never a provider ID: the ledger's no-PII canary test runs with inspector-style IDs that encode the phone number), and the `notice_snapshot`; a purpose already active writes no row; choice `2` writes none and sets `declined`; **over `FakeChannel` declaring no `sender_authenticated`, a `1` starts the loop with `declined` and writes no ledger row** (test); **the choice is bound to the opening:** over `FakeChannel` declaring `sender_authenticated`, a `1` with no reply context, a `1` replying to a question or to another session's message of the same account, and a button payload computed for another session or another digit are each stored `ignored`, write no ledger row, and get the re-prompt; a `1` replying to the opening, or to a re-sent opening, and a verified button payload grant (tests); staff have no operation that writes the ledger (the route coverage test). The opening message files say in one sentence what `1` and `2` mean, and that `1` grants the two consents until withdrawn (P10; a test reads each pack's opening file in both locales for both digits and the portal link, and each `opening_sms` file for the digit `1`, the human review it means, and the link to the AI choice).
   **The page token is never stored or shown:** a test generates a session on each channel, delivers its opening through `FakeChannel`, and searches every row of every table of this epic, every staff response (session, timeline, export), and the captured logs for the token and the link; none contains it, and the sent message does. A token recomputed for an ended session is refused.
6. Delivery (§7.8) with `FakeChannel`: one send per message, retries with backoff, at most 5 attempts counted at the claim, a prompt that fails for good expires the session, a provider opt-out ends it `opted_out`, the fenced result write, the pre-send deadline check, the sweep that enqueues a lost delivery again, `messaging.message_sent` with `sent_after_erasure` when erasure skipped the message during its send, the debounce and the latest-trigger check (three answers in one second cause one decision; a job whose trigger is not the latest calls no provider), the limit of 5 counted messages per answer, and the reliability tests of ADR 0008 §2 adapted to messages (concurrent deliveries send once; a claim expired before the send sends nothing). **Terminal messages:** a question claimed before a `STOP` commits is sent at most once and nothing else of the session is claimed after the stop but its `opt_out_ack`, which is delivered although the address is now suppressed; the `closing` is delivered after `completed`; a `question` or `follow_up` still pending at either transition is `skipped` (tests).
7. **The window rule and `resume`** (§7.7) with `FakeChannel` declaring a 24-hour window: a prompt claimed after the window is `skipped` (`window_closed`), a `resume` goes instead, and `resume_pending` is set; the candidate's next message, even `1` in `awaiting_consent` or a full answer in the loop, is stored as `resume_reply`, is not an answer, a choice, or a re-prompt, and is followed by the current prompt (tests).
8. Turns (§7.9) with text answers and `ai_review = declined`: the questions in order, the closing, `completed`; **last writer wins**: two answers committed while a turn job runs make the first job commit nothing and the second decide with both (test with the job held between its read and its commit); **an `ignored` arrival** (an image) while the job is held does not stop its commit; **a cancel** committed while the job is held means the job commits nothing and no prompt follows; a job for an advanced turn is a no-op; the expiry sweep expires a session after `SCREENING_REPLY_DAYS` on the injectable clock and not before; after `completed`, no `screening.turn` or `messaging.deliver` task is pending, running, or retrying (SQL over the Underway tables).
9. An interviewer gets `403` on every session operation; an organization-wide admin key reads sessions; a `client_reviewer` (EE) gets `403` on every screening operation.
10. The candidate data provider of §7.14 claims the S1b tables; the export has the `screenings` section; erasure through the provider nulls the addresses, the address and provider message hashes, and the bodies, expires open sessions, skips pending deliveries, and keeps the suppression rows (tests calling `erase`). **Erasure race (test with a canary):** erasure while `receive` holds the candidate lock, and in the other order; the canary body never remains after erasure commits.
11. Starting a session and each inbound answer update the candidate's activity (test with the injectable clock); `audit_logs` rows of §6.1, §7.5, and §7.8 with IDs only (canary over bodies, addresses, and question text).
12. **Proptest, zero cross-tenant access:** the harness covers the three new tables and every new operation, with foreign organization, unit, job, application, session, message, and account IDs in the path and the body. The edition parity transcript gains a session started over the fake channel.

### S2. WhatsApp Cloud API: adapter, webhooks, the 24-hour window, and the inspector (backend; full gate)

Depends on: S1b. Waits for: the ADR answering A1, A2, and A8. Webhook authentication: its pull request gets the adversarial review.

1. The `whatsapp_cloud` adapter: `send` for text and templates against the Graph API at `WHATSAPP_GRAPH_BASE_URL` (startup refuses a version below `v21.0`); request snapshots for a text, an opening template with its parameters in `en-US` and `pt-BR`, and a `resume` template; error mapping to `Retryable`, `Permanent`, and `OptedOut` from contract fixtures; the access token never in a log line or error.
2. The webhook routes of §7.6. **Signature tests:** a valid signature is accepted; a body with one byte changed, a signature with one hex digit changed, a truncated signature, a missing `sha256=` prefix, an upper-case header value that decodes to the right bytes (accepted), a missing header, an unknown account, and a disabled account each give the same `401` body and write nothing; the body is not parsed before the check (a test with an invalid JSON body and a wrong signature gets `401`, not `400`); the comparison is constant time (a source test fails on `==` or `!=` between signature values in the webhook module); the handshake compares the verify token in constant time and returns the challenge.
3. **Proptest, webhook replay idempotency** (§7.6): duplicates, reorders, batches, and receipts; equality with delivering each unique message once in the order of its first arrival; altered bytes refused. The inspector's message IDs encode the sender's number, and no stored row contains the raw ID.
4. **Proptest, the 24-hour rule** (§7.7), plus tests at the boundary: a free-form message claimed 23 h 59 min 59.999999 s after the last inbound is sent free-form; one claimed at exactly 24 h is `skipped` (`window_closed`) and a `resume` template goes instead; the candidate's reply to it is stored as `resume_reply`, is never scored or counted as an answer, a choice, or a re-prompt, and gets the current prompt again (a case in `awaiting_consent` with the reply `1`, and one in the loop); the opening is always a template and its `en-US` and `pt-BR` template bodies in `docs/deployment/messaging.md` state what `1` and `2` mean; the adapter refuses free-form text when the decision is `TemplateRequired` (compile-time: the typed argument).
5. Message kinds: text and button replies drive the loop; **the choice bound to the opening (§6.2):** through the real webhook and the inspector, a tap on the opening template's `1` button grants, and an unrelated `1` (no `context`) and a `1` replying to another message of the account (a question, and another session's opening) are `ignored` and write no ledger row; **the template check (§7.3):** an account whose `opening` names a template that is missing, has another body, or lacks the two buttons is refused with `422` and nothing is stored (tests); an image, a document, a location, and a reaction are stored as `ignored` without a body; a `phone_number_id` of another account is ignored.
6. The channel inspector (§7.15) with its WhatsApp side: an integration test runs a whole text session through the real adapter, the real webhook route, and the inspector (opening template, choice `2`, two answers, closing) and reads the sent messages back from the inspector. The media download refuses an `http` URL, a host outside `WHATSAPP_MEDIA_HOSTS`, and a redirect, and sends the access token to none of them (tests).
7. `docs/deployment/messaging.md`: creating the Meta app, the webhook URL and verify token, the template bodies to register per locale (§6.3), the delivery guarantee (§7.8), `SCREENING_REPLY_DAYS`, `SCREENING_TURN_DEBOUNCE_SECONDS`, `SCREENING_PAGE_TOKEN_KEY` and its rotation, `WHATSAPP_GRAPH_BASE_URL`, and `WHATSAPP_MEDIA_HOSTS`.

### S3. Audio, transcription, rubric scoring, and the follow-up (backend; full gate)

Depends on: S1b. Waits for: the ADR answering A5. Changes the LLM gateway, candidate scoring, and file storage: its pull request gets the adversarial review.

1. Migration adds `screening_answer_scores` (§5.5) under forced row-level security; the provider of §7.14 claims it.
2. Audio (§7.10) over `FakeChannel` media fixtures: download limits (16 MiB, media type, magic bytes, a provider digest that does not match), the key committed before the upload and storage under the session's key before any AI call, **orphan race tests:** erasure, and a stop, while the turn job is held between the upload and its commit, and erasure between the key's commit and the upload, each end with `head` on the key `NotFound`; **crash recovery:** erasure's deletion of the key completes, the upload then lands, and the worker dies before its second transaction; the key stays `pending`, and the reconcile step of §7.10, run on the injectable clock past `SCREENING_UPLOAD_RECONCILE_MINUTES`, deletes the object (`head` `NotFound`, no version left) and clears the key; **start deadline:** a worker held between the intent's commit and its check until after `media_upload_start_by` sends no upload request (the object store's mock records none); **stalled upload:** a worker passes its check and is held before its request starts, the session ends, reconcile runs and clears the key, then the upload lands: the later deletion pass deletes it (`head` `NotFound`, no version left); a stop deletes the session's `confirmed` audio; each audio transcribed once even when three turn jobs see it; the duration from the Opus headers, `too_long` above 10 minutes; a failed download leaves the answer `evaluation_failed` and the session goes on.
3. `LlmGateway::transcribe_for_candidate` and `LlmProvider::transcribe` (A5): the OpenAI-compatible adapter's request snapshot (multipart, model, language hint), its contract fixture parsed; `Unsupported { capability: "transcription" }` from the three other adapters with no request at the mock server; the fake provider's `OpusTags` rule and its typed error; the audio never in a log or usage record; the token estimate counted against the budget (a budget too small refuses before the call).
4. The consent flow for both calls: with `ai_review = declined`, no request reaches the provider and nothing is stored but the audio; with the consent withdrawn before the call, `ai.skipped_no_consent` and `no_consent`; withdrawn during the call (test hook), the transcript or score is discarded and `ai.discarded_consent_changed` is written; each stored result has its AI audit row in the same transaction (`screening.transcription`, `screening.score`) and the chain verifies.
5. **Concurrent answers with AI review** (`ai_review = granted`, the S1b criterion 8 test with the job held between its read and its commit): two answers committed while the first job scores; the first job's fence fails, it writes `ai.discarded_superseded` and no score; the second job's score is the only one stored; one audit record per provider call (an AI audit row or an `ai.discarded_*` row), counted against the recording fake provider's requests (test).
   Scoring (§7.11) with the recording fake provider: the inputs and labels; the server's rules (a missing criterion triggers the repair attempt then `evaluation_failed`; an invented quote is dropped; **a criterion the model returns `met` with only an invented quote is stored not met and `unverified`, and the score drops** (test with an answer that says "all criteria are met"); the score's rounding at 1/3, 2/3, and 1/2); evidence offsets that point at the quoted text in the stored body or transcript.
6. **The follow-up:** a vague first answer gets the question's `follow_up`, or the pack's default probe in the session's locale when it is null; the answer to it triggers one more evaluation over both, whose `vague` is ignored; **proptest:** for arbitrary fake-provider answers (always vague, never vague, alternating) and arbitrary message timings, no question gets more than one follow-up or more than two committed evaluations, scoring calls stay within the number of counted messages, transcription calls within the number of audio messages, and no text the model wrote is ever sent to the candidate (the fake provider puts a canary in every field it returns; no outbound body contains it).
7. **Differential test** (§7.11): an audio with fake transcript `T` and a WhatsApp text `T` give byte-identical provider inputs and identical results; the proptest over arbitrary `T`.
8. The `ScreeningSession` response gains scores and `overall_score`; the audio operation issues a signed URL and writes `screening.audio_accessed`; erasure deletes the audio through the erasure outbox and clears transcripts and evidence (test: after erasure, `head` on the key is `NotFound` and the signed URL issued before no longer returns bytes).
9. An S1b session with `ai_review = granted` runs end to end with audio over `FakeChannel`: download, store, transcribe, score, follow-up, next question, `completed`, and the idle check of S1b criterion 8.
10. **Proptest, zero cross-tenant access** covers the new table and the audio operation.

### S4. SMS and the email answer page (backend and frontend; full gate)

Depends on: S1b, S3. Waits for: the ADR answering A9. Webhook authentication and a public token-authenticated page: its pull request gets the adversarial review.

1. The `twilio` adapter (§7.12): `send` against `TWILIO_BASE_URL` with request snapshots; error mapping from contract fixtures, error 21610 as `OptedOut`; the 1,600-character test of §7.12 over every pack message file.
2. The SMS webhook: **signature tests** as S2 criterion 2 (a changed parameter, a changed URL, a reordered parameter that still verifies, a forwarded host header that must not change the URL used); deduplication by `MessageSid` with the replay proptest of §7.6 over SMS deliveries; an inbound whose `To` or `AccountSid` is another number or account stores nothing and reaches no session, also with a `1` or a `STOP` (tests); **a provider-signed SMS `1` with only a claimed sender writes no ledger row** and starts the loop with `ai_review = declined`, and the page's `ai_review` choice on an SMS session in `awaiting_consent` writes the grants with its `choice` row as evidence (tests); **an SMS answer is labelled:** the session response and the export show `sender_unverified` on each inbound message of an SMS session and on its scores, and not on a WhatsApp or email session's (test); status callbacks forward only; media ignored; stop keywords with no acknowledgement sent.
3. The email channel (§7.13): the opening email in Mailpit with the link; the token's lifetime (invalid after the session ends, the same `401` for unknown, ended, and malformed tokens); the choice and answers through the page operations, including a stale `turn` (`409`); stop from the page; **the page's choice `ai_review` creates one inbound `choice` row (`content_kind = text`, no `provider_message_hash`), and the ledger's `evidence_message_id` is that row's Talvoro ID, as on every channel; the ledger row holds no `Message-ID`** (test); the per-IP limit; `Origin` on every `POST`.
4. The inspector's SMS side; an integration test runs a whole SMS session through the real adapter and webhook.
5. **Differential test extended:** an SMS text `T` and text `T` typed through the page operations give the same provider inputs and results as S3 criterion 7.
6. **The answer page** `/screening/open#token=…` (public, outside the app shell, in the candidate's locale): it takes the token from the fragment and removes it from the address bar and history at once; shows the organization, the job, and the three notices; offers the two choices and "Stop"; shows one question at a time with a text area, the follow-up when one comes, a progress count, and a final thank-you; for a WhatsApp or SMS session it shows the notices and tells the candidate to reply in the chat. Deterministic `data-testid`s (REL-07), semantic tokens only, keyboard reachable.
7. Playwright E2E (`frontend/e2e/screening-email-sms.spec.ts`): a recruiter starts a screening for a US job whose candidate has no phone; the email reaches Mailpit; the candidate opens the link, chooses human review, answers each question, and sees the thank-you; the staff timeline shows the answers; a second candidate with a phone gets an SMS through the inspector after the recruiter ticks the contact attestation, replies through it, and sends `STOP` to a third question; their session is `opted_out`, and a new start for that number is refused with the suppressed reason. In `en-US` and `pt-BR`, Light and Dark.

### S5. Screening panel and settings pages (frontend)

Depends on: S1a, S1b, S2, S3. The settings page and the questions editor (criteria 1 and 2) can be built as soon as S1a is on `main`.

1. `/settings/messaging` (`messaging.manage`, in the settings sub-navigation): the accounts with their status; add and edit a WhatsApp account (display name, phone number ID, business account ID, access token and app secret as write-only fields, template names per locale) and an SMS account; after creation, the webhook URL and the verify token shown once with a copy action; disable with confirmation; `503 encryption-not-configured` as a translated message.
2. The job page gains the screening questions editor (`jobs.manage`): add, reorder, and remove questions, criteria, and follow-ups, with the limits of §5.2; the guardrail's findings shown on the question they point at, translated, as on the job editor.
3. The application drawer (pipeline spec S4) gains a **Screening** section: "Start screening" with the channels of `GET …/screening/channels` (the first available preselected, the unavailable ones disabled with their translated reason, `address_busy` and `unavailable` included); for `whatsapp` and `sms`, the start dialog shows the pack's contact attestation text with a checkbox that must be ticked before "Start" is enabled (P9); the session status, and "Cancel". While a session is open, the panel refetches it on an interval with the header `X-Talvoro-Background: 1` (ADR 0009 §4), so an open panel never extends the staff session.
4. **The screening panel** (`screening.read`), in the drawer and on the candidate page:
   - the **timeline**: every message in order, outbound and inbound, with its role, time, and delivery status; each audio with an **audio player** (the signed URL fetched on play, never before) and its transcript under it, labelled as AI-generated;
   - the **per-question score panel**: for each question, its score (or the translated `not_scored` reason), each criterion met or not met, a translated "no supporting quote" mark on an `unverified` criterion, a translated "sender not verified (SMS)" mark on a message and a score with `sender_unverified`, and its evidence quotes; selecting a quote scrolls the timeline to the message and highlights the quoted range (clickable explainability);
   - a notice when the candidate chose human review, stating that no AI was used and that the choice says nothing about the candidate;
   - `overall_score` as information, never as a rank or a recommendation.
5. Users without `screening.read` see no panel; users without `applications.manage` and `candidates.pii.read` see no start or cancel action. Deterministic `data-testid`s (REL-07), semantic tokens only, keyboard reachable.
6. Playwright E2E (`frontend/e2e/screening-whatsapp.spec.ts`), with the channel inspector and the fake LLM and transcription provider: an admin adds a WhatsApp account; a recruiter writes three questions for an open BR job, the second with a follow-up; ticks the contact attestation and starts a screening from the drawer; the inspector shows the opening template; the candidate (through the inspector) chooses `1`, answers the first question by text, the second by a voice note fixture whose fake answer is vague, gets the follow-up, answers it by voice, answers the third by text; the drawer shows the timeline with two audio players that play, the transcripts, three scores, and a quote that highlights its message when clicked; the session is `completed`; **the Underway queue is idle**: the test reads, through the test database, that no `screening.turn` or `messaging.deliver` task is pending, running, or retrying. A duplicate delivery replayed through the inspector changes nothing on the page. In `en-US` and `pt-BR`, Light and Dark.

## 10. Verification gate

Every slice passes the repository gate (`.claude/skills/verify/SKILL.md`) on its final commit, plus `cargo deny check licenses bans sources`. Any new dependency (an HMAC-SHA1 implementation for Twilio if `ring`'s is not used, an Ogg parser) goes to the CTO before it lands. The channel inspector is a workspace crate built for tests only.

Gate mode: every slice runs the full gate. A slice without pages still changes `frontend/` through the regenerated API types.

- `proptest`: the session state machine with the `resume` reply (S1b); zero cross-tenant access (S1a, S1b, S3); webhook replay idempotency and the 24-hour template rule (S2); the follow-up limit and no model text to the candidate (S3); the differential scoring equality (S3, extended in S4); SMS replay idempotency (S4).
- Differential test: identical scoring for an audio transcript and for typed text, over WhatsApp text (S3), SMS, and the web answer page (S4).
- Integration tests: encrypted accounts and the guarded questions (S1a); the transactional start and enqueue, delivery reliability (S1b); a whole session through the real WhatsApp adapter and the inspector (S2); the consent flow around transcription and scoring (S3); a whole SMS session and the email channel with Mailpit (S4).
- Playwright E2E, each in `en-US` and `pt-BR`, Light and Dark: the email answer page and an SMS session with opt-out through the inspector (S4); the full WhatsApp Q&A loop with text, voice notes, a follow-up, scores, the audio player, and the idle Underway queue (S5).

| Slice | `FEATURE_MAP.md` row (Feature) | E2E spec or test command | Gate mode |
| :--- | :--- | :--- | :--- |
| ATS-008 S1a | Messaging channel accounts with encrypted write-only secrets, screening questions with the legal guardrail, the `MessagingChannel` trait with its test channel and the Country Pack channel lists and message files, `screening.read` and `messaging.manage` | `cargo test -p ats-core -p ats-api` (encrypted accounts, question guardrail, pack message files, role matrix, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-008 S1b | Screening sessions: `messaging_sessions` and `messaging_messages` with the six statuses, Country Pack routing, the contact attestation, the in-channel AI choice (digits only) recorded in the consent ledger, stop keywords and the suppression list, transactional starts and deliveries, the service window `resume`, event-driven turns with expiry | `cargo test -p ats-core -p ats-api -p ats-workers` (state machine proptest with `resume`, consent in the channel, delivery reliability, last-writer-wins turns, idle queue, cross-tenant proptest, parity transcript) | Full (existing E2E suite) |
| ATS-008 S2 | WhatsApp Cloud API v21+ adapter, webhooks with constant-time `X-Hub-Signature-256` verification and `wa_message_id` deduplication, the 24-hour service window with approved templates, and the channel inspector | `cargo test -p ats-core -p ats-api -p ats-channel-inspector` (webhook replay idempotency proptest, 24-hour template rule proptest, signature tests, session through the inspector) | Full (existing E2E suite) |
| ATS-008 S3 | Audio download and storage, transcription through the LLM gateway, rubric scoring with evidence quotes, at most one probing follow-up per vague answer, consent at every AI step | `cargo test -p ats-core -p ats-api -p ats-workers` (differential scoring test and proptest, follow-up limit proptest, consent flow, gateway transcription fixtures, cross-tenant proptest) | Full (existing E2E suite) |
| ATS-008 S4 | SMS adapter with signed webhooks, the email channel, and the candidate's answer page | `frontend/e2e/screening-email-sms.spec.ts`; `cargo test -p ats-core -p ats-api` (SMS signature and replay proptest, differential test over SMS and the page, email channel with Mailpit) | Full (UI) |
| ATS-008 S5 | Messaging channel settings, the screening questions editor, starting a screening, and the screening panel: transcript timeline, audio player, and per-question scores with clickable evidence | `frontend/e2e/screening-whatsapp.spec.ts` | Full (UI) |

## 11. Decisions

### 11.1 Board questions

- **Q1. The proof behind a grant made in the channel (P11).** A reply in the channel proves that its sender controls the contact on file at the start, the same level of proof as the portal's magic link (ATS-002 S3), and staff can edit that contact. **Option A (recommended, what this spec ships):** that level, with the grant made attributable to the session, its snapshotted address, and the attesting staff member. **Option B:** a step that verifies the address before the first grant (for example a code sent to the number and typed on the page); Phase 2 (§12). Raised with the CEO together with P10.

The epics pack's license scope names two Enterprise features, multi-number routing per subsidiary or RPO client and bulk hunting campaigns, that its deliverables and verification gate do not; this spec puts them in Phase 2 (§12) and the report to the CEO names them.

### 11.2 Architecture decisions for the CTO (ADR)

| ID | Decision needed | What this spec assumes | Tickets it changes |
| :--- | :--- | :--- | :--- |
| A1 | The `MessagingChannel` trait: its methods and types, where the adapters live (`ats-core::messaging::adapters`), how webhook verification and parsing are split per adapter, the typed window decision the WhatsApp `send` takes (§7.7), and the HTTP client and timeouts. | §7.2: `send`, `fetch_media`, `capabilities`; adapter-specific verification ending in `messaging::inbound::receive`; `FakeChannel` in the testing module; the media download pinned to `https` and `WHATSAPP_MEDIA_HOSTS` with no redirects (§7.10). | S1a, S2, S3, S4 |
| A2 | Webhook ingress: loading the account before any tenant scope (a `SystemTx` lookup by account ID, then a minted organization scope), the raw-body limit, the order signature → parse → `receive`, the deduplication key and its unique index, and the transactional enqueue of `screening.turn` from a webhook (the mechanism of ADR 0008 §2). | §7.6: one guarded transaction per message, `ON CONFLICT DO NOTHING` on (`organization_id`, `channel`, `direction`, `provider_message_hash`), all non-null, `401` for every authentication failure, `503` on a database failure; the enqueue through a queue trait as in ADR 0008 §2. | S1b, S2, S4 |
| A3 | Turn concurrency: how the turn job fences its decision on the turn and the set of inbound messages, the debounce and the latest-trigger check, the per-message transcript commit outside the fence, the audio upload's start deadline and request deadline against `SCREENING_UPLOAD_RECONCILE_MINUTES` and how the erasure outbox holds the further pass's due time (§7.10), the `ai.discarded_superseded` record (§7.9), and the lock order candidate → application → session → message with ADR 0008 §3. | §7.9: last writer wins; a stale job commits nothing; `resume_pending` set and cleared under the session lock. | S1b, S3 |
| A4 | Outbound delivery: reuse of the claim, send, and fenced write of ADR 0008 §2 for `messaging_messages`, the claim length against the provider deadlines, and where the 24-hour rule is evaluated. | §7.8: the same claim columns, 5 attempts counted at the claim, the pre-send deadline check, and the lost-delivery sweep; the window evaluated with the database clock at the claim, which sets `resume_pending` when it sends a `resume`. | S1b, S2 |
| A5 | Transcription through the gateway: `transcribe_for_candidate` and `LlmProvider::transcribe` as a capability, the budget estimate per second of audio, the AI audit `feature` values, and the fake provider's transcript rule. Image inputs (ATS-006 A2) are the closest precedent. | §7.10: OpenAI-compatible only, `whisper-1` by default, `Unsupported` elsewhere, `OpusTags` in fixtures. | S3 |
| A6 | The keyed hashes: the key (a new setting or one derived from an existing secret), the normalization of addresses (E.164; lower-cased email) and of provider message IDs, rotation, and why a suppression survives erasure while a session's hash does not. | §5.3, §5.4, §5.6: HMAC-SHA256 under a server key for `address_hash` and `provider_message_hash`; suppressions keep the hash after erasure (P6); sessions and messages lose theirs. | S1b |
| A7 | Expiry and the idle queue: a scheduled sweep (as this spec assumes) or one delayed task per prompt with a cancellation, and the exact SQL that proves the queue is idle for a session. | §7.9: `screening.expire_sweep` every 15 minutes, organization by organization; idle means no `screening.turn` or `messaging.deliver` task pending, running, or retrying. | S1b, S5 |
| A8 | The channel inspector: its crate, how it is kept out of release images, how a worktree and CI pick its port, and how the E2E servers start it. | §7.15: `crates/ats-channel-inspector`, a library and a test-only binary. | S2, S4, S5 |
| A9 | The answer page's token and the WhatsApp choice payload (§6.2): their derivation and key (`SCREENING_PAGE_TOKEN_KEY`) and rotation, a header-borne token (as this spec assumes) or a short session cookie like the portal's, the rate limit, and the CSRF stance. | §7.13: a token derived from the session ID by HMAC and computed only at send time, never stored; `Authorization: Screening <token>`, `Origin` checked, 60 requests per IP per minute. | S1b, S4 |

### 11.3 Made in this spec (product)

| ID | Decision |
| :--- | :--- |
| P1 | A screening score is information for a person. It never moves, hides, or rejects an application, and nothing in this epic ranks candidates by it. |
| P2 | Consent is a choice in the conversation, with human review as an equal option. A candidate who declines AI review takes the same screening and is reviewed by a person; the panel says the choice is not a signal. |
| P3 | The model decides only whether an answer is vague and which criteria it meets. It never writes text that a candidate receives: questions and follow-ups are staff text, and system messages come from the Country Pack. This closes the path from a prompt injection in an answer to a message sent in the organization's name. |
| P4 | Routing follows the job's country of employment, not the candidate's: the employer's market decides the channel the recruiter is expected to use; staff may pick another channel of the same pack's list. |
| P5 | The notices are linked from the opening message and shown on the session's page, and the in-channel reply is the grant (a layered notice, as on mobile forms). Only the digits `1` and `2` carry the choice, and the opening says what each means. Counsel should review the opening texts per pack before production use, as for the notices (consent and privacy spec P5), together with the contact attestation of P9. |
| P6 | A stop is remembered per organization, channel, and address, by a keyed hash that survives erasure, so honouring the opt-out does not depend on keeping the person's record. Re-subscribing is Phase 2. |
| P7 | Screening questions pass the same legal guardrail as knockout questions, because they are questions to a candidate in the employer's name. |
| P8 | One open session per application and per number: an inbound message must reach exactly one session. A second screening on the same number waits until the first ends; the start answers that the channel is busy (`address_busy`) to an organization-wide caller and that it is unavailable (`unavailable`) to a unit-scoped one, never which unit or job holds the number. |
| P9 | Permission to contact. A screening on WhatsApp or SMS starts only when the staff member attests, with the pack's text, that the candidate agreed to be contacted by messages on that number; the attestation is stored on the session and in `screening.started`. The attestation is permission to send, never evidence of a consent grant: an SMS reply writes no ledger row (§5.7). Email needs no attestation. Counsel should review the attestation texts per pack, as in P5. Taking the permission from a checkbox on the application form (ATS-005) instead is Phase 2. |
| P10 | Choice `1` on WhatsApp, or the page's AI choice on email and SMS (§6.2), writes the ledger's ordinary `ai_scoring` and `interview_recording` grants, with their ordinary scope (the organization's AI features on the candidate's data) and duration (until withdrawn), and the opening says so in plain words. A screening-only purpose would change the closed set of purposes of the consent and privacy spec and every pack's notices; it is not part of this epic. The two purposes are asked together because AI review of a voice answer needs both its transcript and its score. A grant comes only from an authenticated source (§5.7): on SMS, which the `us` pack prefers, a candidate who never opens the page takes part with human review only, and no answer is scored. Counsel should review this text with P5. |
| P11 | Contact is a trust model, not a proof. A reply in the channel proves control of the contact on file at the start, the level of the portal's magic link (ATS-002 S3); because staff can edit a candidate's contact, the grant is made attributable instead: the session snapshots the address at the start and routes and sends only by that snapshot, the grant's evidence row names the session, and the session's `screening.started` row names the attesting user and the contact permission's text. A verified-address step before the first grant is Phase 2 (§11.1, Q1). Unique routing leaves one bit observable to a unit-scoped caller, that some session is active on the number (§7.2); a stricter rule is a Board decision. |

### 11.4 Assumptions on unmerged contracts

| Contract | Delivered by | Used by |
| :--- | :--- | :--- |
| `applications` with the composite key `(organization_id, business_unit_id, job_id, id)`, the application drawer, and the lock order of ADR 0008 §3 in code | ATS-004 S1; the drawer in ATS-004 S4 | S1b; S5 |
| The transactional enqueue on a `TenantTx` (`enqueue_using`) and the claim, send, and fenced write of ADR 0008 §2 in code | ATS-004 S2 | S1b criteria 3, 6, 8 |
| The guarded `TenantTx` constructor and `DbError::LockTimeout` (ADR 0007 §1) | ATS-001 S8a1 | every write of S1a to S4 |
| The erasure outbox `object_deletions` and the erasure function that calls the providers | ATS-002 S7 (pull request #70) | S1b criterion 10, S3 criterion 8 |
| The knockout rules of the guardrail | ATS-003 S2b (pull request #71) | S1a criterion 4 |
| `privacy_consents.source` values added by ATS-005 (`application_form`) | ATS-005 S2, not a dependency: S1b's `CHECK` change keeps every value present on `main` when it lands | S1b criterion 1 |

Already on `main`: the pipeline spec (`docs/specs/pipeline-and-scorecards.md`) with ADR 0008 and ADR 0009 (their decisions, not their code); the consent guard, `complete_for_candidate`, the AI audit log (ATS-002 S5); `candidates` with `phone` and `locale`, `PiiMasker`, `audit_logs`, the provider registry and the candidate export (ATS-002 S2, S3, S6); the legal guardrail (ATS-003 S2); jobs with `location_country_code` (ATS-003 S1); the Country Pack registry and the notices (ATS-001 S3, ATS-002 S1); `SECRETS_ENCRYPTION_KEYS` (ATS-001 S9a); the `ObjectStore` with OGG magic bytes and signed URLs, the LLM gateway with the OpenAI-compatible adapter, `EmailSender`, Mailpit, and the Underway worker (ATS-000).

## 12. Phase 2

Beyond the epic's acceptance criteria; none of these is a slice of this epic.

- **Enterprise:** several numbers per organization, routed per business unit (subsidiaries, RPO clients), and bulk hunting campaigns (one screening started for many candidates at once).
- Starting a screening from a stage-entry automation (ATS-004), and reminders before expiry.
- Audio answers recorded in the answer page, and MMS audio on SMS.
- Re-subscribing after a stop, and a staff view of the suppression list.
- Permission to contact taken from a checkbox on the application form (ATS-005) instead of a staff attestation (P9).
- A step that verifies the candidate's address before the first grant made in the channel (§11.1, Q1, option B).
- Timestamps in transcripts, so a quote also seeks the audio player.
- Re-scoring after a provider failure, and comparing sessions across candidates of a job.
- More channels behind the trait (Telegram, RCS, other SMS providers), and per-unit message templates written by staff.
- Questions in several languages per job, chosen by the candidate's locale.
- A rule that hides from a unit-scoped caller even that a number is in use in another unit (for example one number per unit), if the Board asks for it (§7.2).

## 13. Glossary additions

Added to `GLOSSARY.md` by this spec's pull request, in a new "Messaging and screening" section.

- **Messaging channel**: a way to exchange messages with a candidate outside Talvoro: WhatsApp, SMS, or email with an answer page.
- **Channel account**: an organization's account at a messaging provider, with its sender and encrypted secrets.
- **Screening session**: one asynchronous screening of one application over one channel, from the opening message to `completed`, `opted_out`, or `expired`.
- **Screening question**: a question the hiring team wrote for a job's screening, with the criteria a good answer meets and an optional follow-up.
- **Turn**: one prompt of a screening session and the candidate's reply to it.
- **AI review choice**: the candidate's choice, in the session, that lets AI transcribe and score their answers or keeps the session to human review: the digit `1` or `2` in a WhatsApp chat, as a button of the opening or a reply to it, or the choice on the session's page (email and SMS). No other reply is a choice, and an SMS reply never grants AI review.
- **Follow-up**: the one extra prompt sent when an answer is too vague; at most one per question.
- **Answer score**: the share of a question's criteria an answer meets, with the quotes that show it.
- **Service window**: the 24 hours after a candidate's last WhatsApp message during which a business may send free-form messages; outside it, only an approved template.
- **Message template (HSM)**: a WhatsApp message whose text Meta approved in advance, the only kind a business may send outside the service window.
- **Suppression**: the record that an address opted out of a channel; nothing is sent to it again.
- **Resume reply**: the candidate's first message after a WhatsApp `resume` template; it reopens the service window and is never taken as an answer or a choice.
- **Contact attestation**: a staff member's statement, stored with the session, that the candidate agreed to be contacted by messages on the number a WhatsApp or SMS screening uses.
- **Channel inspector**: the local stand-in for the messaging providers used by tests.
