# ADR 0015 — Offer transitions and digital onboarding

- **Status:** Proposed
- **Spec:** [Offers and digital onboarding](../specs/offers-and-onboarding.md)
- **Related:** [ADR 0003](0003-tenant-isolation-and-authentication.md), [ADR 0004](0004-consent-erasure-and-ai-audit.md), [ADR 0005](0005-job-requisitions-approval-gate-and-job-architect.md), [ADR 0008](0008-pipeline-moves-queued-automations-and-blind-scorecards.md), [ADR 0010](0010-candidate-identity-keys-and-proof-of-control.md), [ADR 0014](0014-career-site-and-fast-apply.md)

## A1. Serialize offer transitions with opening and pipeline writes

Keep offer transitions in `ats-core`. Bind each approval to the submitted revision, the canonical snapshot digest, and the approved recipient binding. Under the offer lock, dispatch uses a conditional update that checks the current state and the complete approval set. Database checks reject dispatched or answered rows without the required approval and snapshot evidence, except where the same erasure update sets `erased_at` and scrubs that evidence. Keep the spec's partial unique indexes for live offers.

Extend the lock order in ADR 0008 §3 for these operations. Lock candidate, application, offer, checklist, job, opening, then stage, skipping rows the operation does not need. Keep the existing ascending ID order within each row kind and the existing downstream locks in ADR 0008. Candidate operations check for erasure under their first lock. Take the strongest mode the operation needs at the first acquisition, including when an inner operation reuses a lock acquired by its caller.

- Submit and send hold the application and take the job lock before they depend on the opening being available. Manual fill, cancel, unpublish, and close take the job lock and then read live offers in a separate statement without locking those offers. The job-side operation never takes an earlier lock while holding the job.
- Single and bulk moves lock their applications before checking for live offers. A move to a rejected stage fails atomically if any affected application has a live offer. Read the destination under the stage lock as ADR 0008 requires. Compare the supplied revision and source stage under the application lock. Every successful move increments the revision.
- Force each contender to acquire the shared lock first in tests for submit versus a manual opening or job change and for submit versus a move to rejected. Verify stale revisions after acceptance when the application was already hired. Use coordinated two-connection tests and the existing retryable lock-timeout response.

## A2. Commit acceptance once

Accept in one guarded `TenantTx`, with the candidate, application, and offer locked before filling the opening. Recheck the credential, expiration, offer state, approved terms digest, and disclosure version and digest inside that transaction. Reuse the upstream opening-fill and pipeline-move operations with the caller's transaction. The pipeline writer records the candidate principal and provenance, and increments the application revision exactly once even when the application was already hired. The onboarding launch, when enabled, and durable enqueue participate in the same transaction. An identical retry returns the recorded answer without filling, moving, launching, or enqueuing again.

Enqueue within the transaction and deliver after commit. Use the claim and fenced-write pattern of ADR 0008 §2. Propagate the answer provenance to stage-entry candidate messages. Test rollback after each side effect, duplicate acceptance, and both editions. Keep the signature tied to the immutable disclosure that was shown and the offer snapshot that was accepted.

## A3. Scope public credentials and distinguish contact proof from sharing

Use domain-separated offer, onboarding, and export link credentials under `OFFER_LINK_KEY`. Keep request contexts private to core and scope each to a single resource and authorized action. Recheck tenant, resource, expiration, link version, current contact and provenance under the candidate lock in the transaction that serves the request. Bind access to the authenticated credential, and use tenant and unit predicates on all resource reads and writes. Keep forced row-level security on tenant tables. Use the existing trusted client-IP policy and the spec's origin, request-rate, and multipart bounds.

A verified contact is an email proven by a link or a phone proven by a one-time code under ADR 0010. A staff share records staff attribution and a separate share-grant provenance. Its possession alone establishes no contact proof. A phone number, tax ID, or profile URL in a candidate record cannot serve as signature evidence on its own. The contact-proof delivery, acceptance, and refusal rules for phone-only and no-provable-contact candidates must be explicit in the spec before the affected slices begin.

A contact correction and credential invalidation commit together. The common contact writer advances versions and revokes queued deliveries tied to the previous binding. Recompute checklist review eligibility where a correction revokes active provenance. Old links stay invalid on an A-to-B-to-A correction. Record attribution for correction, send, resend and sharing without recording raw contact details in audit events. A send already handed to an adapter can arrive, so the old credential must still be refused.

## A4. Compose onboarding at the edition boundary

Expose a typed `Onboarding` extension from `ats-core`. The Community implementation leaves acceptance with no checklist and returns the specified `403 enterprise-feature` for onboarding operations. The Enterprise composition root supplies checklist resolution and launch from `ats-ee`. Community code owns the typed Country Pack data and onboarding plumbing, with no Enterprise imports. Compute `checklist_version` from the content of the pack's onboarding files and pin it at launch. Keep the CE offer journey in the edition parity transcript.

Write upload intent before storage. Confirm in a new transaction after checking the current credential, candidate, checklist, item and provenance. Reconcile unfinished intents with durable scheduled deletion. Compute applicability, staff review eligibility and checklist completion from the active provenance set. Hold the checklist lock across those checks and their writes. A staff review writes against the current revision and current document.

Schedule document deletion when a checklist completes or is cancelled, in the same transaction as the terminal state. Retention is organization-scoped, defaults to and is capped at 90 days after completion and 30 after cancellation, and is independent of candidate retention. Use the terminal checklist's existing deadline for any late confirmed document. Restart-safe cleanup removes document objects and rows while preserving checklist counts. Erasure follows the spec's separate removal path. Retain pay only for accepted offers as specified and clear pay from every other erased offer.

## A5. Bound local OCR and separate engine code from model artifacts

Use an Enterprise-only OCR trait with a deterministic test engine selected in a test-only composition. Production defaults to disabled and treats PDFs as human-review work. Cap decoded images at 40 megapixels before allocating the raster, subject to the spec's upload limits. Reuse the same bounded decode for metadata-free re-encoding. Use a bounded blocking executor with a 30-second job deadline. A timed-out call continues to occupy its capacity until it exits. Fence results against the current document, checklist and candidate, discard OCR text after the check, and keep human approval for all documents.

Select and pin the production adapter and any weights in a follow-up A5 decision before S4. The suggested Ocrs engine and its pretrained weights have separate licenses. The upstream model card identifies the weights as CC BY-SA 4.0, and the Cargo license policy does not adjudicate those artifacts. The follow-up must record the approved artifact source, license and exact digests. Provision the pinned files before the real adapter test and run that test offline with clear and blurred synthetic documents. Runtime OCR uses local files and requires no service account.

[Ocrs engine](https://github.com/robertknight/ocrs) · [Upstream model card](https://huggingface.co/robertknight/ocrs)

## A6. Reuse the tenant's keyed tax ID digest

Use the ATS-005 normalization, kind, digest key derivation and encoding for declared tax IDs. Take the current declaration revision under the checklist lock. An OCR worker checks against the revision it claimed and discards stale results after a declaration or document change. Keep the candidate text extraction and validation in a pure Country Pack helper. Match against every valid normalized occurrence. Store only the outcome codes, never raw values or OCR text. Exercise the mismatch property with synthetic values, including valid alternatives, invalid variants, separators, and a match alongside other values. Terminal job and audit records carry the same IDs-only shape across outcomes.
