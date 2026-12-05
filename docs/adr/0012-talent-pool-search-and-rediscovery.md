---
status: proposed
---

# Talent pool search and rediscovery: one profile table, one fusion statement, and consent decided in SQL

A recruiter must find a past candidate by meaning and by words, in one ranked list, and Talvoro must never show a candidate who has not agreed to be kept for future roles and to AI processing. The ranking must be the same as an independent in-memory computation, each page must leave the audit record the candidate is owed, and a job that opens must suggest up to 20 people with no human step and no leak.

This ADR answers decisions C1 to C9 of `docs/specs/talent-pool-search-and-rediscovery.md` §11.2: the profile and its full-text side (section 1, C1), the vector index (section 2, C2), the fusion statement and its pages (section 3, C3), the proofs (section 4, C4), consent for two purposes (section 5, C5), rediscovery and the AI audit rows (section 6, C6), the fake provider (section 7, C7), the guardrail on queries (section 8, C8), and skill keys (section 9, C9). Section 10 lists the settings, jobs and metrics, and section 11 says what each slice takes from this ADR. The spec owns the product behaviour, the data model and the contracts, and follows this ADR where a contract depends on it. ADR 0003 (`TenantTx`, `SystemTx`), ADR 0004 (consent, the AI audit chain, erasure), ADR 0007 §1 (the guarded transaction, `lock_timeout`), ADR 0008 §3 (the lock order) and ADR 0009 §5 (the sealed cursor) apply unchanged.

## Rules that hold in every section

- **A candidate's contact is optional, and it is read, never copied.** `candidates.email` is nullable (ADR 0010; the spec amendment of PR #94 and the consent spec revision 7). No slice assumes an e-mail. Every result item takes `full_name` and the contact keys (`email`, `phone`, `linkedin_url`, each nullable) from `candidates` at request time, through `PiiMasker`. No contact field is copied into `talent_profiles`, a search document, an embedding text, a cache, a justification, a cursor or an audit payload, and no order or tie-break uses one. A null e-mail is not a reason to hide, skip or rank a candidate lower. What the index and the embedding exclude (identity keys, number runs) is decided in one function, `ats_core::talent::sanitize` (section 1), so a later spec revision changes one place.
- **Consent is decided where the rows are read.** A candidate is in the pool only while both consents are active at the request's instant (section 5). A stored flag never decides it.
- **No recruiter text is stored** except as a digest (spec §4). The statements below take it as bind parameters only.
- **Business-unit scope.** Every table and cache of this epic is owned by one business unit, under forced row-level security, and every query carries the `/*tenant*/` filter and the unit (REL-01).

## Decision

### 1. The profile and its full-text side (C1)

**The row.** `talent_profiles` is the spec's §5.1 table with one technical column, `index_version smallint NOT NULL`, which is part of `built_from_digest` (below). It is unique per `(organization_id, business_unit_id, candidate_id)` and has these indexes:

| Index | Definition | Serves |
| :--- | :--- | :--- |
| `talent_profiles_unit_idx` | btree `(organization_id, business_unit_id, experience_months DESC, candidate_id)` | the unit scan and the filter-only order |
| `talent_profiles_search_idx` | `GIN (search_document)` | the text branch |
| `talent_profiles_skills_idx` | `GIN (skill_keys)` (section 9) | the skill chips |

**What is indexed and embedded is one function.** `ats_core::talent::sanitize::profile(parse, candidate_locale) -> ProfileInputs` is the only place that turns the latest parse into the four strings the document is built from (skills, position titles, employers, `source_text`), the embedded profile text (spec §6.2: no name, contact, employer or school) and the skill names. It removes everything the spec says an index or an embedding must not hold (identity keys, number runs, contact fragments). `source_text` is cut to its first 100,000 characters (`SOURCE_TEXT_INDEX_CHARS`), which keeps one `tsvector` far below its 1 MiB limit. A rule added by a spec revision changes this function and bumps `INDEX_VERSION` (below), nothing else.

**The text configuration** is `TextConfig::for_locale`: `portuguese` for a locale that starts with `pt`, `english` for `en`, else `simple`. It is stored as text with a `CHECK` and cast with `::regconfig` in SQL.

**The document is built by the upsert, from bind parameters.** The Rust job passes `skills_text`, `titles_text`, `employers_text` and `source_text`, and the statement computes

```sql
setweight(to_tsvector($cfg::regconfig, $skills_text),    'A') ||
setweight(to_tsvector($cfg::regconfig, $titles_text),    'B') ||
setweight(to_tsvector($cfg::regconfig, $employers_text), 'C') ||
setweight(to_tsvector($cfg::regconfig, $source_text),    'D')
```

so PostgreSQL's own parser and dictionaries are the system under test, and Rust never reimplements stemming.

**Refresh triggers: one function, called inside the writers.** `ats_core::talent::enqueue_refresh(tx, candidate_id)` enqueues `refresh_talent_profile_job` with `enqueue_using` in the caller's transaction. It is called by the function that writes the data, never by a route handler, so no caller can forget it:

1. the commit of a successful resume parse (ATS-006 §6.1 step 5);
2. the portal's consent writer, on a grant of `ai_scoring` or `talent_pool`;
3. the one function of `ats_core::candidates` that writes `country_code`, `postal_code` or `locale`. The spec lists the first two; **`locale` is a third input**, because it selects `text_config`, so a change of it is a trigger too.

Job preferences are not a trigger (spec §6.1). A test lists every writer of the three sources above and asserts that each leaves one queued job when it commits and none when it rolls back, the way ADR 0009 §3 checks its outbox.

**The job.** Its payload holds IDs and a counter, `{ organization_id, candidate_id, attempt }`, never text. It follows spec §6.1 in three steps with the guard of section 5. The specifics this ADR fixes:

- **No de-duplication.** Underway's concurrency key belongs to the task type, not to one input, so it cannot de-duplicate per candidate. Duplicates are harmless: step (a) computes `built_from_digest`, and with unchanged inputs, grants and embedding nothing is written and no provider is called.
- **The digest** is SHA-256 over a versioned, length-prefixed encoding (the helper of `ai_audit::chain::canonical_inputs`) of `INDEX_VERSION`, `text_config`, the four document strings, the skill keys, the embedded text, the country, the coordinates and `location_source`, and the latest parse ID. `INDEX_VERSION` is a constant in `ats_core::talent` that a change of weights, configuration, sanitizing or skill keys raises.
- **Stale or contended refresh.** "Discard and re-enqueue" (spec §6.1 step (c)) increments `attempt`. At `attempt = 3` the job ends without a write and the repair sweep below picks the candidate up, so a candidate who changes all the time cannot keep a worker busy for ever.
- **Not in the pool is not an event.** When the guard of step (a) refuses either purpose, the job ends at once, writes no `ai.skipped_no_consent` row and does not retry: the trigger of a parse fires for every candidate, and the absence of a profile is the record. A provider failure (unsupported, not configured, error) stores the profile without an embedding (spec §6.1 step 4) and is not retried by Underway; the repair sweep retries it.
- **Retries** of a database or transient error: Underway's retry policy with 5 attempts and a 30-second exponential backoff. Every step error has fixed text and carries no candidate data.

**Backfill and repair.** Two jobs, both idempotent:

- `backfill_talent_profiles_job` pages the organization's candidates by ID (keyset, 200 per batch), enqueues one refresh per candidate who is in the pool with a `succeeded` parse, and re-enqueues itself with a 30-second delay (`To::delay_for`), so a large organization starts at most 24,000 refreshes an hour. The marker is `talent_index_state (organization_id PRIMARY KEY, index_version smallint, backfilled_at timestamptz)`, under row-level security by organization. At startup, in system scope, the API and the worker enqueue the backfill for every organization whose row is missing or whose `index_version` is below `INDEX_VERSION`, and the last batch sets it. Reads never wait for it.
- `talent.maintenance_sweep` (a daily Underway schedule, 03:30 UTC, after the privacy sweep) enqueues `talent.maintain_organization` per organization that has profiles. That job (a) enqueues up to `TALENT_REPAIR_BATCH` (default 2,000) refreshes, oldest first, for profiles that have no embedding of the organization's current model and dimensions (a failed call, a missing capability, or a changed model), and (b) deletes cache rows (section 2). A model change therefore re-embeds a pool at that daily rate while full text keeps working. This is a stated v1 limit.

**The full-text query (spec §6.2).** One SQL function builds an OR of the stemmed lexemes of a text under a configuration, with no parser pass over them:

```sql
CREATE FUNCTION talvoro_or_tsquery(cfg regconfig, q text) RETURNS tsquery
LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
  SELECT (SELECT string_agg('''' || replace(l, '''', '''''') || '''', ' | ')
          FROM unnest(tsvector_to_array(to_tsvector(cfg, q))) AS l)::tsquery
$$;
```

The cast `::tsquery` of quoted lexemes does no normalization, so a lexeme such as `well-known` is matched as it is stored. The input is the semantic text and every skill chip's name, separated by newlines. The statement computes it three times, for `english`, `portuguese` and `simple`, and the match is the spec's

```sql
(p.text_config = 'english'    AND p.search_document @@ q_en) OR
(p.text_config = 'portuguese' AND p.search_document @@ q_pt) OR
(p.text_config = 'simple'     AND p.search_document @@ q_simple)
```

A text with no lexemes (only stop words) gives `NULL` for a configuration, and the text branch does not exist when all three are `NULL`. On PostgreSQL 17 with `pgvector` 0.8.7 the planner serves the three arms with a `BitmapOr` of scans of the one GIN index, and the configuration is a filter on the rows it returns (checked on a 30,000-row pool); a plan-shape test (section 4) keeps it that way.

**The rank.** `ts_rank_cd(TEXT_RANK_WEIGHTS, search_document, q_of_its_config, TEXT_RANK_NORMALIZATION)` with `TEXT_RANK_WEIGHTS = {0.1, 0.2, 0.4, 1.0}` (the explicit weights for `D`, `C`, `B`, `A`, so a server default cannot change them) and `TEXT_RANK_NORMALIZATION = 33`, which is `1 | 32`: **1** divides the rank by 1 plus the logarithm of the document length, because `source_text` varies by an order of magnitude between resumes and without it a long resume wins by repetition, and **32** scales the rank into `[0, 1)`. The spec assumed 32 alone. The rank is never stored, so the constants can change without a migration. A committed fixture pool (six resumes of different lengths) pins one property: a short resume whose skills match outranks a long resume with the same words in its body. The order is rank descending, then `candidate_id`.

### 2. Vectors and the index (C2)

**The table.** `talent_profile_embeddings` is spec §5.2 with `embedding vector NOT NULL` (no typmod, ATS-006 A4) and these checks: `dimensions BETWEEN 1 AND 16000`, `vector_dims(embedding) = dimensions` (a row whose stored size and declared size differ cannot exist, so a cast in an index expression cannot fail), and `model` of 1 to 200 characters. `config_digest text NOT NULL` is the digest of the organization's embedding configuration when the row was written (the **configuration digest**, below). Primary key `(talent_profile_id, model)`, `ON DELETE CASCADE` from the profile, and a btree on `(organization_id, business_unit_id, config_digest, dimensions)` for the eligible count below and the exact path.

**The configuration digest.** `ats_core::talent::embedding_config_digest(provider, model, dimensions)` is the SHA-256 of `talvoro.embedding-config.v1` and the three values, length-prefixed (the helper of `ai_audit::chain::canonical_inputs`). It is computed in one function, from the organization's embedding configuration (ATS-006), and used by the refresh job (it writes `config_digest`), by the query cache and by the semantic branch, which compares only embeddings whose `config_digest` equals the one of the request. A provider swapped under the same model label, or a changed dimension, gives a new digest, so a vector of the old space is never compared with a query of the new one.

**The indexes are dedicated to one scope.** One HNSW graph over the whole table would hold the vectors of every organization, unit and configuration of the same dimension. Those vectors steer the traversal and use the scan budget of a search of another scope, so a recruiter's order, path and latency could change when only vectors outside their scope change. So a graph holds the rows of **one (organization, unit, configuration digest, dimensions)** and nothing else. The worker builds it for a registered scope; the literals come from the registry row (parsed UUIDs, a hex digest, an integer), never from an input:

```sql
CREATE INDEX CONCURRENTLY talent_hnsw_<registry id, hex> ON talent_profile_embeddings
  USING hnsw ((embedding::vector(768)) vector_cosine_ops)
  WITH (m = 16, ef_construction = 64)
  WHERE organization_id = '<uuid>' AND business_unit_id = '<uuid>'
    AND config_digest = '<digest>' AND dimensions = 768;
-- the same with vector(1024) and vector(1536); halfvec(3072) / halfvec_cosine_ops for 3072
```

`pgvector` indexes at most 2,000 dimensions of `vector` and 4,000 of `halfvec`, so 3,072 uses `halfvec`. Any other dimension has no index and is always ordered exactly. The registry is `talent_hnsw_indexes (id, organization_id, business_unit_id, config_digest, dimensions, state, created_at)` with `state` in `building`, `ready`, `dropping`, unique over the scope. `talent.maintain_organization` (and the end of a backfill) counts the **eligible** embeddings of each scope (`SELECT count(*) FROM (SELECT 1 FROM talent_profile_embeddings e JOIN talent_profiles p ON p.id = e.talent_profile_id WHERE <scope> AND talvoro_consent_active(…both purposes…) LIMIT 20001) c`, so a withdrawn or expired profile is not counted) and registers a scope above `EXACT_SCAN_LIMIT = 20,000`. A `talent_hnsw_index_job { registry_id }` runs the `CREATE INDEX CONCURRENTLY` on its own connection, outside a transaction, and sets `ready` afterwards; a scope that falls under half the limit, a configuration digest that is no longer the organization's, or a deleted unit sets `dropping` and the job runs `DROP INDEX CONCURRENTLY`. At most `TALENT_DEDICATED_INDEX_MAX` (default 50) scopes hold an index in a deployment, and the others stay exact. With `plan_cache_mode = 'force_custom_plan'` (section 3) the organization and unit parameters are constants at planning time, which is what lets the planner match the partial predicate; S1's plan-shape test proves it. The migration of S1 first checks that the installed `pgvector` is at least 0.8.0 (iterative scans) and fails with a fixed message otherwise; CI's image is pinned by digest, and raising it is a CI change for the human `CODEOWNERS`.

**Two forms of the semantic branch** (section 3 shows where they sit in the statement):

- **Exact form.** The distance is `e.embedding <=> $query::vector`, with no cast, so it cannot match an index expression and the planner cannot use HNSW; the branch is a join of the embeddings to the eligible profiles, free to choose any plan, and exact. It is used for every scope that has no `ready` registry row (a scope up to `EXACT_SCAN_LIMIT = 20,000` eligible embeddings, the same number as `hnsw.max_scan_tuples`, or one not yet built), for a dimension with no index, for a unit with a **pending purge** (below), as the repair of a short indexed branch, and for the parity run (section 4). Its cost grows with the eligible set, not with the table: about 0.4 seconds at 300,000 small vectors in the measurement above, and `statement_timeout` answers a slower one with the retryable `503`, so an index missing for a while is a latency cost and never a wrong answer.
- **Pending purge.** `talent_purge_pending (candidate_id PRIMARY KEY, organization_id, business_unit_id)` gets a row in the transaction that enqueues `purge_talent_data_job` (a withdrawal, a recorded expiry, a scheduled erasure) and loses it in the purge transaction. While the unit has a row (an indexed existence check on `(organization_id, business_unit_id)`), the indexed form is not used, because the graph still holds the vector of a candidate who is no longer eligible. One residual stays and is stated: an expiry that the sweeper has not recorded yet leaves a vector in its own unit's graph for at most one sweep period. It can change the order among approximate neighbours of that unit only, shows nothing of the candidate, and is visible only to recruiters of the same unit.
- **Indexed form.** The distance is `e.embedding::vector(768) <=> $query::vector(768)` (or the `halfvec(3072)` expression), the filters of the organization, unit, configuration digest and dimensions are in the scan's own `WHERE` (they also imply the partial index predicate), and the profile's eligibility is a scalar subquery on the same scan: `AND COALESCE((SELECT <eligible> FROM talent_profiles p WHERE p.id = e.talent_profile_id AND <tenant filter>), false)`. A scalar subquery is evaluated per row and cannot be pulled up into a join. With a join to the eligible set, the planner chose a hash join and an exact sort at every selectivity tried (300,000 rows, 75%, 2.5% and 0.1% of them passing); with the subquery and `enable_seqscan = off` it used the index. The gain is not assumed: on that small-vector test (32 dimensions) the index plan took 231 ms against 409 ms, so S1 measures it again at 768 dimensions and 100,000 profiles and reports it in its pull request. Correctness does not depend on which form runs, and if the indexed form is not faster there, the CTO amends this ADR before S1 merges. The form is used only for a scope with a `ready` registry row and no pending purge, in a transaction with `SET LOCAL hnsw.ef_search = 200`, `hnsw.iterative_scan = 'strict_order'`, `hnsw.max_scan_tuples = 20000` (stated, so a server default cannot change it) and `enable_seqscan = off`.

**Truncation is silent, so it is checked.** With a selective filter, an iterative scan stops at `max_scan_tuples` and returns fewer rows than exist (measured on PostgreSQL 17 with `pgvector` 0.8.7: with a filter that 2.5% of the rows pass, the indexed scan returned 137 rows although thousands matched, and with iterative scans off a scan returned 14 of 200 matching rows). The statement returns the size of each branch (section 3), and **when the indexed branch returns fewer than `BRANCH_DEPTH` rows, the page is computed again once in the exact form.** A short exact branch is then the truth. The metric `talent_search_exact_fallback_total` counts it. The recall test (section 4) disables the repair so that it measures the index.

**The query embedding cache** (spec §5.4). The key is `(organization_id, config_digest, text_digest)`, where the text digest is the one of the text as it is embedded, after the sanitizing of section 1, and the row keeps `dimensions` with the vector. A lookup is a short transaction of its own, a miss calls `embed` outside any transaction (ADR 0004 §2), and the insert is `ON CONFLICT DO NOTHING`, which is safe because the key holds the configuration: a stale vector cannot share a key with a fresh one. After a change of provider, model or dimensions the old rows are never read again and `talent.maintain_organization` deletes them with the others unused for 30 days, in batches of 1,000. A hit sets `last_used_at` only when it is older than a day, so a popular query does not write on every search.

**Operations.** `docs/deployment/database.md` gains, in S1: the `pgvector` minimum, `maintenance_work_mem` for building an index, and `REINDEX INDEX CONCURRENTLY` after a mass purge (HNSW does not shrink on delete), and the memory of up to `TALENT_DEDICATED_INDEX_MAX` dedicated graphs, which the operator sizes.

### 3. The fusion statement, its pages and its cursor (C3)

**One template, five texts.** `crates/ats-core/src/talent/search.sql` is a template rendered once at startup into `&'static str` texts (the repository's `tenant_sql` takes static text): the indexed form for 768, 1024, 1536 and 3072, and the exact form. The tokens replaced are a closed set (the cast type and the dimension literal), never an input. The same text serves a search and a rediscovery run: a rediscovery passes `$job_id`, a search passes null. The transaction sets `plan_cache_mode = 'force_custom_plan'`, so a generic plan does not hide a selective filter, and `statement_timeout` (`TALENT_SEARCH_STATEMENT_TIMEOUT_MS`, default 5,000), which answers the same retryable `503` as a lock timeout (ADR 0007 §1).

**The chain of CTEs.**

| CTE | Content |
| :--- | :--- |
| `eligible` | `AS NOT MATERIALIZED`, so each branch inlines it. Profiles of the unit whose two stored grants satisfy `talvoro_consent_active(...)` at `$now` (section 5), that pass every filter of spec §6.3, and for a rediscovery run are not excluded by §6.6 step 3 |
| `sem` | the semantic branch of the chosen form, `row_number()` over `(distance, candidate_id)`, at most `BRANCH_DEPTH` (200) rows, present only with a query embedding of the organization's model |
| `txt` | `ts_rank_cd` as above, `row_number()` over `(rank DESC, candidate_id)`, at most 200 rows, present only with a text query |
| `fused` | `sem FULL JOIN txt`, `rrf = coalesce(1000000000::bigint / (60 + sem.rnk), 0) + coalesce(1000000000::bigint / (60 + txt.rnk), 0)`, and `best = least(sem.rnk, txt.rnk)` (a missing rank is ignored). Integer division of positive `bigint` values is the spec's `floor`; no floating point enters the fusion |
| `ordered` | `(k1, k2, candidate_id)` with `k1 = rrf`, `k2 = best` for a search with a branch, and `k1 = experience_months`, `k2 = 0` over `eligible` when no branch exists (the spec's filter-only order), then `row_number()` as `pos` over `k1 DESC, k2 ASC, candidate_id ASC`, at most `MAX_RESULTS` (200) rows |
| `meta` | `sem_n`, `txt_n` and `total`, always one row |
| final | `meta LEFT JOIN` the rows of `ordered` strictly after the cursor's key, `ORDER BY pos`, `LIMIT $limit + 1`, joined to the embedding for the similarity. It reads no contact and no parse (paging, steps 3 and 4) |

Both the fused and the filter-only order use the same three-part key, so the keyset test is one expression: `k1 < $k1 OR (k1 = $k1 AND (k2 > $k2 OR (k2 = $k2 AND candidate_id > $id)))`. `meta` is left-joined, so an empty result still reports the branch sizes and `total`. `total` is `count(*)` of `ordered`, and `rank` is `pos`, both before the cursor is applied. A skeleton of this chain, with a semantic branch of 200 rows and a text branch of 20, was run on PostgreSQL 17 to check its syntax and shape before this ADR was written.

**The similarity of a result** is recomputed at full precision for the page's rows (`e.embedding <=> $query::vector`), whatever form ran, so the same candidate shows the same per mille in both forms. The per mille function is one Rust function, `similarity_per_mille(distance: f64) -> u16`, used by the server and by the reference alike (section 4), so rounding cannot differ.

**Filters in SQL.** Spec §6.3 is implemented as follows:

- `skills`: `p.skill_keys @> $chip_keys::text[]` (every chip's key, section 9).
- `experience`: the two integer comparisons of the spec.
- `location`: `p.country_code = $country`, and for a radius `talvoro_haversine_km($lat, $lon, p.latitude, p.longitude) <= $radius_km`, where `talvoro_haversine_km` is an `IMMUTABLE PARALLEL SAFE` SQL function with `LEAST(1.0, …)` before the `asin`, the twin of `ats_core::geo::haversine_km` (ATS-006 §6.5). `$radius_km` is computed in Rust (`radius × 1.609344` for `mi`). No bounding-box prefilter is added in v1; it is the first thing to add if a measurement asks for it.
- `compensation` and `contract_types`: the spec's rules, with `desired_pay_min_cents × F(period)` in `bigint` (at most 10¹¹ × 2,080 < 2⁶³).

**Paging.** A page is an **attempt** of one guarded `TenantTx`, in this order:

1. The settings above, then the statement. It returns the page's rows and the lookahead row (`limit + 1`) with their ranks, `total` and the branch sizes, and it takes no row lock. It reads no contact and no parse.
2. The page commit of spec §7.2 on **every row the statement returned, the lookahead row included**: `SELECT … FROM candidates WHERE id = ANY($ids) ORDER BY id FOR SHARE` (ADR 0008 §3: one kind of row, ascending IDs), then the guard of section 5 for every candidate in one batch, which also reads that a candidate's active grants equal the profile's.
3. **If the guard drops any row, the attempt is rolled back whole** and a new attempt starts at step 1 in a fresh `TenantTx`. Nothing of the first attempt survives: not its locks, not its ranks, not its `total`, not its lookahead. The replacement set is then locked in ascending order from nothing, so a transaction never holds a candidate lock while it waits for a lower one. A second pass that kept the first pass's locks could wait on an ADR 0008 bulk move that holds a lower ID and waits for a higher one, which is a cycle even though each statement sorts its IDs. There are at most `PAGE_ATTEMPTS = 3` attempts; a request whose three attempts each drop a row gets the retryable `503` with `Retry-After: 1`, and nothing says why. The response is built only from an attempt whose guard dropped nothing, so no item can show a rank or a `total` that implies a hidden match, and the next-page marker never rests on a row whose consent is gone. A candidate outside the page was eligible at the statement's instant, which is the instant the spec evaluates (§7.2); the SQL predicate and the guard are the same definition (section 5), so the rows no guard sees are decided as the guard would decide them.
4. **Only now** the page's data is read: the contact of the at most 50 items from `candidates` (their rows are already locked) and one query of `resume_parses` by ID (the latest position and the matched skills come from the parse, so `talent_profiles` holds no copy of them), from which the justification is built. A candidate whose consent is lost between the statement and the guard never reaches either reader, which is ADR 0004's proof-before-read rule.
5. The AI audit rows (section 6), with the chain head last.

**The cursor** is the sealed full sort key. `ats_core::cursor::Sealer` seals and opens with `ring::aead::CHACHA20_POLY1305` (`ring` is already a dependency of `ats-core`, so no new crate and no `cargo-deny` change) and a random 96-bit nonce from `ring::rand`. It holds a current key and an optional previous key, which opens and never seals (one hour of rotation, as ADR 0009 §5). ADR 0009's pipeline cursor uses the same type: whichever slice merges first creates `ats_core::cursor`, and the other reuses it, so there is one implementation to review. The plaintext is a version byte, the mode, `k1` and `k2` as big-endian `i64`, and the 16-byte candidate ID. The associated data is the organization, the unit, the user, and the SHA-256 of the canonical filter and canonical semantic text. The key setting is `TALENT_SEARCH_CURSOR_KEY` (32 bytes, base64, required, checked at startup) with an optional `TALENT_SEARCH_CURSOR_KEY_PREVIOUS`. A value that does not open gets `400 malformed-request` and nothing says why. Paging is live and not a snapshot (spec §7.2).

**Rate limits and the organization budget.** The per-user limits of the spec (60 structured and 20 natural-language searches a minute) use the existing windowed counter (`take_window`, `auth/password_reset.rs`), which counts **one use per call**. A page writes up to `limit` audit rows and users add up, so S1 adds the organization budget on a weighted reservation and does not reuse the per-call counter:

- **One atomic operation.** `take_window_weighted(key, start, weight, limit)` is one statement, `INSERT … ON CONFLICT (key, window_start) DO UPDATE SET used = table.used + $weight WHERE table.used + $weight <= $limit RETURNING used`, with the insert guarded the same way for the first use of a window. No read precedes the write, so two API instances, a retry and a restart cannot admit more than the limit. S1 reads the existing `TAKE` statement and generalizes it, so `take_window` is the weight-1 case of the same text and there is one implementation.
- **One budget for the chain.** The key is the organization and the setting is `TALENT_AI_AUDIT_ENTRIES_PER_MINUTE_PER_ORG` (default 6,000). A search reserves its `limit` (the rows it may write); a rediscovery run reserves its suggestion cap once, at its start. Both draw on the same key, because both append to the same chain head. A second, finer window of 10 seconds with a quarter of the quota is reserved in the same transaction, all or nothing, so no 20 seconds hold more than three quarters of the minute's quota. Weight that a page does not use is not refunded: the bound is simple and a short page costs little.
- **Admission.** The reservation happens **at the start of the request, before any lock and once per request** (not once per attempt). A search over the budget gets `429 rate-limited` with `Retry-After`, writes nothing and takes no lock. A rediscovery run over the budget is re-enqueued with backoff and is not failed (`talent_rediscovery_deferred_total`).
- **Concurrent use of the head.** The append is the last step of a page and takes the head once (`append_computed_many`), under `lock_timeout` of 2 seconds, which answers the retryable `503` and commits nothing. A rediscovery run takes `pg_try_advisory_xact_lock` on its organization as its first statement and is re-enqueued when it cannot, so one run per organization is in flight. A concurrent-load test runs a search storm beside an independent audit writer and a rediscovery and asserts that the writer still completes inside `lock_timeout`; a second test runs pages of 50, 10 and 1 and a run at the quota boundary through two pools (two instances) and asserts that the sum of admitted weight never exceeds the limit, including after a retry of a rejected request.

### 4. The proofs (C4)

**The reference is independent.** `ReferenceInMemoryHybridSearcher` lives in `crates/ats-diff-oracle` and **does not depend on `ats-core`**: it has its own types and its own copy of the definition of active, of `RRF_K`, of the Haversine formula and of the fusion, because an oracle that shares the code under test proves nothing. An integration test in `ats-core` maps the pool into the oracle's types and asserts that the two sets of constants are equal.

**What the reference receives.** For each candidate: the whole consent ledger of both purposes (action, notice version, expiry, time), whether the candidate is anonymized or has a scheduled erasure, the profile's fields and coordinates, the preferences, each embedding (model, dimensions, vector, grant IDs), and the pack's minimum notice version. For the text branch, the test runs one helper query in the same transaction, `SELECT candidate_id, search_document @@ q, ts_rank_cd(…) FROM talent_profiles`, which uses the production fragments, and passes `Option<f32>` per candidate. PostgreSQL's text search is the system under test of the text fixtures (section 1), not of this oracle.

**Exact arithmetic for the parity pool.** `pgvector` computes a cosine distance with `float` accumulators and finishes in `double`. A general random vector would make the oracle's `f64` result differ from PostgreSQL's by about 10⁻⁷, so an "avoid ties within 10⁻⁹" rule would not make the order equal. The generator therefore draws **vectors of 768 integer components in −16 to 16**: every dot product and every squared norm is an integer below 2²⁴, so each is exact in `float`, and the final division and square root are IEEE operations on equal `double` inputs. The result equals the oracle's `1.0 - dot / sqrt(na × nb)`, bit for bit. This was checked on 2,000 vectors against `pgvector` 0.8.7 (all equal, maximum difference 0). Exactly equal distances are exact ties, ordered by `candidate_id` in both. Haversine distances and radius boundaries still use the spec's margin: the generator rejects a case whose distance is within 10⁻⁹ km of the radius or of another candidate's distance, which covers one unit of last place between two `libm` builds.

**Parity, 100%.** The SQL runs in the **exact form** (section 2) with its full ordered result compared to the reference's: same candidates, same order, same `rrf`, same `similarity_per_mille`. The `ordered` CTE is also run with the cursor at every position of one fixed pool, and the pages concatenate to the whole result.

**Recall.** A separate test runs the **indexed form with the exact repair turned off**, on a seeded pool: 10,000 profiles in the unit and 40,000 in three other units of the same table, with a recruiter filter that about 20% of the unit's profiles pass (the case that truncates) and the unit's dedicated index built through the registry, 768 dimensions drawn from 100 seeded Gaussian clusters by a committed generator (a small in-repo SplitMix64 PRNG, no new crate), 50 queries. It asserts (a) the Top 20 equals the exact form's Top 20 for at least 49 of the 50 queries, (b) `sem_n = 200` for every query, so no query is truncated at this density, (c) `EXPLAIN` shows the unit's dedicated HNSW index, and the index holds only the unit's rows (its `reltuples` equals the unit's count within 1%, never the table's). The index is built with `max_parallel_maintenance_workers = 0` so the graph is the same on every run. A second run with `halfvec(3072)` uses 2,000 profiles and the same thresholds. If the CI time of the 50,000-row run exceeds 2 minutes, S1 reduces the other units to 20,000 rows and never the 10,000 profiles or the 50 queries.

**Plan-shape tests** (no timing, so no flake): for a seeded 20,000-profile unit, `EXPLAIN (FORMAT JSON)` of the text branch shows `Bitmap Index Scan` on `talent_profiles_search_idx`; of the indexed form on a pool over `EXACT_SCAN_LIMIT`, an `Index Scan` on the HNSW index; of the exact form, no HNSW node. S1 adds measured latencies of the 100,000-profile case to the pull request description as evidence, not as a test.

**Scope tests** (the finding that a shared graph lets other scopes change a recruiter's result): with the caller's eligible pool held fixed, a test varies only (i) vectors of other organizations, units and configuration digests of the same dimension, and (ii) candidates who withdrew and await the purge or whose grant expired, and asserts that the chosen form and the returned order do not change: for (i) the dedicated graph cannot hold them, and the test reads the index's contents to prove it; for (ii) the pending purge sends the unit to the exact form, whose eligibility-scoped result equals the one without those candidates. A **lock-interleaving test** runs a page whose first attempt drops a candidate (a withdrawal committed between the statement and the guard) while an ADR 0008 bulk move holds a lower candidate ID and waits for a higher one, and asserts that the page completes or answers the retryable `503` inside `lock_timeout`, with no deadlock. A **window test** withdraws a candidate between the statement and the guard, once for an item of the page, once for the first of two ranked matches, and once for the only lookahead match, and asserts that no response shows a rank, a `total` or a next-page marker that the withdrawn candidate explains, and that the parse and contact readers (counting stubs) were never called for that candidate.

**The other proofs of spec §6.8** run as written: zero unconsented candidates over random ledger histories (with the SQL function of section 5 and the oracle each deciding, and their decisions compared directly per case), RRF monotonicity on the oracle's pure `fuse` function for fixed branch inputs only, determinism under any insertion order, filters, and one fixture that checks the recomputed ranks and the cutoff when a recruiter broadens a filter.

### 5. Consent for two purposes (C5)

**One guard step.** `ats_core::privacy::guard::require_active_consents(tx, unit, candidate, purposes, now) -> Result<ConsentSet, ConsentError>` locks the candidate `FOR SHARE` **once**, checks anonymization and a scheduled erasure once, reads the latest ledger row of each purpose, and returns one `ConsentProof` per purpose. `ConsentSet::proof(purpose)` hands them out. The first purpose that fails gives `NoActiveConsent { purpose }`, checked in the order `talent_pool`, then `ai_scoring`, which is the order the add route reports (spec §7.5). The existing `require_active_consent` becomes the one-purpose case of the same function, so there is one definition. `ConsentProof` stays non-`Clone` and bound to its transaction, and `ConsentProof::consent_id()`, already on `main`, is the ledger row's ID that ATS-006 A3 calls `grant_id()`; the slice that needs the A3 name adds an alias, not a second source. A batch variant, `require_active_consents_many(tx, unit, &[CandidateId], purposes, now)`, takes the locks of a whole page in one `ORDER BY id FOR SHARE` statement, reads the erasure state and the latest ledger rows in two more, and decides each candidate with the same pure function the single version uses, so a 50-item page costs three statements and not 200.

**The SQL predicate is the guard's definition, plus what the spec sketch left out.** The guard's definition of active (`privacy::guard`, consent spec §7.2, §7.6) has five conditions, and the SQL function has all five:

```sql
CREATE FUNCTION talvoro_consent_active(p_org uuid, p_unit uuid, p_candidate uuid,
                                       p_purpose text, p_grant uuid, p_at timestamptz)
RETURNS boolean LANGUAGE sql STABLE PARALLEL SAFE AS $$ … $$;
```

It is true when the ledger row `p_grant` is a `granted` row of that candidate and purpose, **and** it is the latest row of the pair (no row of the pair has a later `occurred_at`), **and** it has not expired at `p_at` (`expires_at IS NULL OR expires_at > p_at`), **and** its `notice_version` is at least the minimum for the unit's country and the purpose, **and** the candidate is not anonymized, **and** no `privacy_requests` row of kind `erasure` and status `scheduled` exists for the candidate (a scheduled erasure under a legal hold counts as no consent). The spec's C5 sketch lacks the last condition and the signature has the unit added (the minimum depends on the unit's country; the combined profile of two packs keeps the unit's `min_valid_notice_version`, `PrivacyProfile::combine`). A draft of this function was run against a mock of the ledger (active, expired, and a raised minimum) before this ADR was written.

**The minimums are a reference table, and the table is the one source.** `consent_notice_minimums (organization_id uuid NULL, country_code text, purpose text, min_version integer)`, unique over `(coalesce(organization_id, nil UUID), country_code, purpose)`. At startup, before the server accepts a request, the API and the worker upsert one row per country and purpose from their packs (`organization_id` null) with `ON CONFLICT … DO UPDATE SET min_version = GREATEST(consent_notice_minimums.min_version, EXCLUDED.min_version)`, in one transaction. The merge is monotonic and commutes, so it needs no advisory lock and no version number: **a process can raise a minimum and can never lower it**, and an older worker that starts after a newer API instance cannot undo what the newer one installed. Rows are never deleted (a country a pack drops keeps its row, which is harmless). The guard reads the same table: `effective_min_notice_version(tx, unit, purpose)` is the greater of the table's value for the unit's country (and of the organization's row, when it has one) and the process's own pack, and the batch guard reads it with one statement per attempt. Every process writes its pack before it serves, so the table value is never below its own pack, and the SQL predicate and the guard return the same number in an old and in a new process. So a candidate outside the returned page, decided by the predicate alone, is decided as the guard would decide it. A row with an `organization_id` exists only because the test helper that raises a minimum for one organization (`raised_min_notice_version`) writes it; the function takes the greater. The table holds no tenant data and has no row-level security. A **mixed-version startup test** starts one process with a pack minimum of 3 and one with 2, in both orders, and asserts that the table reads 3 and that the SQL function and the guard both reject a grant of notice version 2 in each process.

**Parity of the two definitions.** A property test generates ledger histories (none, granted, withdrawn, re-granted, expired by the clock and not yet recorded, a notice version below the minimum, a raised minimum, anonymized, erasure scheduled) and asserts for each that the SQL function, `require_active_consents` and the oracle's definition give the same answer.

**Purge on withdrawal and expiry.** `purge_talent_data_job` (payload `{ organization_id, candidate_id }`) is enqueued in the same transaction by the portal's consent writer on a withdrawal of either purpose, by the sweeper when it records an `expired` row (`privacy::sweep`, `expire_candidate_grants`) and by the scheduling of an erasure, and each of those inserts the candidate's `talent_purge_pending` row (section 2) in that transaction. It deletes the candidate's `talent_purge_pending` row in the same transaction as the rest. It runs the transaction of spec §7.7 (the candidate `FOR UPDATE`, delete what no longer matches the active grants, and enqueue a refresh when both are active again), so a second run changes nothing. Reads hide the candidate before it runs, because eligibility reads the ledger at the request's instant.

### 6. Rediscovery and the AI audit rows (C6)

**Where a run starts.** `rediscovery::on_job_opened(tx, job, trigger, opened_at)` is called by the one function of the job workflow that sets a job to `open` (the approval and the reopening of a filled job), inside the job's `FOR UPDATE` transaction, never by a route. It computes the two digests, applies the "pending run" rule of spec §5.5 and §6.6 step 1 (reuse when both digests equal, else `skipped` with `job_changed` and a new run), inserts the run and enqueues `talent_rediscovery_job { organization_id, run_id }` with `enqueue_using`. A test walks every route that can move a job to `open` and asserts a run and a queued job exist after each, and none after a rollback.

**The digests.** `criteria_digest` is ATS-006 §6.7's. `query_digest` is the SHA-256 of `talvoro.rediscovery-query.v1` followed by the canonical, length-prefixed encoding (the helper of `canonical_inputs`) of the query's semantic text, text query and `StructuredSearchFilter`, with a fixed field order and unset members written as a one-byte absent marker.

**The run's lock order** is spec §6.6 step 5: candidates `FOR SHARE` in ascending ID order, the job `FOR SHARE`, the run `FOR UPDATE`, the AI audit chain head last. It follows ADR 0008 §3. The job workflow takes the job `FOR UPDATE` and then the run, so the two orders agree on job, then run, and no cycle exists. Add and dismiss lock the candidate `FOR UPDATE` first (spec §7.5), the same prefix as a move.

**The AI audit rows have no provider call, so they need their own append.** The existing `append` takes the completion of a gateway call. S1 delivers (in the same encoding version that ATS-006 A6 introduces, `talvoro.ai-audit.v2`):

- `ai_audit::append_computed(tx, proof, ComputedEntry)`, which takes a `ConsentProof` of `ai_scoring` and no completion; and `append_computed_many` for a page, which locks the head once, links the rows in memory in order and moves the head once, so a 50-item page costs one head lock, not 50. Whichever of ATS-006 S3 and S1 merges later reuses the one that exists.
- Nullable `usage_record_id` for these features (ATS-006 A6).
- `Weights` gains an optional `talent_search` member with `#[serde(default)]`: `{ kind, rrf_k }`, and for `talent.rediscovery` also the run's `filter`. Unknown members are rejected on write and read leniently (REL-02).
- **`Weights::candidate_view()` ships in S1**, not S3, because the candidate's export already includes `talent.search` entries in S1. It keeps `kind` and `rrf_k`, drops every `filter` value, and has a table test with one case per `kind`, so a kind added later fails the build until it is classified. S3 only adds the `rediscovery` kind and its filter.

| Feature | Chained columns that this ADR fixes |
| :--- | :--- |
| `talent.profile` | a normal `append` with the completion of `embed_for_candidate` (`llm_purpose = talent.embed`); `weights` hold `{}` in `talent_search`; erasable payload `{ text_digest, model, dimensions }` |
| `talent.search` | `append_computed_many`; `llm_purpose = talent.rank`; `provider` and `model` of the organization's embedding when the semantic branch ran, else `talvoro` and `full-text`; `prompt_version = talent-v1`; `weights` `{ kind, rrf_k }`; `request_id` a fresh random UUID per entry; `usage_record_id` null; `input_digest` keyed by the entry's own salt |
| `talent.rediscovery` | as `talent.search`, with `weights` also holding the run's filter |

The erasable payload of a search entry holds the branch ranks, `rrf`, rank, the `AuditMatchJustification` and, when the semantic branch ran, `{ provider, model, dimensions, cached, input_tokens }` of the query embedding (tokens only on a miss). `AuditMatchJustification` is produced by one conversion with no member that can hold recruiter text (spec §6.5).

**The durable `audit_logs` row of a search is kept as the spec states it** (`talent_pool.searched` with the returned candidate IDs). The review finding asked whether it should hold an aggregate only. It should not: ATS-002 keeps `candidate_id` in the chained rows and in `audit_logs` by design, and consecutive `chain_seq` values of one page already group them, so an aggregate-only row removes no grouping. S1's erasure test inspects both readers after an erasure and asserts that no name, contact, rank, justification or query remains.

**Reads of the chain are bounded.** A search can add 4,000 chained rows per user a minute, so a reader that loads or counts a candidate's whole AI history is a denial of service on the consent page, and the existing exporter holds the candidate `FOR UPDATE` for the whole assembly of one `Value` (`privacy::registry::export`). Two changes, both in S1:

- **Maintained counts.** `candidate_ai_audit_counts (organization_id, business_unit_id, candidate_id, feature, entry_count bigint, PRIMARY KEY (candidate_id, feature))` is updated **in the same transaction as every append** (`append`, `append_computed`, `append_computed_many`: one `INSERT … ON CONFLICT DO UPDATE SET entry_count = entry_count + EXCLUDED.entry_count` per page, rows in ascending candidate ID, under the chain head lock the append already holds). It holds no payload, is listed as a table of the privacy registry so an erasure deletes it, and a migration fills it once from the rows that exist. The portal overview reads the counts from it and the latest 50 entries, with a keyset-paged list (`occurred_at DESC, id`, at most 100 per page) for the rest; no `count(*)` runs over the chain.
- **A bounded export.** The AI-audit section of the export carries, per feature, the count from `candidate_ai_audit_counts`, the latest `EXPORT_AI_HISTORY_INLINE = 500` entries, and a `continuation` that names the keyset-paged list. The locked transaction therefore reads at most 500 rows per feature whatever the history. The rest is read by that list in separate short transactions that do not hold the candidate lock, each of which checks that the candidate is not anonymized; an erasure between two pages has already erased the payloads, and the later pages return what the erasure left. S1 reads ATS-002's export contract before it writes this and confirms that a continuation satisfies the access request; if it does not, S1 stops and the CTO amends this ADR (the alternative is to write the remaining batches to the export's artifact after the lock is released). S1's large-history test (100,000 entries for one candidate) asserts that the overview's response size and database work stay bounded, that the export's memory and the rows its locked transaction reads are bounded, and that a concurrent withdrawal commits inside `lock_timeout` of the export's start.

### 7. The fake provider (C7)

`FakeProvider::respond_with("talent_search.parse", responder)` (ATS-006 A9) is installed only with `LLM_PROVIDER=fake`. The responder reads the **untrusted input labelled `recruiter_query`** (never the trusted instructions), normalizes it as ATS-006 §6.6 does, takes its SHA-256 and looks it up in `crates/ats-core/src/ai/fake/talent_search/fixtures.tsv`: `query_sha256 <TAB> locale <TAB> used_by <TAB> json`, where `json` is a `SearchInterpretation`. A query not in the file gets `{ semantic_text: <the query>, filter: {}, unparsed: [] }`. Rules: (a) a test validates every fixture against the `SearchInterpretation` schema and against the server's own validation, (b) a test lists the queries that `frontend/e2e/*.spec.ts` types into the search bar and asserts that each has a fixture or is named in the file as intentionally unmapped, (c) fixtures use invented queries and no personal data, (d) the answer depends only on the request, never on a clock or a counter. `used_by` names the E2E spec, so a removed journey leaves a visible orphan.

### 8. The guardrail on queries (C8)

S1 and S2 call `JobGuardrail::check_text(text, country, FieldKind::Text, language)` (ATS-011 S1, `crates/ats-core/src/jobs/guardrail.rs`) and add no other text-level entry point. A search calls it for the semantic text and for each skill chip, once with `JobLanguage::EnUs` and once with `JobLanguage::PtBr`, with the unit's country, and merges the findings by `(rule_id, start, end)` so an identical finding from the two languages is reported once. The search sets each finding's pointer. The order of checks in one request is fixed: (1) request shape and the key check of the spec amendment (an identity key in a query is refused before anything else, when that amendment is merged), (2) the guardrail, (3) the embedding cache and the provider, (4) the statement. A `block` finding stops the request before step 3. The natural-language search runs the guardrail on the query before the AI call and on the translation after it (spec §7.3 steps 1 and 5). The look-alike folding of the matcher is used when ATS-003 S2b's follow-up is on `main` and is not a dependency. S1 and S2 wait for ATS-011 S1's merge.

### 9. Skill keys (C9)

`ats_core::talent::skill_key(text) -> Option<String>` and `skill_keys_of(name) -> Vec<String>` are the only code that turns text into keys, as spec §6.4 states, and are used by the refresh, the chip filter, the justification and the oracle's input builder (the oracle receives keys, never the function). Rules this ADR adds:

- The sanitizing of section 1 runs first, then NFKC, lowercase and whitespace collapse (ATS-006 §6.6), then the split. A chip whose key is empty gets `422 validation-failed` with the field code of the chip.
- A skill name of `t` tokens gives at most `4t` keys; a profile's `skill_keys` are de-duplicated, sorted, and cut to 4,000 entries, which bounds the index and makes the array deterministic.
- `GIN (skill_keys)` with the default `array_ops` serves `skill_keys @> $chip_keys`.
- The six committed test vectors of the spec are a unit test, and a property test checks that every key of a skill name matches a chip made from the same tokens, and that no key crosses a split character.
- The justification's `matched_skills` finds, for each chip or criterion, the profile skill whose keys contain the chip's key, reading the page's parses (section 3).

### 10. Settings, jobs and metrics

| Name | Kind | Default | Notes |
| :--- | :--- | :--- | :--- |
| `TALENT_SEARCH_CURSOR_KEY`, `…_PREVIOUS` | setting | required, optional | 32 bytes, base64, section 3 |
| `TALENT_SEARCH_STATEMENT_TIMEOUT_MS` | setting | 5000 | section 3 |
| `TALENT_AI_AUDIT_ENTRIES_PER_MINUTE_PER_ORG` | setting | 6000 | section 3 (search and rediscovery share it) |
| `TALENT_DEDICATED_INDEX_MAX` | setting | 50 | section 2 |
| `PAGE_ATTEMPTS`, `EXPORT_AI_HISTORY_INLINE`, `EXACT_SCAN_LIMIT` | constants | 3, 500, 20000 | sections 3, 6, 2 |
| `TALENT_REPAIR_BATCH` | setting | 2000 | section 1 |
| `refresh_talent_profile_job`, `backfill_talent_profiles_job`, `purge_talent_data_job`, `talent_hnsw_index_job` | jobs | | IDs only in payloads |
| `talent.maintenance_sweep`, `talent.maintain_organization` | jobs | daily 03:30 UTC | section 1, section 2 |
| `talent_rediscovery_job` | job | | section 6 |
| `talent_search_exact_fallback_total`, `talent_search_branch_rows` (histogram, label `branch`), `talent_search_audit_budget_rejected_total`, `talent_search_attempt_dropped_total`, `talent_rediscovery_deferred_total` | metrics | | no label holds a unit, user or text |

Every job step error has fixed text, no candidate or recruiter text reaches a log, a metric label or a payload, and a clock is always the injectable one.

### 11. What each slice takes from this ADR

| Slice | Takes |
| :--- | :--- |
| S1 | sections 1 to 6 and 8 and 9; the schema of spec §5.1 to §5.4; `ats_core::cursor`; the `talent_search` weights and `candidate_view()`; the bounded chain readers; the organization budget (`take_window_weighted`); the dedicated index registry and its jobs; the minimums table and the guard's `effective_min_notice_version`; the maintained counts and the bounded export; all of section 4 except the rediscovery parts |
| S2 | section 7; section 8 for the translation; the preference columns' writes (the columns are S1's migration) |
| S3 | sections 5 (purge) and 6 (runs, digests, lock order, `rediscovery` kind); the exclusions of spec §6.6 in the `eligible` CTE; the question of whether a dismissal outlives a consent cycle, which this ADR leaves to S3 (the spec does not require it); the board column derives its count and ranks from the guarded listed items and never from a stored `suggested_count` (a withdrawal must not leave a count or a gap that shows a hidden candidate; spec §5.5 and §7.5 say otherwise today, so S3 asks the Head of Product to amend them first) |
| S4, S5 | nothing of the SQL. They build on S1's schemas and the nullable `email` of `TalentSearchResult` and `RediscoverySuggestion` |

## Considered options

- **An `OFFSET` page of a materialized result.** Rejected: the spec says the result is live, and a materialized result would need a place to keep a candidate's rank, which the audit design avoids.
- **A single always-indexed semantic branch.** Rejected: measured on 300,000 rows, the planner does not use HNSW when eligibility is a join, and when it does use it a selective filter truncates the branch silently. Two forms with a count rule and an exact repair keep the index where it helps and the answer correct where it cannot.
- **One shared HNSW graph per dimension.** Rejected: its vectors of other organizations, units and configurations steer another scope's traversal and consume its scan budget, so a recruiter's order, path and latency can change when only vectors outside their scope change. A graph per scope, built only above the limit and dropped below half of it, costs a registry and two jobs and removes the influence.
- **Forcing exact ordering with `enable_indexscan = off`** (the spec's first option for the parity run). Rejected for the production exact form: it also turns off the btree lookups of the consent ledger inside the same statement. An expression that cannot match the index is the same guarantee without a planner switch.
- **A stored eligibility flag on `talent_profiles`.** Rejected: a flag is a cache of the ledger and goes stale at the instant a grant expires, which the spec requires to hide a candidate (P1). The SQL function costs one primary-key and one index probe per candidate row the planner visits.
- **`LISTEN`/`NOTIFY`, an external search engine, or a vector database.** Rejected for the reasons of ADR 0009 §2 and the stack: one PostgreSQL holds the data, the consent ledger and the audit chain in one transaction, and a second store would need its own consent purge.
- **Floating-point or shared-code parity.** Rejected: an oracle that imports the production formula cannot disagree with it, and a random `f32` pool cannot be bit-compared with `pgvector`'s accumulators. Integer vectors make the comparison exact.
- **Aggregate-only `talent_pool.searched`.** Rejected (section 6).

## Consequences

- S1 is the largest slice of the epic. It stays one slice because the statement, the consent predicate, the audit rows and the contract the frontend slices build on cannot be verified apart; its acceptance criteria are the spec's.
- The migration of S1 needs `pgvector` 0.8.0 or later. CI's image is pinned by digest and is raised in its own pull request if it is older.
- Two forms of the semantic branch cost one more code path to test. Both are tested (parity on the exact form, recall on the indexed form), and the fallback is counted.
- An organization on a provider without embeddings (Anthropic) searches by full text and filters only until ATS-006's Phase 2, as the spec says. A model change re-embeds a pool at `TALENT_REPAIR_BATCH` a day; both are v1 limits.
- A scope above 20,000 eligible embeddings whose filter is very selective runs the indexed form, then the exact form, once per search. The cost is bounded by the scan limit plus an exact pass over the filtered set. Until its dedicated graph is `ready`, a large scope runs the exact form, which is slower and still correct.
- A page whose guard drops a row is computed again from the start, up to three attempts, and the retryable `503` follows if it keeps happening. That costs a withdrawing candidate's neighbours one more statement and removes every way for a hidden match to show in a rank, a count or a next-page marker.
- The reference crate carries a second copy of the rules on purpose. A change to the definition of active, `RRF_K` or the fusion changes two places, and the constants test fails if only one moves.

## Dependencies and re-checks

This ADR assumes contracts that are not on `main` yet, each read from its spec as it stands. The CTO re-checks each on `main`, in code, before assigning the slice that uses it, and amends this ADR first if one differs.

| Contract | Delivered by | Used here |
| :--- | :--- | :--- |
| `resume_parses` and the latest parse, `FakeProvider::respond_with` | ATS-006 S1 | sections 1, 7 |
| `PostalGeocoder`, `ats_core::geo::haversine_km`, `candidates.postal_code` | ATS-006 S2 | sections 1, 3 |
| `embed_for_candidate`, the name `grant_id()` for `ConsentProof::consent_id()`, the `vector` column without a fixed dimension, the nullable `usage_record_id` and the `talvoro.ai-audit.v2` encoding | ATS-006 S3 (its ADR answers A3, A4, A6) | sections 2, 5, 6 |
| `JobGuardrail::check_text` | ATS-011 S1 | section 8 |
| Nullable `candidates.email`, the identity keys and the normalizers | ATS-002 I1 (ADR 0010) | the rules above, sections 1, 9 |
| The transitions to `open` | ATS-003 S3 | section 6 |
| `applications` and the intake function | ATS-004 S1 | section 6 |
| `applications.source` | ATS-005 S2 | section 6 |

If the ADR of ATS-006 answers A3, A4 or A6 in a way that differs from the assumptions of ATS-006 §11.2, this ADR is amended before S1 starts.
