# Talvoro E2E Feature Map

| Ticket | Feature | E2E Spec | Status |
| :--- | :--- | :--- | :--- |
| ATS-000 | Repository Open-Core Scaffold & CI Parity | CI (`rust-ce-check` + `rust-ee-check`) | Active |
| ATS-000 S1 | Database base, health endpoints, and Problem Details | `cargo test -p ats-core -p ats-api -p ats-workers` (db, health, problem details, noop job) | Planned |
| ATS-000 S2 | OpenAPI 3.1 document: `ats-api openapi`, `GET /openapi.json`, committed `openapi/openapi.json` with a drift check | `cargo test -p ats-api` (openapi drift and coverage) | Planned |
| ATS-000 S4 | LLM gateway core: fake provider, untrusted-input sanitization and delimiting, structured output with one repair attempt, per-organization rate and token budget guardrails in PostgreSQL, usage records, credential resolvers, embeddings interface | `cargo test -p ats-core` (gateway proptests, guardrails, fake provider) | Planned |
| ATS-000 S5 | Real LLM provider adapters (OpenAI-compatible, Anthropic, Gemini, Ollama) with native structured output, embeddings, and `LLM_PROVIDER` adapter selection at startup | `cargo test -p ats-core` (provider contract fixtures) | Planned |
| ATS-000 S6 | Transactional email: header-injection-proof types, `SmtpSender` (rustls with native roots), `ResendSender` with contract fixtures, `RecordingEmailSender`, `EMAIL_BACKEND` selection at startup, and the Mailpit harness | `cargo test -p ats-core` (email, Mailpit integration, Resend fixtures) | Planned |
| FE-001 (slice 1) | Branded app shell: sidebar, header, breadcrumb, theme toggle, locale switcher (`en-US` / `pt-BR`), Overview, not-found page | `frontend/e2e/app-shell.spec.ts` | Planned |
| FE-001 (slice 2) | Workspace and settings route shells (`/jobs`, `/candidates`, `/pipeline`, `/interviews`, `/inbox`, `/documents`, `/settings` redirect, `/settings/team`, `/settings/roles`) with empty states, settings sub-nav, and the `Cmd+K` / `Ctrl+K` command palette | `frontend/e2e/workspace-routes.spec.ts` | Planned |
| FE-001 (slice 3) | Auth layout and form shells (`/auth/sign-in`, `/auth/sign-up`, `/auth/forgot-password`) with translated validation and no network calls; typed API client and the React Query provider (no API request on any route) | `frontend/e2e/auth-shells.spec.ts` | Planned |
| ATS-000 S7 | Generated API types: `pnpm --dir frontend generate:api` (`openapi-typescript`) with a drift check, the API client typed by them (`openapi-fetch`), Problem Details as a typed `ApiError` with `trace_id`, and the app shell's `/readyz` readiness probe | `frontend/e2e/api-client.spec.ts` | Planned |
