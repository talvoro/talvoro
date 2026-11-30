---
status: proposed
---

# Tenant isolation, sessions, API keys, and the Community/Enterprise split for identity

Talvoro keeps every customer in one PostgreSQL 17 database. A query that forgets its `organization_id` filter leaks one customer's candidates to another, and that is the worst failure this product can have. This ADR decides how tenant scoping is enforced, how browsers and API clients authenticate, and where Single Sign-On and PII masking live across the open-core boundary.

## Decision

### 1. Two layers of tenant isolation: typed scoping in the application, row-level security in the database

**Layer 1: the application (primary).**

- The Axum `AuthContext` extractor is the only way a handler learns who the caller is. It resolves the credential (section 3 or 4), loads the user or API key, the organization, and the role assignments **on every request**, with no cache. A revoked session, a deactivated user, or a removed role takes effect on the next request.
- `AuthContext` is the only public way to obtain a `TenantTx`: a database transaction bound to one `OrganizationId`. Repository functions for tenant-owned data take `&mut TenantTx` and nothing else, so code that holds no `AuthContext` cannot query tenant data.
- Every query on a tenant-owned table still filters explicitly by `organization_id = tx.organization_id()` (`RELIABILITY_CHECKLIST.yaml`, REL-01). Row-level security (layer 2) is a backstop for a missing filter, not a replacement for it.
- `OrganizationId`, `BusinessUnitId`, and `UserId` are distinct newtypes over `Uuid`, so an ID of one kind cannot be passed where another is expected.

**Layer 2: PostgreSQL row-level security (defence in depth).**

- Every table that has an `organization_id` column gets `ENABLE ROW LEVEL SECURITY`, `FORCE ROW LEVEL SECURITY` (the application role owns the tables, and owners skip policies without `FORCE`), and one policy:

  ```sql
  CREATE POLICY tenant_isolation ON <table>
      USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
      WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
  ```

  `organizations` uses the same policy on `id`. The two `STABLE` SQL helper functions read `NULLIF(current_setting('talvoro.organization_id', true), '')::uuid` and `current_setting('talvoro.system_access', true) = 'on'`. Wrapping them in `(SELECT …)` makes PostgreSQL evaluate them once per statement, not once per row.
- `TenantTx` begins a transaction and runs `SELECT set_config('talvoro.organization_id', $1, true)`. The third argument makes the setting **transaction-local**, so a pooled connection never carries a tenant into the next request. Session-level `SET` is never used for these settings.
- **Fail closed.** With neither setting present, the policy matches no row: a query that runs outside a `TenantTx` sees nothing and cannot insert.
- **System scope.** A few operations must run before a tenant is known or across tenants:
  - looking up a session by token hash;
  - looking up an API key by key ID;
  - looking up a user by organization slug and email at sign-in;
  - creating an organization and its first admin;
  - deleting expired sessions and expired rate-limit windows.

  They run in a `SystemTx`, which sets `talvoro.system_access = 'on'` for its transaction only. `SystemTx` has a `pub(crate)` constructor in `ats-core`. Each system-scope operation is a named function in `ats-core` (for example `auth::sessions::find_by_token_hash`), and API handlers and workers call those functions; they can never open a `SystemTx` themselves. Adding one is a reviewed change to `ats-core`.
- **What this protects against.** Row-level security protects against the bug we expect: a query that is missing its tenant filter or uses the wrong ID. It does not protect against SQL injection or a compromised API process, which could set the same settings. Bind parameters (SQLx) are the defence against injection.
- **The database role must not bypass policies.** Superusers and roles with `BYPASSRLS` skip every policy silently. At startup the API checks `rolsuper` and `rolbypassrls` for `current_user` and **refuses to start** if either is true, unless `DATABASE_ALLOW_RLS_BYPASS=true` is set; with that override it logs a warning on every start. CI must therefore connect as a non-superuser role with `CREATEDB` (the role the local test environment already uses). Today CI uses the PostgreSQL image's superuser, so the first ATS-001 slice changes `.github/workflows/ci.yml` to create and use such a role. That change needs CODEOWNERS review.
- **A schema test keeps the rule true for later epics.** One integration test lists every table in the `public` schema that has an `organization_id` column and fails unless it has row-level security enabled and forced and a `tenant_isolation` policy. The only exemptions are in an explicit list in that test (see the LLM metering tables below).

**Business units are scoped in the application only.** A user's access to business units depends on role assignments (section 2), which change at run time and are awkward to express in policies. `AuthContext` carries the set of business units the caller may act in (all of them for an organization-wide role). The active business unit comes from the `X-Talvoro-Business-Unit` request header (the `BusinessUnitSwitcher` sets it) and must belong to that set. Repository functions for business-unit-owned data take a `BusinessUnitScope` (`All` or a set of IDs) from `AuthContext`.

**Errors.**

- A missing, expired, or invalid credential returns `401` (`urn:talvoro:problem:unauthenticated`).
- A resource in **another organization** returns `404`, exactly like a resource that does not exist. Row-level security produces this naturally, and it reveals nothing about other tenants.
- Inside the caller's organization, a missing permission or an ungranted business unit returns `403` (`urn:talvoro:problem:forbidden`).

**LLM metering tables.** ATS-000's `llm_token_budgets`, `llm_token_budget_overrides`, `llm_rate_windows`, and `llm_usage_records` get a foreign key to `organizations(id)` with `ON DELETE CASCADE` in an ATS-001 migration. That migration first deletes rows whose `organization_id` matches no organization; only test and development data can exist before ATS-001. These tables stay **exempt from row-level security**. Only the LLM gateway writes them, with the organization from its call context; they hold no prompt or candidate text; and the cleanup job reads them across tenants. Any future screen that reads them for a tenant goes through a `TenantTx` and filters by `organization_id` like any other query.

**Background jobs.** An Underway job payload that touches tenant data carries the `organization_id` of the `AuthContext` that enqueued it. The job opens its `TenantTx` from that ID. Jobs that span tenants call system-scope functions in `ats-core`.

### 2. Users belong to one organization; sign-in names the organization

- `users.organization_id` is `NOT NULL`. Email is unique **per organization** (`UNIQUE (organization_id, lower(email))`), not globally. A person who works for two organizations has two accounts. A global email index would reveal, across tenants, that an address is registered.
- `organizations.slug` is globally unique (`[a-z0-9-]`, 3 to 63 characters). Sign-in takes the organization slug, email, and password. The frontend may remember the last slug used on the device.
- Role assignments are rows of `(user_id, organization_id, business_unit_id NULL, role)`; a `NULL` business unit means organization-wide. The roles and their permissions are defined in `docs/specs/multi-tenant-workspaces.md`. In code, permissions are a Rust enum, and handlers check them with `ctx.require(Permission::…)`.
- Passwords are hashed with **Argon2id** (`argon2` crate, RustCrypto, MIT/Apache-2.0) using OWASP's parameters (19 MiB memory, 2 iterations, parallelism 1). They are stored as PHC strings and rehashed at the next sign-in when the parameters change. When the organization or user does not exist, sign-in still verifies against a fixed dummy hash, so response time does not reveal which accounts exist. Every sign-in failure returns the same error.
- **Login rate limiting** uses PostgreSQL counters in fixed windows, the same pattern as the LLM rate windows, so the limit holds across API processes and restarts. Failed attempts are counted per `(organization slug, email)` (stored as a SHA-256 hash, never in clear) and per client IP. Exceeding either limit returns `429` with `Retry-After`. The client IP is read from `X-Forwarded-For` only when `TRUSTED_PROXY_HOPS` is configured; otherwise it is the socket address. The specification sets the limits.

### 3. Browser sessions are server-side, stored in PostgreSQL

- At sign-in the API creates a session token of 32 bytes from the operating system's random source and sends it in a cookie: `HttpOnly`, `Secure`, `SameSite=Lax`, `Path=/`, no `Domain`, named `__Host-talvoro_session`. The `sessions` table stores only the SHA-256 hash of the token, with the user, the organization, the creation time, an idle expiry, and an absolute expiry. It stores no IP address or user agent.
- A plain SHA-256 is enough for a 256-bit random token: it cannot be brute-forced, and a slow hash on every request would add latency for nothing. Hashes are compared by an indexed equality lookup, never by a byte-by-byte comparison in Rust.
- **Expiry:** an idle timeout and an absolute lifetime, both configurable (`SESSION_IDLE_TIMEOUT`, `SESSION_MAX_AGE`). The specification sets the defaults. To avoid a write on every request, the idle expiry is extended at most once per minute.
- Every sign-in creates a new token, so a fixated token is useless. Sign-out deletes the row and clears the cookie. A password change, a password reset, or deactivating a user deletes every session of that user. A periodic Underway job deletes expired rows.
- **CSRF.** For cookie-authenticated `POST`, `PUT`, `PATCH`, and `DELETE` requests, the API requires an `Origin` header equal to the configured `PUBLIC_ORIGIN`, and rejects the request when the header is missing or different. The sign-in endpoint applies the same check, which blocks login CSRF. Requests authenticated with a Bearer API key are exempt, because browsers never attach those automatically.
- **One origin.** The SPA and the API are served from the same origin: in production a reverse proxy routes the API paths to the API, and in development and E2E the Vite server and the E2E static server do the same. The API sends no CORS headers. The first ATS-001 slice adds that proxying to the E2E static server.
- Browsers treat `http://localhost` and `http://127.0.0.1` as secure contexts and accept `Secure` cookies there, so development and E2E need no exception to the cookie attributes. If the first slice proves otherwise for the pinned Playwright browsers, it raises the question before weakening any attribute.

### 4. API keys: an identifiable prefix, a public key ID, and a hashed secret

- **Format:** `tlv_<key_id>_<secret>`.
  - `key_id`: 10 random bytes as 16 lowercase base32 characters (RFC 4648, no padding). Public; safe in logs and on screen.
  - `secret`: 32 random bytes as 52 lowercase base32 characters.
  - So every key matches `tlv_[a-z2-7]{16}_[a-z2-7]{52}`. The fixed prefix lets secret scanners and our own log redaction recognize a leaked key.
- **Storage:** `api_keys` stores `key_id` (unique), the SHA-256 of the secret, the organization, an optional business unit, the role the key acts with, its name, its creator, `created_at`, an optional `expires_at`, `revoked_at`, and `last_used_at` (updated at most once per minute). The full key is shown once, at creation, and never stored or logged.
- **Verification:** look up the row by `key_id` in system scope, then compare the SHA-256 of the presented secret with the stored hash in constant time (`subtle`, already in the dependency tree). A key that is unknown, revoked, expired, or mismatched gets the same `401`.
- **Use:** only in `Authorization: Bearer <key>`, never in a query string. A key acts as an organization-level service principal with the role chosen at creation, which may not exceed its creator's role. It is not a user session, and it survives its creator's sign-out but not the creator's deactivation.
- No pepper (server-side HMAC key). With 256-bit secrets it adds key management without adding security.

### 5. Community/Enterprise split: extension traits in `ats-core`, implementations in `ats-ee`

- **Community Edition (AGPL-3.0):** organizations, business units (including `country_code`, `is_external_client`, `branding_config`), users, roles and role assignments, password sign-in, sessions, API keys, login rate limiting, the `CountryPack` trait and the `US`, `EU`, and `BR` packs.
- **Enterprise Edition (`crates/ats-ee`, commercial):** SAML and OIDC Single Sign-On, custom white-label domains, and PII masking for users of external-client business units.
- **How they meet.** `ats-core` defines the extension traits and an `Extensions` value that holds one implementation of each:
  - `SsoProvider`: starts an SSO sign-in for an organization and turns the identity provider's response into a verified identity. The Community implementation reports that SSO is not available.
  - `PiiPolicy`: decides, for an `AuthContext`, which candidate PII fields a response must mask. The Community implementation masks nothing.

  `Extensions::community()` is the default. `ats-ee` exports a function that builds the Enterprise `Extensions`. The API binary's entry point (`crates/ats-api/src/main.rs`) is the **only** place that names `ats_ee`, behind `#[cfg(feature = "enterprise")]`, exactly as it does on `main` today. No library code in `ats-core`, `ats-api`, `ats-workers`, or `frontend/` refers to Enterprise code.
- **One API contract for both editions.** The SSO routes exist in both builds and appear in the single committed OpenAPI document. In the Community Edition they return `404` (`urn:talvoro:problem:edition-feature-unavailable`). The frontend therefore has one generated client and hides Enterprise features based on an edition flag the API reports.
- **External-client users are Enterprise-only.** The Community Edition stores `is_external_client` but refuses to grant the external-client role, so a Community build never shows unmasked PII to an external client. With that rule, the CE vs EE parity test compares the two builds on every request made by a non-external-client user, and they must return identical responses.
- **Masking happens at the response boundary.** Handlers pass response DTOs that carry candidate PII through `PiiPolicy` before serializing them. Logs never contain PII in either edition (REL-08).
- **Dependencies for Single Sign-On.** OIDC can use crates that run on `reqwest` with rustls. Most Rust SAML crates bind `libxml2`/`xmlsec` and OpenSSL, which our TLS policy forbids. The SAML library is chosen in the SSO ticket and confirmed against `deny.toml` before it lands; a library whose licence or native dependencies are unclear is escalated first.

## Considered options

- **Application-level scoping only.** Simpler, with no extra round trip and no settings to manage. Rejected as the only layer: a single missing `WHERE organization_id = …` in any of the dozens of later epics leaks data, and reviews and tests do not catch every such query. Row-level security turns that bug into an empty result.
- **Row-level security only** (no explicit filters in queries). Rejected: queries that skip the tenant filter cannot use the `(organization_id, …)` indexes as well, and correctness would then depend entirely on the database role being configured right. Keeping both layers means each covers the other's failure.
- **A schema or a database per tenant.** Strongest isolation, but migrations, connection pools, and cross-tenant operations multiply with the number of customers. Rejected for a product that must also run as a small self-hosted install.
- **A second database role (for example `NOLOGIN BYPASSRLS`) for system scope**, reached through `SECURITY DEFINER` functions. It is stricter than a session setting, but creating a `BYPASSRLS` role needs a superuser. Every self-hosted install and every test environment would need that extra setup. Rejected for now; the `pub(crate)` constructor gives the same reviewable boundary inside the code. We can revisit this if a later threat model needs it.
- **Signed (stateless) session cookies.** No session table and no lookup per request. Rejected: they cannot be revoked before they expire, so sign-out, "sign out everywhere", and deactivating a user would not take effect at once, and rotating the signing key would sign everyone out. One indexed lookup per request is cheap.
- **Argon2id for API key secrets.** Rejected: it would add tens of milliseconds and 19 MiB of memory to every API request, and it adds nothing for a 256-bit random secret.
- **Globally unique email.** It would make sign-in one field shorter. Rejected: it couples tenants (an address registered by one organization cannot join another without a second email) and reveals across tenants that an address is registered.

## Consequences

- Every request that touches tenant data runs in a transaction, which costs one extra statement (`set_config`). Handlers that only read one row pay it too.
- The deployment documentation must say that the database role is a non-superuser without `BYPASSRLS`. A self-hosted install that connects as `postgres` will not start until it either creates such a role or sets `DATABASE_ALLOW_RLS_BYPASS=true` and accepts the warning.
- CI changes its PostgreSQL role, which touches `.github/` and needs CODEOWNERS review.
- Every later epic that adds a table with `organization_id` must add the policy; the schema test fails until it does.
- Sign-in asks for an organization slug. This is the main user-facing cost of per-organization accounts.
- `CLAUDE.md` says Community crates never import `ats-ee`. This ADR reads that rule as "no Community library code", and it records the binary entry point's `#[cfg(feature = "enterprise")]` composition as the single, already-existing exception.
