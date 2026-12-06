---
status: proposed
---

# Assessment runner credentials, deadlines, and stage progression

The [ATS-011 specification](../specs/assessments-and-disc.md) defines the assessment journeys and API behavior. This ADR resolves the implementation decisions in §11.2. The assessment runner, queue jobs, and scoring live in Community Edition and use the same OpenAPI contract in both editions.

## A1. A credential for one submission

Use a derived HMAC-SHA256 credential as in spec §7.5. Encode the submission UUID as 16 bytes and the link version and signing generation as fixed-width, big-endian integers. Authenticate all three fields in the `assessment-link` domain and encode the payload and MAC with unpadded base64url. The API and invitation worker require the same 32-byte `ASSESSMENT_LINK_KEY` and its generation. The token stays out of persisted records, queue payloads, logs, and exports.

Keep the active generation and key fingerprint in PostgreSQL. An authorized rotation transaction advances the generation monotonically and records the fingerprint of the new key. Keep retired fingerprints and reject reuse of any prior key. Store only fingerprints of the random keys. Startup fails closed on a configuration that does not match the active generation and fingerprint. Running instances also check their configured generation and fingerprint against the active record in credential transactions. Those transactions take a shared lock on the active-generation row before tenant data locks. Rotation takes the exclusive lock and touches no tenant rows, so its commit is the revocation boundary even across overlapping deployments.

Manual send, resend, a staff share, and an eligible stage-entry send record the active generation on the submission in their issuance transaction. An invitation claim requires that the submission's issued generation match the active one and fences delivery and completion by generation and link version. A queued or retried delivery from a retired generation cannot obtain a new credential. An email already handed to the provider may arrive with its old link, which is refused after rotation. After a rotation, staff can resend or share a still-open submission to issue a new credential. A share derives its credential from the committed issuance and returns it with `Cache-Control: no-store`.

The runner accepts the credential through `Authorization: Assessment`. Verify the MAC in constant time before the scoped submission lookup. Limit that lookup to the authenticated submission ID and the identifiers needed to establish tenant scope. Open a guarded tenant transaction and re-read the submission under the locks for the operation. Only the runner module constructs an `AssessmentContext` after verifying the active, issued, and authenticated generations, the current link version, candidate state, recipient binding, and status cutoff. Its read, start, save, and submit functions scope every query to the organization, business unit, and submission. The context grants access to this submission's runner operations only. Use the rate-limit counters from ADR 0003 §2 for the request IP and for the authenticated submission. Invalid, unknown, expired, or revoked credentials all get the same `401 invalid-token` response.

Test that rolling back process configuration cannot revive a retired credential, that a retired key cannot be registered under a new generation, and that both queued and already-claimed deliveries from a retired generation cannot issue a current credential or overwrite a newer delivery. Test that an authorized resend or share issues a working credential without changing the deadline of a started attempt.

Email-bound links require a matching current email digest under the candidate lock. A correction or clearing applies revocation and invitation delivery changes in the candidate update transaction, before it releases that lock. It increments the version for affected invitations and usable final links, including links whose final cutoff is still in the future. It cancels affected started attempts, clears the saved answers, and records `recipient_changed` without scoring. This persists revocation when the same address returns. Staff-shared links have a null digest and remain valid across email changes. Resend, share, cancel, and erasure retain their own revocation rules in spec §7.5.

## A2. Database time and durable finalization

The start transaction reads `clock_timestamp()` from PostgreSQL and derives the immutable deadline from that time and the snapshotted time limit. A repeat start returns the stored times. For an untimed assessment the deadline is its invitation expiry. Use the same database clock path in the API and worker, with an injectable clock in tests.

A fully received answer or submit reaches admission when its write transaction acquires the transaction-scoped admission lock for the authenticated submission and samples database time. It does this before taking any candidate, application, or submission row locks. The request keeps its admission lock through commit or rollback. The inclusive cutoff is `deadline_at + 30 seconds`. A request admitted at or before the cutoff keeps that timestamp while waiting for row locks. Once it holds those locks, it rechecks current credential and submission state before applying its write. A request admitted after the cutoff stores none of its input. If the submission is still started, the request finalizes the saved answers before returning `409 assessment-time-over`. No request changes a final row.

Start enqueues `assessments.finalize` through the transactional Underway enqueue in ADR 0008 §2, with organization and submission IDs and the cutoff as its scheduled time. The job and the recovery sweep take the same admission lock before acquiring assessment row locks for timeout finalization. The timeout path samples database time under admission and finalizes only strictly after the cutoff. A job admitted at or before the cutoff schedules another attempt for strictly after it without scoring. An admitted answer or submit therefore finishes before a timeout can score that submission. Run the recovery sweep every five minutes, one organization at a time. It expires overdue invitations and retries finalization past the cutoff, including submissions whose scheduled job was lost. Use a separate guarded transaction for each submission that the sweep finalizes. The submit, late write, scheduled job, and sweep share the same finalization operation. The transition from `started` to a final status decides ownership of scoring, audit, and progression.

Use two connections and the controlled database clock to exercise both race orders. At the exact cutoff, hold an admitted answer or submit before its row locks, start the timeout after the cutoff, then release the runner. Assert the saved answer and the score include the admitted revision and that the submission finalizes once. When the timeout wins admission after the cutoff, assert that the subsequent runner input changes neither the saved answers nor the score.

## A3. Lock order and move principal

Extend the explicit lock order in ADR 0008 §3 to **candidate → application → assessment submission → job → stage**, with the existing scorecard position unchanged. Take locks on rows of the same kind in ascending ID order. Every assessment write uses the guarded `TenantTx` of ADR 0007 §1, with explicit `READ COMMITTED` and the configured lock timeout. Read identity for lock routing before row locks, then check mutable state under them. Where applicable, acquire the signing-generation lock first and the submission admission lock second, both before the candidate lock. Operations that do not take admission, including cancellation and erasure, never wait for admission while holding row locks. They serialize with runner mutations under the existing candidate and submission row locks.

| Operation | Explicit locks in order |
| --- | --- |
| Ordinary answer save | Candidate `FOR SHARE`, submission `FOR UPDATE` |
| Staff void | Candidate `FOR UPDATE`, application `FOR SHARE`, submission `FOR UPDATE`, then affected pending stage-entry runs |
| Finalization that can progress an application | Candidate `FOR UPDATE`, application `FOR UPDATE`, submission `FOR UPDATE`, job `FOR SHARE`, target stage `FOR SHARE` |

Take the finalization lock path for a late write and for submit from the start. The autosave path does not upgrade its candidate lock after it has locked the submission. The finalizer uses the locks above to check the originating transition, job status, and target stage. S2 records the result. S3 passes `MovePrincipal::Assessment(submission_id)` to the existing move operation in the same transaction, using the caller's locks. Keep the Board-approved forward-only exception in spec §11.1. Store `{ kind: "assessment", id }` in the transition. History and event serializers use the same authorization rule for assessment and API-key principals. Readers without `assessments.read` in the unit get `{ kind: "automated", id: null }` for both.

## A4. Stage-entry worker

The `send_assessment` run finishes in its guard transaction. Reuse the assessment send operation with the stage-entry guard's current stage and transition, candidate and application checks, and current compliance rules. For an assessment send, acquire the signing-generation lock before the guard takes candidate and application locks, then lock the run. The transaction creates the submission, writes its audit record, enqueues its own invitation when applicable, and marks the run `sent`. A unique `automation_run_id` on the submission makes repeat delivery a no-op. A candidate without an email still gets a submission in the `no_email` delivery state and the run ends `sent`.

The guard can end a run with `already_sent`, `template_archived`, `compliance_blocked`, or `result_voided` in addition to the existing applicable skips. A void and the workers serialize on the candidate. The void skips pending runs, and each guard checks whether the initiating result was voided before it claims or completes a run. The invitation email job alone handles delivery, using the existing guarded claim and fenced result write.

## A5. DISC numerics

Spec §6 owns the calculation. Use integer hundredths and largest-remainder normalization with D, I, S, C as the tie order. Store bounded `smallint` values with a sum check of 10,000 for complete vectors. Compute Euclidean distance with an integer square root rounded half up. Both implementations check the same 100-row reference sheet. This records the existing S1 contract. Numerical changes go through a spec amendment.

## A6. Runner response types

Define dedicated runner response and item types in the OpenAPI contract. Project the permitted fields from the submission into those types and expose the types to the frontend generator. They have no correctness, points, knockout, passing score, progression target, or DISC-dimension fields. Before start and after finalization, omit questions and saved answers as required by spec §7.5. Keep staff and export projections separate.

Add a source check for prohibited fields in runner types and compare the serialized bytes of every runner response for otherwise identical submissions whose hidden scoring settings differ. Cover the start, resume, save, and final states. The tests exercise the same serializers used by the public routes.
