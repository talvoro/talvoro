# ADR 0014: Career site publishing and Fast Apply confirmation

- **Status:** Proposed
- **Spec:** [Career Site Builder, Fast Apply, Job Feeds, and Candidate Deduplication](../specs/career-site-and-fast-apply.md), section 11.2
- **Related:** [ADR 0001](0001-frontend-spa-static-rendering.md), [ADR 0003](0003-tenant-isolation-and-authentication.md), [ADR 0004](0004-consent-erasure-and-ai-audit.md), [ADR 0005](0005-job-requisitions-approval-gate-and-job-architect.md), [ADR 0008](0008-pipeline-moves-queued-automations-and-blind-scorecards.md), [ADR 0010](0010-candidate-identity-keys-and-proof-of-control.md)

## Context

A public career site renders recruiter-authored and generated content. Fast Apply accepts a resume and unverified answers before an applicant proves control of a contact key. Public intake must persist the minimum necessary to request proof. Confirmation is the transaction that can attach the submission, give consent, and dispatch pipeline work. All the decisions below apply to both editions.

## Decisions

### A1. Public intake has a narrow tenant transaction

Resolve the organization slug through the named public lookup of ADR 0005. Use the resolved organization to create a `PublicIntakeTx` with a crate-private constructor, transaction-local tenant context, forced row-level security, and system access disabled. Derive the unit from the public job. The core intake entry points own the transaction and expose operations for their specific route, with no general query executor for route handlers. The repository surface permits writes to submissions, intake drop counts, orphan records, object deletion intents, confirmation links and their email outbox, submission confirmation challenges, intake counters, and content-free audit records. It can read the public job, the form inputs needed for validation, and the configuration needed for delivery. It has no candidate read or write path. The public form read keeps using `PublicReadTx`.

Confirmation runs in one `SystemTx` at `READ COMMITTED` after scoped proof. Every query carries the organization, and the confirmation binds the unit and the submission to the proven key. Only the confirmation service can use that proof to attach or create a candidate, link the file, update activity, grant consent through the ledger, and dispatch stage entry in the same commit. An email proves the mailbox. A phone serves as the contact key when email is absent and must pass ADR 0010's submission-code rules. Tax ID, profile URL, and a second contact key can only support masked duplicate hints. Attachment gives the applicant no data from the candidate record. Staff record merge remains Phase 2.

The staff submission-erasure route spans all units of the organization. It requires the user's organization-wide `privacy.manage` permission before searching by key or writing any deletion. A unit-scoped grant is insufficient. The handler requires the checked-identity statement, erases only unconfirmed submissions for the normalized key in that organization, and records the actor and count. Candidate erasure continues to use the narrower provider rules in spec section 5.7. Exercise an organization-level grant across two units, denial with unit-only permission, and preservation of another organization's rows.

### A2. Confirmation follows the identity and pipeline lock orders

For email, take a transaction-scoped advisory lock in a dedicated namespace on the organization-bound proof-key digest before resolving the holder. Lock the current holder's candidate row for update. Under that lock, resolve any existing application for the job. For an existing application, lock the application for update before locking the job for share. For a new application, take the job and first active stage for share in the order of ADR 0008 section 3. The advisory lock also serializes two confirmations when no candidate row exists. The unique index remains authoritative when a staff write races a creation. Retry a recognized collision once from the beginning after the aborted transaction, with no side effects from the aborted attempt.

For phone, follow ADR 0010's two-step verification. Finalization locks recorded holder rows for update in ascending candidate ID order, then the challenge, then follows the same existing-application or new-application order as email. Take the submission locks before the number lock, which remains last. Re-read the holder set and the unit mark under the number lock before creating or granting. Keep consent and application writes in that transaction. Never acquire a tax-ID lock for intake. Revalidate scope, proof, job state, submission eligibility, and time after the applicable locks. Serialize submission consumption so retries cannot create a second document, grant, or stage dispatch. A closed job rolls back attachment. The cleanup transaction removes only a still-unconfirmed submission and schedules its object deletion as specified in section 7.6. Verify resubmission concurrently with pipeline moves and job closure. Preserve the existing stage and its automation runs, and reject an attachment when closure wins.

### A3. Identity digests and form revisions share key management

Use ADR 0010 section 2 and the ATS-002 identity implementation for `DigestKeys`, startup key verification, per-organization derivation, HMAC-SHA-256 and length-prefixed fields. Use distinct labels for the tax ID, proof key, code, and form revision. Calculate `form_revision` over the spec's canonical inputs using `form-revision`, and compare it with the current form under the job lock. Store only the tax ID kind and keyed digest on the submission. Key rotation is outside this epic.

### A4. Phone normalization uses Country Pack data

Reuse ADR 0010's in-repo E.164 normalizer and Country Pack calling codes and trunk prefixes. For intake use the explicit phone country, then the unit's country. Elsewhere ADR 0010's candidate-country precedence applies. A national number without a country returns `422 phone.country_required`. Keep normalization identical for intake, proof, hint lookup, and erasure. The same normalized number must give the same digest regardless of formatting.

### A5. The orphan record owns an upload until intake commits

Apply the 11 MiB multipart body limit only to the application submission route. Require one JSON part and one resume part. Limit the file to 10 MiB and use the existing media validation on the bytes. Apply Origin and IP checks before reading the body. Use the existing `ObjectStore` interface with a fresh opaque key in the organization's namespace. Keep the submitted filename and all contact data out of the key.

Commit a tenant-scoped `upload_orphans` row before the PUT. Bound the synchronous upload and use exclusive ownership of its orphan row during the write so the sweeper cannot delete it concurrently. The intake transaction locks that same row before attaching its object or handing it to the deletion outbox. An absent orphan row means the intake has lost ownership and cannot create a reference. Consume the row in the same commit that transfers ownership to the submission or a deletion intent. On rollback the orphan row remains.

The one-hour sweep locks eligible rows with `SKIP LOCKED`. A committed orphan row must cover a crash or ambiguous PUT result from the moment the write can start. Retire it only after permanent deletion succeeds and the storage backend guarantees that no outstanding write for the key can make the object visible later. An adapter can provide that guarantee through a durable write fence or a documented, enforced bound on remote completion. For a bound, record a conservative cleanup time before starting the write, enforce the latest write initiation at the storage boundary, and confirm absence after that time. A client timeout or a successful delete of a missing key alone gives no such guarantee. Retain the orphan and retry reconciliation when the outcome stays uncertain. Enable public upload only with an adapter that provides the guarantee.

Verify a failed commit, overlapping sweeps, and a delayed PUT that becomes visible after an initial absence observation. The orphan stays until cleanup can remove every stored version, and no submission references a deleted object.

Reuse durable tenant-scoped object deletion intents for drops, expiry, duplicate uploads, closed jobs, and erasure. Routine cleanup needs a request-independent intent. The erasure-only outbox on its own cannot supply that contract. Recheck the standalone scheduling contract on main before S2 starts. Keep a stored object owned by a confirmed candidate document until that document's erasure path releases it.

### A6. Rust types define the block document and its schemas

Define the document, theme, and tagged block variants in the core Rust types. Derive deserialization and the OpenAPI 3.1 components with `utoipa`. Use the same semantic validator for manual and generated writes. Derive the gateway schema from those components with the generation-only projection from spec section 7.4. Omit `logo_url` from the gateway schema, allow server-assigned block IDs where the generation contract permits, and restore the parent logo before final validation. The frontend generates its types from OpenAPI. A parity test compares the gateway projection with the OpenAPI schema after the explicit projection and exercises accepted and rejected documents through their normal paths.

### A7. Publishing serializes on the business unit

Both publish and slug changes lock the tenant's business unit row for update. Resolve the target revision within the same organization and unit. Under the lock, check the expected published revision and the slug requirement. A publish of the currently published revision with the matching expectation is idempotent. For a change, archive the old publication before setting the target to published, and write the audit record in the same transaction. A partial unique index on `(organization_id, business_unit_id)` for the published status backs the invariant. Rollback uses that same operation. The public read observes the old or new committed revision, and a concurrent publish with the same previous revision gets a conflict after the first wins.

### A8. Job distribution uses an XML writer and SPA JSON-LD

Write the fixed XML element structure in-repo. Filter characters disallowed by XML 1.0 and escape all text values. Use `quick-xml` as a test-only parser for the round-trip properties, subject to the repository's license and source policy. Build `JobPosting` from the public job projection in Rust. On the static SPA job page render one JSON-LD script with the script-context escaping in spec section 7.7. Supply canonical URLs from the configured public origin. The frontend stays on ADR 0001's static deployment model. Verify the rendered output and removal on navigation, without any claim about a search engine's indexing schedule.

### A9. Public rate limits use separate fixed-window counters

Use ADR 0003's fixed windows with separate key namespaces and keyed digests for the IP and the organization/contact combinations. Start with the ten-per-IP hourly limit and Origin check before reading the body. In intake, apply both the five-per-organization/contact/IP limit and the twenty-per-organization/contact limit per hour. Advance both counters atomically with a stored submission. A drop still has the same accepted response and increments its job's intake-drop count. Use a consistent counter acquisition order under concurrency.

For email, enforce three queued confirmation emails per unit and address in a 24-hour fixed window and the configurable organization-wide ceiling for the UTC day. Reserve both counters in the transaction that queues the email. Route phone delivery through ADR 0010's issuing bucket, `confirm` lane, and per-number cap. Keep clear contact values and IPs out of counter keys, audit records, and logs. Counts and configuration exposed to staff use the permissions and response projection of spec section 7.6.

### A10. Public career documents allow HTTPS image loads

Set `img-src 'self' https:` only on the public career-site page documents. Keep the staff and portal document policy in force for their routes. Serve the same static shell with a route-specific response header and make navigation across the policy boundary load a fresh document. Render a validated logo through `<img>` with `referrerpolicy="no-referrer"`. A recruiter explicitly supplies the logo URL in a manual edit. The product tells the recruiter that the host sees visitors' IP addresses. The backend makes no request to that host. Logo upload and proxying remain Phase 2.

### A11. Confirmation sessions have their own table and cookie

Use a dedicated `application_confirmation_sessions` table under forced row-level security. Each row stores its organization, unit, linked submission (with a composite foreign key scoped to the same unit), email proof kind and digest, the confirmation email's Message-ID, a unique token hash, and expiry. There is no candidate foreign key. Redeem the single-use link and insert the session atomically. Enforce link expiry under its lock. Use a fresh 32-byte random token, persist its SHA-256 digest only, and issue a distinct `__Host-` cookie with `Secure`, `HttpOnly`, `Path=/`, and the portal's SameSite policy. The session expires 30 minutes after redemption.

Only the dedicated extractor on the two submission routes accepts this cookie. Listing and explicit confirmation use the organization, unit, and proven email digest to select eligible submissions.

For explicit confirmation, take the applicable candidate, application, job, and stage locks from A2 before any submission lock. Lock the linked submission and the target submission for update in ascending ID order, once when they are the same row. Lock the proof session for update after the submissions. After waiting, recheck that the session and linked submission still exist and that the session scope, proven digest, expiry, and target eligibility still hold. Use the current time after acquiring the locks. Keep the locks through the confirmation commit. A missing or expired session returns the invalid-session response before any confirmation writes. The ordinary email-link portal path is separate and must pass ADR 0010's current-key check under the candidate lock. A phone code finalizes its own submission and opens no session. A confirmation session cannot access candidate details or any other portal operation.

Purge and erasure lock their affected submission rows in ascending ID order before retiring their linked sessions in the same transaction. An expiry job may lock just the session and must acquire no submission or candidate lock afterward. A link redemption that touches the linked submission locks it before its link and session writes. Verify single redemption, expiry, scope across units and keys, and refusal by ordinary portal routes. Test both confirmation and revocation orders using different linked and target submissions. When revocation wins or the session expires while confirmation waits, confirmation writes no attachment, document, consent, or automation.

## Consequences

S1 uses A6, A7, and A10 to set the schema, publication, and public hosting contracts. S2 depends on the ATS-002 identity and proof implementation, the shared deletion contract, job eligibility, and pipeline intake. Until a production code channel is configured, the public form requires an email and tests can use the in-repo recording channel. Review the upstream contracts on main before implementation assignments. Keep product contract amendments in the corresponding specs.
