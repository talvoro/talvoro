# Talvoro Glossary

The shared vocabulary for code, specs, ADRs, and UI copy. Terms are listed alphabetically.

- **App shell:** the persistent frame around every signed-in page: sidebar, header, breadcrumb, theme toggle, locale switcher, and command palette.
- **Auth shell:** a `/auth/*` page (sign in, sign up, forgot password) that renders the auth layout and a validated form, but sends nothing yet.
- **Empty state:** the translated message a page shows when it has no data to display.
- **Legacy template string:** any name, logo, or copy from the upstream admin template that is not Talvoro content. The frontend allows zero.
- **Generated API types:** the TypeScript types in `frontend/src/lib/api-types.gen.ts`, generated from the OpenAPI document by `pnpm --dir frontend generate:api`. Committed, never edited by hand; the frontend check fails when they drift from the document.
- **Locale:** a BCP 47 language tag (`en-US`, `pt-BR`) that selects the UI language bundle and `Intl` formatting. `en-US` is the default and fallback.
- **Locale bundle:** the JSON file of translated UI strings for one locale, under `frontend/src/locales/`.
- **Readiness probe:** the app shell's one background API call, `GET /readyz` through the API client. It renders nothing.
- **Route shell:** a route that renders the app shell, its page heading, and an empty state, but no feature logic yet.
- **Theme:** Light (`:root`) or Dark (`.dark`) rendering of the semantic tokens in `frontend/src/styles/tokens.css`.

## Shared core infrastructure

- **Organization (`organization_id`)**: the tenant that owns data. Until tenants exist (ATS-001), it is an opaque UUID that the caller supplies, stored in `organization_id` columns without a foreign key. Every stored object, LLM usage record, and budget belongs to exactly one organization.
- **Community Edition / Enterprise Edition**: the AGPL-3.0 build (`--no-default-features`) and the commercial build (`--features enterprise`). Community crates never import Enterprise code.
- **Liveness (`/healthz`)**: the process is up and answers HTTP. It checks no dependency.
- **Readiness (`/readyz`)**: the process can serve real traffic. It checks the database, migrations, and storage.
- **Problem Details**: the RFC 7807 JSON error format (`application/problem+json`) that every API error uses. Clients branch on its `type` URI (`urn:talvoro:problem:<slug>`).
- **Trace ID**: the request ID returned in `x-request-id` and in every Problem Details body. It links a user-visible error to the server log line.
- **OpenAPI document**: the OpenAPI 3.1 description generated from the API code and committed at `openapi/openapi.json`. Frontend types are generated from it.
- **Object store**: the storage trait for files (S3-compatible or local filesystem). Callers never pick a backend directly.
- **Object key**: the validated path of a stored object, always `orgs/<organization_id>/<namespace>/<id>`. Never built from a user-supplied file name.
- **Content kind**: one of the supported file types (PDF, DOCX, PNG, JPEG, OGG), detected from the file's magic bytes, never from its name or declared media type.
- **Magic bytes**: the signature at the start of a file (or, for DOCX, its ZIP directory) that identifies its real type.
- **Signed URL**: a time-limited link that grants read access to exactly one stored object.
- **Hard delete (erasure)**: physical removal of an object's bytes and every stored version, used to honor privacy erasure requests. Idempotent.
- **BYOK (bring your own key)**: each organization uses its own LLM provider account and key. Talvoro never supplies or falls back to a key of its own.
- **LLM gateway**: the single entry point for every LLM call. It owns guardrails, untrusted-input delimiting, output validation, and usage records.
- **Provider adapter**: the gateway component that talks to one LLM API (OpenAI-compatible, Anthropic, Gemini, Ollama).
- **Fake provider**: the deterministic, offline provider used by every test. It returns schema-valid output and predictable token usage.
- **Contract fixture**: a recorded provider response, committed to the repo and served by a local mock server, used to test a real adapter without network access or a key.
- **Structured output**: an LLM answer that must validate against a JSON Schema. The gateway always validates it, whatever the provider claims.
- **Untrusted input**: any text not written by Talvoro developers (resumes, cover letters, recruiter notes, web content). It is sanitized and wrapped in per-call delimiters so it is treated as data, never as instructions.
- **Purpose**: the short stable name of why an LLM call is made (for example `resume.extract`). Used for usage records and budgets.
- **Budget**: the maximum tokens an organization may use per calendar month (UTC). Checked before the provider is contacted.
- **Rate limit**: the maximum LLM calls an organization may make in one UTC minute window.
- **Reserve, then settle**: the budget protocol. Before an LLM call the gateway atomically reserves the estimated tokens; after it, the reservation is replaced by the tokens the provider reports.
- **Credential resolver**: the trait that returns an organization's LLM provider configuration and key. ATS-000 ships an environment resolver and a test resolver; stored per-organization credentials come with tenants.
- **SQLx offline mode**: compile-time query checks that read the committed `.sqlx/` metadata instead of a live database (`SQLX_OFFLINE=true`).
- **Usage record**: one row per LLM call with `organization_id`, purpose, provider, model, tokens, duration, and outcome. Never contains prompt or output text.
- **Embedding**: a numeric vector for a piece of text, produced through the gateway and always returned with its `model` and `dimensions`. How embeddings are stored (`pgvector` column, dimension, index) is decided in a later ADR.
- **Email sender**: the trait for transactional email (SMTP or Resend). Tests use Mailpit or the in-memory recording sender.
- **Idempotency key**: a caller-supplied key that makes a retried send or job safe to repeat.
- **Reservation**: the tokens the gateway holds for one LLM call before contacting the provider: the estimated input tokens plus `max_output_tokens`. It is taken atomically, only when it fits the remaining budget, and settled after the call (released when the provider never answered).
- **Budget window**: one UTC calendar month. Each organization has one budget counter row per budget window; a new month starts a fresh budget.
- **Rate window**: one UTC minute, starting at its first second. Each organization has one rate counter row per rate window; a periodic job deletes past windows.
- **Budget override**: a per-organization monthly token budget stored next to the counters. It replaces the configured default for that organization.
- **Delimiter nonce**: the random value generated for each LLM call and placed in its `<untrusted-<nonce>>` tags, so untrusted input cannot guess, open, or close a delimiter.
- **Repair attempt**: the single retry the gateway makes when an answer fails schema validation. The validation problems (schema locations only, never answer text) are added to the instructions; both attempts count against the budget.
- **Transient failure**: a provider rate limit, outage, or timeout. The gateway retries it at most twice with exponential backoff and jitter on the injectable clock.
- **Request snapshot**: the committed JSON body a provider adapter must send for a fixed test request, with the delimiter nonce replaced by `NONCE`. A contract test fails when the body changes.
- **Billed usage**: the tokens a provider reports for one request, including a request that then failed. The gateway caps each report and settles it against the budget, so a failure never hides spent tokens.
- **Mailbox**: a validated email address with an optional display name. Its `Debug` output is redacted, and it never appears in a log line.
- **Sender address (`EMAIL_FROM`)**: the configured `From` mailbox of every message. Callers never choose it.
- **Message-ID**: the unique `<random>@<sender domain>` header that every outgoing message carries. Tests find a message by it, and logs record it.
- **Talvoro idempotency header**: `X-Talvoro-Idempotency-Key`, the header that carries a message's idempotency key. Resend also receives the key as its `Idempotency-Key` request header.
- **Header injection**: smuggling extra headers into a message through a CR or LF in a header value. Talvoro rejects such values when they are constructed, before any connection.
- **Mailpit harness**: the test helper that sends through the SMTP sender to a local Mailpit (`127.0.0.1:$MAILPIT_SMTP_PORT`) and finds the message through Mailpit's search API by its unique Message-ID, waiting with a bounded deadline instead of a sleep.
- **Recording email sender**: the in-memory fake email sender. It keeps sent messages in order for assertions and is the default in unit tests.
- **Download token**: the signed part of a local-backend signed URL (`/v1/files/{token}`): the object key and the expiry, signed with HMAC-SHA256 under `STORAGE_SIGNING_KEY`. A malformed, tampered, expired, or unknown token gets the same `404`.
- **Conditional write**: an S3 `PUT` with `If-None-Match: *`. The server creates the object only if the key is free, so two racing uploads to one key can never both succeed.
- **Delete marker**: what a plain `DELETE` leaves on a versioned S3 bucket: it hides the object but keeps every version. A hard delete removes every version and every delete marker of the key.

## Tenancy and authentication

- **Organization slug**: the globally unique, lowercase name of an organization (`[a-z0-9-]`, 3 to 63 characters). Sign-in takes it with the email and password, because email is unique only within an organization.
- **Business unit (`business_unit_id`)**: a subdivision of an organization, such as a country subsidiary or an RPO agency's external client. Access to business units comes from role assignments.
- **Role assignment**: a grant of one role to one user, for the whole organization (no business unit) or for one business unit.
- **`AuthContext`**: the Axum extractor that resolves the caller (session or API key) on every request and carries the organization, the user or key, the granted business units, and the permissions. It is the only public way to obtain a tenant transaction.
- **Tenant transaction (`TenantTx`)**: a database transaction bound to one organization. It sets the transaction-local `talvoro.organization_id` setting that row-level security policies read.
- **System scope (`SystemTx`)**: a transaction that may cross tenants, used only by named functions in `ats-core` (credential lookups, organization bootstrap, cleanup jobs).
- **Row-level security (RLS)**: the PostgreSQL policies that hide every row of another organization, a backstop for a missing `organization_id` filter.
- **Session**: a server-side record of a signed-in browser, identified by a random token in the `__Host-talvoro_session` cookie. The database stores only the token's SHA-256 hash.
- **API key**: a credential for programmatic access, `tlv_<key_id>_<secret>`, sent as a Bearer token. The key ID is public; only the secret's SHA-256 hash is stored.
- **Extensions**: the set of edition-specific implementations (`SsoProvider`, `PiiPolicy`) that the API binary builds at startup: Community defaults, or Enterprise implementations with `--features enterprise`.
