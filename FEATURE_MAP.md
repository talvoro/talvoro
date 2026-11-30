# Talvoro E2E Feature Map

| Ticket | Feature | E2E Spec | Status |
| :--- | :--- | :--- | :--- |
| ATS-000 | Repository Open-Core Scaffold & CI Parity | CI (`rust-ce-check` + `rust-ee-check`) | Active |
| ATS-000 S1 | Database base, health endpoints, and Problem Details | `cargo test -p ats-core -p ats-api -p ats-workers` (db, health, problem details, noop job) | Planned |
| FE-001 (slice 1) | Branded app shell: sidebar, header, breadcrumb, theme toggle, locale switcher (`en-US` / `pt-BR`), Overview, not-found page | `frontend/e2e/app-shell.spec.ts` | Planned |
| FE-001 (slice 2) | Workspace and settings route shells (`/jobs`, `/candidates`, `/pipeline`, `/interviews`, `/inbox`, `/documents`, `/settings` redirect, `/settings/team`, `/settings/roles`) with empty states, settings sub-nav, and the `Cmd+K` / `Ctrl+K` command palette | `frontend/e2e/workspace-routes.spec.ts` | Planned |
