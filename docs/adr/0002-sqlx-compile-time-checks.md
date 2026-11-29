---
status: accepted
---

# SQLx compile-time checks run offline against a committed `.sqlx/` cache

SQLx's `query!` / `query_as!` / `query_scalar!` macros check every SQL statement against a real PostgreSQL schema at compile time. They can do this **online** (each build connects to the database in `DATABASE_URL`) or **offline** (each build reads query metadata from a committed `.sqlx/` directory that `cargo sqlx prepare` generated). We build **offline by default everywhere** and let CI prove the cache matches the migrations on every pull request. Contributors, Docker images and release builds then compile without a database, and schema drift still fails CI instead of failing someone else's build later.

## Decision

1. **Commit `.sqlx/` at the workspace root.** Generate it with:

   ```bash
   cargo sqlx prepare --workspace -- --all-targets --all-features
   ```

   - `--workspace` writes one cache for all crates.
   - `--all-targets` includes queries in tests, examples and benches.
   - `--all-features` includes queries behind the `enterprise` feature. A Community Edition build (`--no-default-features`) reads only the entries it needs, so one cache serves both editions.

2. **Offline is the default, through `.cargo/config.toml`:**

   ```toml
   [env]
   SQLX_OFFLINE = "true"
   ```

   This matters because CI and every local test environment export `DATABASE_URL` for the integration tests. Without this default, the macros would silently go online in all of those places, and the committed cache would only be exercised by the builds that have no database: contributors, Docker and releases, the builds least able to diagnose a stale cache. Cargo's `[env]` does not override a variable already set in the shell, so an engineer writing new queries runs `SQLX_OFFLINE=false cargo check` (or just `cargo sqlx prepare`, which sets it itself).

3. **CI fails on drift.** One CI job, with the PostgreSQL 17 + pgvector service it already has:

   ```bash
   cargo sqlx migrate run --source migrations
   cargo sqlx prepare --workspace --check -- --all-targets --all-features
   ```

   If the pinned `sqlx-cli` version does not report stale (orphaned) cache files, the job instead regenerates the cache and requires `git status --porcelain -- .sqlx` to be empty. Either way, a pull request fails when a query was added or changed without regenerating the cache, or when a migration changed a type the cache recorded. The latter matters for branch updates: merging `main` into a branch can bring in a migration that invalidates the branch's cache with no textual conflict, and CI on the merged commit catches it.

4. **`sqlx-cli` is pinned to the same minor version as the `sqlx` crate** and installed with `--locked` in CI (`--no-default-features --features rustls,postgres`). It is a build tool, not a linked dependency, but a version mismatch produces cache files the macros cannot read.

5. **The `sqlx` crate uses native TLS roots.** Enable `tls-rustls-ring-native-roots`, not the default `tls-rustls` (which pulls `webpki-roots`, licensed `CDLA-Permissive-2.0`, not in `deny.toml`'s allow list). `deny.toml` does not change. `sqlx-cli` is a CI build tool outside our `Cargo.lock`, so its own TLS feature does not affect the license check.

6. **Runtime database access is unchanged.** `sqlx::migrate!("../../migrations")` embeds migrations at compile time and needs no database. Integration tests (`#[sqlx::test]` or explicit pools) still read `DATABASE_URL` / `TEST_DATABASE_URL` at **run** time; offline mode affects only macro expansion.

## Rules for code that uses the macros

- Prefer the checked macros (`query!`, `query_as!`, `query_scalar!`) for static SQL. Use the unchecked functions (`sqlx::query`, `query_as`) only for SQL that is genuinely dynamic (for example, a filter builder), and cover that code with an integration test.
- Columns whose types SQLx cannot infer, such as `vector` (pgvector) or custom enums, use explicit type overrides in the query (`embedding AS "embedding: Vector"`), so the cache records the Rust type.
- A pull request that adds or changes a query or a migration includes the regenerated `.sqlx/` files in the same commit. Reviewers treat the `.sqlx/` diff as generated output.
- The macros do not enforce tenant isolation. Every query on a tenant-owned table still filters by `organization_id` (`RELIABILITY_CHECKLIST.yaml`, REL-01).

## Considered options

- **Online only.** Every build needs `DATABASE_URL` pointing at a database migrated to the branch's schema. CI already provides one, so CI alone would work, but every contributor, `docker build` and release pipeline would need a running, migrated PostgreSQL 17 with pgvector just to compile. Rejected: it makes the open-source build hostile and turns Docker builds into multi-service orchestrations.
- **Unchecked queries only** (`sqlx::query` with no macros). No cache and no database at build time, but every type and column error moves from compile time to run time. Rejected: we would lose the main reason for choosing SQLx.
- **Offline without the `.cargo/config.toml` default** (offline only where `DATABASE_URL` is absent). Rejected for the reason in decision 2: the cache would go untested in exactly the environments that have a database.

## Consequences

- `.sqlx/` contains the SQL text of every checked query, including Enterprise queries. That SQL is already in the repository's source, so this exposes nothing new. The files are generated metadata and carry no license of their own beyond the crates they describe.
- Adding a query has one extra step (`cargo sqlx prepare`). CI tells the author exactly when it was forgotten.
- The CI drift job adds one build of the workspace with all features. It runs in parallel with the existing jobs.

