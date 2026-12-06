---
status: proposed
---

# Assessment runner credentials, deadlines, and stage progression

The [ATS-011 specification](../specs/assessments-and-disc.md) defines the assessment journeys and API behavior. This ADR resolves the implementation decisions in §11.2. The assessment runner, queue jobs, and scoring live in Community Edition and use the same OpenAPI contract in both editions.

## A1. A credential for one submission

Use the versioned, derived HMAC-SHA256 credential in spec §7.5. Encode the submission UUID as 16 bytes and the link version as a fixed-width, big-endian integer in both the payload and MAC input. Use unpadded base64url and the `assessment-link` domain. The API and delivery worker require the same 32-byte `ASSESSMENT_LINK_KEY` at startup. Rotate it together across instances. Rotation invalidates existing links, so staff issue fresh links through resend or share. The email job derives the token from the claimed version. A share derives it after commit and returns it with `Cache-Control: no-store`. The token stays out of persisted records, queue payloads, logs, and exports.

The runner accepts the credential through `Authorization: Assessment`. Verify the MAC in constant time before the database lookup. Limit that lookup to the authenticated submission ID and the identifiers needed to establish tenant scope. Open a guarded tenant transaction and re-read the submission under the locks for the operation. Only the runner module constructs an `AssessmentContext` after verifying the current link version, candidate state, recipient binding, and status cutoff. Its read, start, save, and submit functions scope every query to the organization, business unit, and submission. The context grants access to this submission's runner operations only. Use the rate-limit counters from ADR 0003 §2 for the request IP and for the authenticated submission. Invalid, unknown, expired, or revoked credentials all get the same `401 invalid-token` response.

Email-bound links require a matching current email digest under the candidate lock. A correction or clearing applies revocation and invitation delivery changes in the candidate update transaction, before it releases that lock. It increments the version for affected invitations and usable final links, including links whose final cutoff is still in the future. It cancels affected started attempts, clears the saved answers, and records `recipient_changed` without scoring. This persists revocation when the same address returns. Staff-shared links have a null digest and remain valid across email changes. Resend, share, cancel, and erasure retain their own revocation rules in spec §7.5.

## A2. Database time and durable finalization

The start transaction reads `clock_timestamp()` from PostgreSQL and derives the immutable deadline from that time and the snapshotted time limit. A repeat start returns the stored times. For answer and submit requests, capture the receive time from PostgreSQL in the write transaction before waiting on assessment locks. Use the captured time for the inclusive cutoff at `deadline_at + 30 seconds` and recheck eligibility under the locks. A request cannot change a row that another transaction has already finalized. A late request stores none of its answers and finalizes the saved answers before the API returns `409 assessment-time-over`. For an untimed assessment the deadline is its invitation expiry. Tests inject the clock for both the API and worker so deadline and race tests can control the same timeline.

Start enqueues `assessments.finalize` through the transactional Underway enqueue in ADR 0008 §2, with organization and submission IDs and the cutoff as its scheduled time. The worker checks the database clock and the current status under the finalization locks. Run the recovery sweep every five minutes, one organization at a time. It expires overdue invitations and retries finalization past the cutoff, including submissions whose scheduled job was lost. The submit, late write, scheduled job, and sweep share the same finalization operation. The transition from `started` to a final status decides ownership of scoring, audit, and progression.

## A3. Lock order and move principal

Extend the explicit lock order in ADR 0008 §3 to **candidate → application → assessment submission → job → stage**, with the existing scorecard position unchanged. Take locks on rows of the same kind in ascending ID order. Every assessment write uses the guarded `TenantTx` of ADR 0007 §1, with explicit `READ COMMITTED` and the configured lock timeout. Read identity for lock routing before the locks, then check mutable state under them.

| Operation | Explicit locks in order |
| --- | --- |
| Ordinary answer save | Candidate `FOR SHARE`, submission `FOR UPDATE` |
| Staff void | Candidate `FOR UPDATE`, application `FOR SHARE`, submission `FOR UPDATE`, then affected pending stage-entry runs |
| Finalization that can progress an application | Candidate `FOR UPDATE`, application `FOR UPDATE`, submission `FOR UPDATE`, job `FOR SHARE`, target stage `FOR SHARE` |

Take the finalization lock path for a late write and for submit from the start. The autosave path does not upgrade its candidate lock after it has locked the submission. The finalizer uses the locks above to check the originating transition, job status, and target stage. S2 records the result. S3 passes `MovePrincipal::Assessment(submission_id)` to the existing move operation in the same transaction, using the caller's locks. Keep the Board-approved forward-only exception in spec §11.1. Store `{ kind: "assessment", id }` in the transition. History and event serializers use the same authorization rule for assessment and API-key principals. Readers without `assessments.read` in the unit get `{ kind: "automated", id: null }` for both.

## A4. Stage-entry worker

The `send_assessment` run finishes in its guard transaction. Reuse the assessment send operation with the stage-entry guard's current stage and transition, candidate and application checks, and current compliance rules. Acquire any candidate and application locks required for the assessment send before locking the run. The transaction creates the submission, writes its audit record, enqueues its own invitation when applicable, and marks the run `sent`. A unique `automation_run_id` on the submission makes repeat delivery a no-op. A candidate without an email still gets a submission in the `no_email` delivery state and the run ends `sent`.

The guard can end a run with `already_sent`, `template_archived`, `compliance_blocked`, or `result_voided` in addition to the existing applicable skips. A void and the workers serialize on the candidate. The void skips pending runs, and each guard checks whether the initiating result was voided before it claims or completes a run. The invitation email job alone handles delivery, using the existing guarded claim and fenced result write.

## A5. DISC numerics

Spec §6 owns the calculation. Use integer hundredths and largest-remainder normalization with D, I, S, C as the tie order. Store bounded `smallint` values with a sum check of 10,000 for complete vectors. Compute Euclidean distance with an integer square root rounded half up. Both implementations check the same 100-row reference sheet. This records the existing S1 contract. Numerical changes go through a spec amendment.

## A6. Runner response types

Define dedicated runner response and item types in the OpenAPI contract. Project the permitted fields from the submission into those types and expose the types to the frontend generator. They have no correctness, points, knockout, passing score, progression target, or DISC-dimension fields. Before start and after finalization, omit questions and saved answers as required by spec §7.5. Keep staff and export projections separate.

Add a source check for prohibited fields in runner types and compare the serialized bytes of every runner response for otherwise identical submissions whose hidden scoring settings differ. Cover the start, resume, save, and final states. The tests exercise the same serializers used by the public routes.
