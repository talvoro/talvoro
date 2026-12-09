# ADR 0016: Resume extraction, candidate matching, and explainability

- **Status:** Proposed
- **Spec:** [Resume Parsing, Matching, and Explainability](../specs/resume-parsing-matching-and-explainability.md), section 11.2

## Context

Resume files and email come from outside the organization. Extraction must be bounded, and a stored AI result must remain tied to the consent and source document under which it was created. Matching uses one calculation in both editions. The epic spec owns the product behavior, response shapes, and acceptance criteria.

## Decisions

### A1. Bounded document extraction (S1)

Use `lopdf` for PDF content streams and use `zip` with streaming `quick-xml` for DOCX. Use pure Rust features. S1 pins the versions and verifies the selected features and transitive licenses against the repository policy before adding them to the workspace.

Run extraction in a worker-launched child process with bounded input and output over pipes. Pass only the document bytes and validated format, with no inherited service credentials, database connection, or network access. The child has a 512 MiB address-space limit. The worker enforces a 30-second wall-clock limit and kills and reaps the child on timeout or cancellation. Apply the 50-page, 50 MiB decompressed-data, and 200,000-character limits during reading and expansion, with budgets shared across nested streams and archive parts. Reject malformed input and discard partial results if the child exits unsuccessfully. Report the failure codes from spec section 6.1. A process failure must leave the worker available to process the next job.

PDF extraction tracks drawing order and graphics state across page content and form objects. Apply the transform, clip, paint, alpha, font mapping, and outline rules from spec section 6.2 to each glyph. DOCX extraction reads package parts directly, with external relationships and XML entities disabled. Resolve document defaults, paragraph and character styles, and direct formatting in that order. Keep a committed allowlist for Word 2019 markup compatibility based on the namespaces used by the supported layout and paint rules. Select the first supported alternate branch and exercise fallback, ignorable namespaces, and process-content in fixtures. Estimate line boxes from section dimensions, margins, paragraph order, effective font size, and spacing. Commit the symbol-font list from section 6.2 and apply the font-table charset rule as well.

Both formats use the thresholds and closed limit lists in spec section 6.2. Return the filtered source, page map, and warnings. Keep any removed excerpt only in the warning. Source references in v1 locate explanation quotes in the filtered source. Parsed scoring facts have no individual source span.

### A2. Image input at the gateway (S2)

Extend the A1 process to decode JPEG and PNG, with image dimensions checked before allocation and a cap of 40 megapixels in addition to the process budget. Re-encode the decoded pixels to the same format without copying metadata. The parent accepts a bounded result and checks its magic bytes again. Construct the checked `UntrustedImage` only from the result of sanitizing a proof-backed document read. Carry the organization, candidate, source document, and consent grant from that read through sanitization in the parent. The child handles bytes only. The caller cannot construct the checked image from arbitrary bytes or supply its provenance independently. S2 selects the pure Rust codec features and verifies the dependency policy on the implementation head.

Only `complete_for_candidate` accepts this input. The gateway matches its provenance to the call context, ticket, and intended source document before dispatch. Before every provider dispatch, including a transient retry or schema repair, authorize the send under a fresh candidate lock. Require the original grant and recheck eligibility of the bound document. If either check fails, stop sending, discard any result, and use the applicable A3 outcome if a request was already sent. S2 tests candidate and organization mismatches with zero provider requests. Barrier tests commit withdrawal after the first response and before a retry or repair, then assert one provider request and a consent-changed outcome.

The gateway enforces the spec's one-image and 10 MiB limits and reserves 1,600 estimated tokens for the image. The transport test may capture the sanitized bytes to verify the data URL and the absence of metadata. Operational snapshots and usage records carry only the input kind, label, and accounting metadata. They never carry the image. Adapters without vision support return the capability error before dispatch. The rule-based fake covers the complete journey without a provider account.

### A3. Candidate embedding consent and attempt accounting (S1, S3, S4)

Expose `ConsentProof::grant_id()` through the guarded transaction of [ADR 0004](0004-consent-erasure-and-ai-audit.md). A committed AI result records the grant ID from that transaction. Every read, cache hit, and worker reuse of candidate AI data requires equality with the active grant and checks the source eligibility required by spec section 4.

`embed_for_candidate` uses the candidate guard and ticket of `complete_for_candidate`. An evaluation makes one logical call with at most 100 missing skill inputs. When the provider limit splits the batch, authorize every further outbound request under a fresh candidate lock. Require the original grant and recheck eligibility of the scoring parse's document through the evaluation's predicate. On a mismatch stop dispatch, discard all results, and record the applicable consent or supersession outcome. Apply the gateway's consent checks on provider retry attempts too. Each dispatched provider attempt writes its usage record. A failed usage write fails the logical call, and only IDs of committed usage records appear in its outcome, in dispatch order.

Store a content-free `call_attempt_key` on the AI audit row or on the outcome event as specified in section 4. It encodes the purpose and the claimed parse attempt for parse and OCR work, or the purpose, queued task ID and queue attempt for evaluations and explanations. Both terminal branches use one shared finalization claim, unique by organization, typed subject, and attempt key. Acquire it under the normal domain locks before selecting a terminal branch. Commit the claim, the result or failure transition, and its single outcome in the same transaction. If the claim already exists, finalization is complete. Leave the existing outcome and domain state intact. A rolled-back transaction leaves no claim. Retrying finalization uses the original attempt key and cached result without redispatch and follows the retry budget and process-death behavior in spec section 4. Test a successful commit whose acknowledgment is lost, followed by consent withdrawal and a finalization retry. Assert one terminal record across both destinations and no additional provider request. Put usage IDs in the erasable payload for a stored score and in the content-free outcome details for a failure or discard. Keep the AI audit chain-head lock last.

### A4. Tenant-owned embedding storage (S3)

Store embeddings in PostgreSQL `vector` columns without a dimension typmod or a vector index. Persist model and dimension beside each vector. Use the explicit SQLx vector type override under [ADR 0002](0002-sqlx-compile-time-checks.md). Queries are scoped by organization and unit. Compare only vectors of the expected model and dimension and require the normalized text digest to match on reuse, and recompute a stale cache entry through the appropriate guarded path. The later talent-pool indexing decision is independent of this scoring query.

### A5. Cosine in SQL and integer scoring in Rust (S3)

Compute cosine as `1 - (a <=> b)` in PostgreSQL and return a `float8`. Convert to per-mille similarity at the threshold in spec section 6.7, with zero similarity for zero-norm or non-finite results. Use integer per-mille arithmetic after that boundary, with the specified floor or half-away-from-zero rounding at each step. Recency uses the receive date. Preview and saved re-score use the same arithmetic and do not change an application's stage.

The independent oracle compares similarity within one per mille, excluding samples within `1e-6` of a rounding boundary. With identical similarities, verify byte-for-byte agreement for all subsequent results. Run the section 10 proptests and the 150 ms evaluation benchmark in S3.

S3 also owns the shared re-score fan-out, sweep, and recovery contract of [ADR 0011](0011-job-calibration-anonymized-references-and-target-criteria.md) section 5. Key `job_rescore_runs` by `(job_id, calibration_version, match_settings_version)`. Both versions fence a batch and identify its progress and recovery. ATS-020 S3 creates and reads run rows through that contract. The calibration specification amendment must be on main before S3 starts.

### A6. Version the AI audit encoding (S3, S4)

Keep the chain and verifier of ADR 0004. Add `talvoro.ai-audit.v2` with the ADR 0004 field framing and an explicit presence marker for the now optional usage record ID. Keep the v1 field order for existing fields and append new chained fields in schema order. A `fit.score` re-score from stored embeddings records their provider and model and can have no usage record. Keep the usage requirement for other features. The verifier dispatches on the persisted encoding version and uses the existing byte layout for v1. Verify a mixed chain and confirm the migration leaves all historical row bytes and hashes intact.

Add optional `components` to `Weights` and `criterion_id` to `WeightedCriterion`, with serde defaults for older data. V2 `fit.score` and `fit.explain` chain fields hold criterion IDs and weights. Criterion names live in the erasable payload keyed by ID. Reads show the name while that payload exists and the ID after erasure. Keep the parse binding needed to apply the previous-address rule consistently to candidate exports, portal evaluation views, and linked human-review requests. Staff views and candidate omissions follow spec section 4.

### A7. Bound MIME intake and scope the relay principal (S2)

Use `mail-parser` with a 25 MiB route body limit, at most 50 MIME parts, nesting depth at most 10, and at most 64 KiB of unfolded headers per entity. Enforce the structural and decoded-size budgets during parsing and accept at most five verified attachments. Charge the budgets even for parts the importer ignores and reject over-limit messages before storing a receipt or applying identity changes. Pin and check the dependency in S2.

For the unit's relay principal, require the first header field of the outer message to be `Authentication-Results` with the configured `authserv-id`, parsed according to RFC 8601. Preserve header order for this check. Apply the duplicate-header rejection and aligned DMARC rule from spec section 7.4. A matching field later in the message cannot satisfy the first-field check. Refuse a delivery that fails these checks before any write. Keep the S2 regression case for a matching field that appears later. Configure the ID and the rolling creation limit through `INBOUND_EMAIL_AUTHSERV_ID` and `INBOUND_EMAIL_NEW_CANDIDATES_PER_HOUR`. An unset ID refuses relay deliveries. Manual imports record the caller and have no sender-authentication result.

The relay API key is created with the immutable `inbound_email_relay` flag. A partial unique index admits one active relay key per unit. In `AuthContext`, this key has an empty permission set and a dedicated admission check for the inbound route of its own unit. Write the receipt in the tenant and unit scope. Use a unique key on `(business_unit_id, message_digest, job_id)` with `NULLS NOT DISTINCT` so the null job counts as the unit's general destination. Trim whitespace and angle brackets from `Message-ID` and preserve case before digesting it. Serialize the new-candidate count and receipt insert per unit so concurrent deliveries observe the same rolling limit. Duplicate receipts return their stored result. All inbound attachments await staff review.

### A8. Operator-supplied postal centroids (S2)

Load the GeoNames postal-code TSV once into an immutable map keyed by country and normalized postal code. Read the latitude and longitude from the GeoNames postal-code format and normalize the key with the country pack's rule in spec section 6.5. For duplicate normalized keys, use the first valid row in file order. Without a configured file the lookup always returns unknown. Store only the lookup keys and coordinates in memory. Supply the source and CC BY 4.0 attribution in deployment documentation. Keep the upstream dataset out of the repository. The test table uses US Census ZCTA centroids and synthetic codes for other countries. Distance stays out of the score.

### A9. Deterministic fixture responses (S1, S2, S4)

Register `FakeProvider::respond_with(purpose, fn(&ProviderRequest) -> Value)` only while installing the fake adapter under `LLM_PROVIDER=fake`. Retain scripted and trusted-marker fixture precedence from [ADR 0005](0005-job-requisitions-approval-gate-and-job-architect.md). Register three rules: `resume.extract` parses the committed structured text fixture, `resume.ocr` maps the sanitized image's SHA-256 to its fixture text, and `fit.explain` quotes the first fixture source line that contains the criterion's name. Fixture output uses the same validation as a real response. Unknown fixtures fail deterministically. Document the text fixture and test that a real adapter never uses the fixture rules.

### A10. Shared token matching for injection warnings (S1)

Reuse the matcher, normalization, and rule file format of ADR 0005 section 4. Put the English list under `crates/ats-core/src/resumes/injection/` and other languages in their country packs. Use the shared loader tests and matching vectors. Warning excerpts are staff data and never become trusted instructions. Keep authenticity warnings out of scoring and application decisions.

## Consequences

Implement A1, A3's stored-grant foundation, A9's fixture registration, and A10 with S1. S2 extends the extraction process for A2 and adds A7 and A8. S3 adds the embedding and scoring paths, the v2 audit writer, and the shared re-score infrastructure. S4 applies the grant and audit rules to explanations. Every slice still waits for its prerequisite contracts on main.

Both editions use the same contracts. The staged dependency review, tenant-isolation checks, mixed-version audit verification, and the spec's section 10 gate apply to the implementation heads.
