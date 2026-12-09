# ADR 0018 — Asynchronous screening over messaging channels

- **Status:** Proposed
- **Spec:** [Asynchronous Audio/Text Screening](../specs/async-messaging-screening.md), §11.2
- **Related:** [ADR 0003](0003-tenant-isolation-and-authentication.md), [ADR 0004](0004-consent-erasure-and-ai-audit.md), [ADR 0007](0007-api-key-writes-and-invitation-issuance.md), [ADR 0008](0008-pipeline-moves-queued-automations-and-blind-scorecards.md), [ADR 0010](0010-candidate-identity-keys-and-proof-of-control.md)

The screening core owns tenant scope, candidate state, suppression, and consent. Provider adapters translate transport contracts. Workers call those adapters with bounded deadlines and release database locks before network calls. Both editions use the same contracts.

## A1. Channel trait and adapters

Define the object-safe, asynchronous `MessagingChannel` in `ats_core::messaging`, using the workspace's asynchronous trait convention. It exposes `capabilities()`, `send(&ChannelAccount, &OutboundMessage, WindowDecision)`, and `fetch_media(&ChannelAccount, &MediaRef)`. The send result carries an opaque provider ID or the typed outcomes `Retryable`, `Permanent { code }`, and `OptedOut`. Media returns bytes, normalized media type, and size, or a typed error including unsupported capability. Keep recipient, body, tokens, provider IDs and responses out of error text and debug formatting. The outbound type distinguishes free-form text and templates. The WhatsApp adapter refuses free-form delivery without a `FreeForm` decision. Email delegates to the shared `EmailSender`.

Implement provider adapters under `ats_core::messaging::adapters` and put the deterministic recording `FakeChannel` under core testing. Webhook verification and parsing are adapter entry points, separate from outbound capabilities. Verified events use the shared ingress in A2. Reuse the workspace HTTP client stack with a client per adapter, a 3-second connect timeout, and a 15-second total send deadline. Apply a 30-second total deadline to the media metadata and download together. Stream within the spec's 16 MiB limit and apply its type, magic-byte and digest checks. Use configured provider base URLs. Media downloads use HTTPS on an exact configured host with redirects disabled. Use a trusted local HTTPS endpoint for the inspector's media tests.

## A2. Webhook ingress and transactional enqueue

The Axum route caps the raw body at 1 MiB before parsing. A narrowly scoped `SystemTx` lookup by path account ID reads only that adapter's account and verification material. Verify before parsing, using the adapter's provider contract and constant-time comparison. Unknown, disabled, wrong-kind and unauthenticated accounts use the same 401 response. A database failure returns 503. Mint organization scope from the verified account. In the guarded tenant transaction, take a shared row lock on the verified account, then check that it is active and that its verification configuration revision matches the one used for verification. Rotation, disabling, and any other change to verification material or routing identity update this same row under a conflicting lock and advance its revision in the same transaction. Acquire the account lock before candidate, application, session, or message locks. Hold it through event commit, including suppression, receipt and queue writes. If rotation wins, reject the stale event with the same 401 and no writes. Test both orderings with a deterministic barrier: rotation wins after verification, and ingress holds the configuration lock until its event commits. Provider-supplied identifiers supply no tenant authority.

`messaging::inbound::receive` uses a guarded `TenantTx` per event. Match by the account and the snapshotted address hash. Lock the candidate, application, session and message in that order, and recheck the routing match under those locks. One inbound provider-message insert establishes ownership of the event using `ON CONFLICT DO NOTHING` against the partial unique index on `(organization_id, channel, direction, provider_message_hash)` for non-null provider hashes. Make state changes and queue writes conditional on a new insert. Session-bound page events may have a null provider hash and use the session and turn checks in the same transaction. Where an authenticated stop keyword has no open session, upsert the suppression without storing the message. Update receipts monotonically within the verified account. The typed core queue interface enqueues last through the existing guarded connection, using the worker's Underway adapter and the protected queue contract of ADR 0008 §2. Return success after commit.

## A3. Turn fencing and audio ownership

Schedule each counted inbound trigger with the configured debounce (10 seconds by default, 0–60). A job reads its turn, latest counted trigger and the ordered IDs of the counted inbound messages. A superseded trigger returns before provider work. After the slow work, under the candidate → application → session → message lock order, recheck that the session is open, the recipient is still verified, the turn matches, and the counted IDs match. Commit the decision and its enqueues together. Ignored events are outside the fence. Set and clear `resume_pending` under the session lock. Store `ai.discarded_superseded` for discarded provider work with only the identifiers in spec §7.9. Use the consent-change outcome when the consent guard rejects the commit.

Persist a single transcription attempt per message before dispatch under the same candidate and session guards. The claimant commits the transcript and its audit independently of the turn fence, under the fresh consent and session checks. A competing turn retries through the queue while the attempt is in flight and then reuses its result. Give the attempt a bounded deadline. Recover an expired attempt without a second provider dispatch by marking it failed for evaluation, which leaves the audio for staff review. The worker never holds a lock during the call.

Commit the upload intent and its exclusive attempt owner before I/O under the candidate → application → session → message lock order. At admission, recheck that the candidate is eligible and the session is still open, then persist that this owner may have started the write. Admit it at most once, before the database-clock `media_upload_start_by` (default 60 seconds after the intent), and bound the request to 120 seconds by default. Use one storage write per admission. Competing turns reuse a confirmed result or retry through the queue without uploading while a live attempt owns the key. A replacement may claim the same key only if the previous attempt was never admitted or storage definitively rejected the write with no possibility of a later write. An expired deadline, timeout, or worker death does not prove that. After an ambiguous result, leave the intent pending for reconciliation, mark the audio unavailable for evaluation when the attempt expires, and do not start a second write to the key.

Serialize confirmation with stop and erasure on the candidate lock and require the current attempt owner. Only a definitive completed write can confirm the key. When stop or erasure has already won, enqueue immediate and scheduled deletion under ADR 0004 §7 instead. The sweep preserves an unresolved intent until the configured reconciliation age (default 30 minutes) and the stored start-plus-request deadline have both elapsed. It then records immediate deletion and a further pass after the reconciliation interval in the same transaction that clears the intent on an ended or erased session. The further pass remains pending independently of the immediate pass. Both delete every version under the key. Use a two-worker storage test with a barrier after admission: a second turn cannot write or confirm while the owner is paused, and stop or erasure followed by owner failure leaves no object version after the deletion passes.

## A4. Outbound claim and 24-hour window

Use the claim, send and fenced result pattern from ADR 0008 §2. Claim for 45 seconds on the database clock, with the 15-second total dispatch deadline from A1. In the guarded claim transaction, apply the candidate, session, and suppression checks and the terminal exceptions in spec §7.8. Lock rows in the common order and use `SKIP LOCKED` on the message claim. Count each claim against the five-attempt limit and issue a fresh token only when work can start. Fence the result on organization, message, sending state and claim token. Write the content-free outcome for a successful dispatch even if erasure invalidated the claim.

Choose the service-window decision from database time at claim. At or after the boundary, mark free-form work skipped and enqueue the resume template in the same transaction that sets `resume_pending`. Give the dispatcher the remaining service-window time with the claim, conservatively measured from the monotonic time before the database read. Immediately before dispatch, refuse if the deadline would extend past the lease or free-form window. Leave the message recoverable so a later claim can apply the current decision. Recover deliverable messages without live jobs after 15 minutes using the scheduled sweep. Email uses the message ID for provider idempotency. Record the documented possibility of a repeated send after an ambiguous provider result.

## A5. Transcription through the gateway

Give `LlmProvider` a transcription capability and expose it to screening only as `LlmGateway::transcribe_for_candidate` under a fresh `interview_recording` consent ticket. Accept a proof-bound audio input with validated bytes, media type, duration and an optional locale-derived language hint. Following ADR 0004 §2, only a guarded read that takes the current transaction’s `ConsentProof` can establish audio provenance. Check that the tenant-scoped message and its confirmed media reference belong to that proof’s candidate and business unit. Load the bytes from that exact reference and keep the provenance and validated bytes together in a type with private fields. The caller cannot supply an independent candidate identifier or substitute bytes. Before any provider dispatch, require the input, consent ticket and call context to agree on organization, business unit and candidate, and bind the input to the ticket’s grant and purpose. Refuse mismatches before dispatch. Test same-organization and cross-organization mismatches with a recording provider and assert that it receives zero calls. Label the input as untrusted candidate data. Route through the organization's existing provider configuration and budget and rate controls. Budget transcription in equivalent input tokens at 50 per second, rounded up with a minimum of one and reserved before dispatch. Use the same estimate for accounting when the provider returns no usage. Bound the provider request to 60 seconds and the durable attempt to 120 seconds, including result handling, and check the remaining attempt time before dispatch. Audit with `feature` and `llm_purpose` set to `screening.transcription`, using identifiers and metadata from spec §7.10. Store transcript text only on the message under the fresh session and consent checks. Preserve the S3 requirement to bind every staff audio handover to the phone revision documented by its own staff identity check and reject a missing or stale revision.

The OpenAI-compatible adapter uses `LLM_TRANSCRIPTION_MODEL` (default `whisper-1`). Other adapters return a typed unsupported-capability result without a network request. The fake transcribes only the fixture's `TALVORO_FAKE_TRANSCRIPT` OpusTags comment and returns a typed fixture error if it is absent. The text and audio paths then share the same scoring input and evaluator.

## A6. Keyed routing and suppression hashes

Provision a dedicated 256-bit secret, `SCREENING_HASH_KEY`, independent of the provider, encryption, and page-token keys. Hash canonical addresses with HMAC-SHA256 over a versioned address domain, the organization UUID, channel and the canonical address. Normalize phones using the identity domain's E.164 rules and email using its case-normalized address. For message IDs, use a distinct versioned domain, organization UUID, channel, account ID, and the provider's exact case-sensitive ID bytes. Include lengths for variable-width fields. Hash a provider reply context and receipt through the same account-scoped message-ID function, so they match the outbound ID. Validate provider IDs at adapter ingress without lowercasing or trimming them. Store the full 32-byte digest only.

Erase routing and message hashes alongside the session data. Keep the candidate-independent suppression digest so erasure cannot restore permission to message a later import. Back up the hash key through secret management and keep the digest key stable across routine encryption and page-key rotation. Because suppression rows lack raw addresses, a digest-key replacement requires a versioned lookup that retains every applicable old suppression key. It is an explicit migration outside this slice. Replacing the digest key in place would lose opt-outs. If the key is lost or compromised, suspend the affected delivery until an approved recovery preserves suppression enforcement.

## A7. Scheduled expiry and the idle assertion

Schedule `screening.expire_sweep` every 15 minutes, dispatching guarded work one organization at a time. Expire sessions at the persisted reply deadline under the common lock order. The sweep also handles expired upload intents from A3 and lost delivery jobs from A4. Turn jobs end after processing their trigger. There is no per-session timer or worker waiting for the next reply.

The S5 fixture queries the test database through its verification role, with `$1` bound to the organization UUID and `$2` to the session UUID:

```sql
SELECT NOT EXISTS (
    SELECT 1
    FROM underway.task AS task
    WHERE task.state IN ('pending', 'in_progress')
      AND task.input->>'organization_id' = ($1::uuid)::text
      AND (
          (task.task_queue_name = 'screening.turn'
           AND task.input->>'session_id' = ($2::uuid)::text)
          OR
          (task.task_queue_name = 'messaging.deliver'
           AND EXISTS (
               SELECT 1
               FROM messaging_messages AS message
               WHERE message.organization_id = $1
                 AND message.session_id = $2
                 AND message.id::text = task.input->>'message_id'
           ))
      )
) AS session_queue_idle;
```

Underway represents delayed and retry-waiting work as pending. Assert terminal session state and wait for this predicate in the same fixture through its bounded verification assertion. No production staff or candidate route exposes queue rows.

## A8. Test inspector

Provide a reusable library and test executable in `crates/ats-channel-inspector`. Use the real adapters with redirected provider base URLs and synthetic credentials. Fixture-owned listeners bind loopback port zero and pass their actual addresses to the test process. The Playwright server launcher starts the inspector, reads its bound endpoints from its readiness output, and supplies them to the API and workers before startup. Use the same startup path locally and in CI. The library lets Rust tests start a fresh instance per fixture. Keep the test binary out of release build targets and images. The inspector records messages, serves deterministic media and templates, and drives the replay, window, and full-loop journeys in spec §10.

## A9. Answer-page and opening-choice tokens

Use a required `SCREENING_PAGE_TOKEN_KEY` when screening messaging is configured. Use the spec's separate HMAC domains for the page and WhatsApp quick-reply choice. Encode the session UUID as 16 bytes, the choice digit as ASCII, and the token as unpadded base64url. Validate exact decoded lengths and compare MACs in constant time. Build tokens only inside outbound dispatch and retain placeholders in storage. A button choice must also satisfy the opening, contact, enrollment and grant checks of spec §6.2 and ADR 0010. A valid MAC alone cannot grant consent.

Deliver page links with the token in the fragment. Remove the fragment when the page loads, keep the token in memory, and send it in `Authorization: Screening` only. Use no cookie, a same-origin policy for unsafe methods, and the spec's 60 requests per IP per minute. Recheck open session state and current recipient status at use under the guarded tenant scope. Rotation invalidates outstanding links and button payloads, with no grace key. Document that effect and keep credentials out of telemetry and stored message bodies.
