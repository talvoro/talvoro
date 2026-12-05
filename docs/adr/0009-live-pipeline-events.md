---
status: proposed
---

# Live pipeline events: server-sent events over a committed outbox

Everyone who has a job's board open must see the others' changes within one second, without a reload, as on a shared Kanban board. The change must not leak anything a viewer may not see, must not appear before it commits, must not need a service we do not run today, and must never leave a board silently stale.

This ADR decides the transport (section 1), how a committed change reaches every API instance (section 2), what an event carries (section 3), how a subscription is authorized and ends (section 4), catch-up and resync (section 5), limits and back-pressure (section 6), what a reverse proxy must allow (section 7), and how it is proven (section 8). `docs/specs/pipeline-and-scorecards.md` owns the product behaviour and follows this ADR on these contracts. ADR 0003 (`TenantTx`, `SystemTx`, the session and its idle timeout), ADR 0007 §1 (the guarded transaction, `lock_timeout`) and ADR 0008 (the move, the lock order, the board read) apply unchanged. The stream is an invalidation channel: it says that something changed, and the client reads the board again through the normal API, so masking and the blind-review rule keep deciding what each viewer sees (ADR 0008 §4 and §6).

## Decision

### 1. Transport: server-sent events

- **One stream per open board:** `GET /v1/business-units/{business_unit_id}/jobs/{job_id}/pipeline/events`, `Content-Type: text/event-stream`, a long-lived response of an Axum handler built on `axum::response::sse`. It adds no dependency.
- **Why not a WebSocket.** The traffic is one-way, from the server to the browser. A WebSocket needs an upgrade handshake that a proxy must be told to pass, its own origin and cookie checks, a heartbeat that we write ourselves, and a resume protocol that we invent. `EventSource` reconnects by itself, sends the `Last-Event-ID` of the last event it saw, and uses the session cookie like every other read.
- **Cookie sessions only.** `EventSource` cannot set headers, and a stream that never ends is the wrong shape for an API key. A key reads the board by polling the board route. A request with a key answers `403`.
- **Connections per browser.** HTTP/1.1 allows 6 per origin and tab group, so one board opens exactly one stream, and the deployment guide asks for HTTP/2 or HTTP/3 to the browser (section 7).

### 2. A committed change reaches every instance through an outbox that each instance polls

- **The outbox row is written in the change's own transaction.** Every function of ADR 0008 that changes what a board shows (a move, a bulk move, an intake, a stage write, a panel change, a scorecard submission) calls `pipeline::events::record(tx, event)` with the `TenantTx` it already holds, so the event exists only if the change committed, and a rollback removes it. A move writes one row, whatever the number of applications it moves, so the move stays a constant number of row writes (ADR 0008 §6).
- **`pipeline_events`** (S6's migration; forced row-level security and the `tenant_isolation` policy):

  | Column | Type | Rule |
  | :--- | :--- | :--- |
  | `id` | `bigint GENERATED ALWAYS AS IDENTITY` | Primary key. |
  | `tx_id` | `bigint NOT NULL DEFAULT (pg_current_xact_id()::text::bigint)` | The writing transaction. See the next bullet. |
  | `organization_id`, `business_unit_id`, `job_id` | uuid | Composite foreign key to `jobs`. |
  | `kind` | text | `CHECK` over the closed set of section 3. |
  | `stage_ids` | `uuid[]` | 0 to 22 entries. |
  | `application_ids` | `uuid[]` | 0 to 100 entries. |
  | `created_at` | timestamptz | The database clock. |

  Indexes: `(tx_id, id)` for the poll, and `(job_id, tx_id, id)` for catch-up.
- **Why a plain sequence is not enough, and what is.** Identity values are taken at insert, not at commit, so a reader that follows `id` can pass a row that has not committed yet and miss it for good. Each poll therefore reads only rows whose `tx_id` is below the **horizon**, `pg_snapshot_xmin(pg_current_snapshot())` (also cast to `bigint`): every transaction that began earlier has ended, so no row below it can still appear, and order is `(tx_id, id)`. The cost is stated: **one long write transaction, anywhere in the database, holds the horizon back and delays every board**, for as long as it lasts. Moves and every write of ADR 0008 are short (`lock_timeout`, the guarded constructor of ADR 0007 §1), the application role gets `idle_in_transaction_session_timeout = 30s`, and prepared transactions stay off (`max_prepared_transactions = 0`, the default). A gauge, `pipeline_events_horizon_lag_seconds`, makes a stall visible, and the volume run of ADR 0008 §6 measures the delay.
- **Why not `NOTIFY` in the writing transaction.** `NOTIFY` takes one database-wide lock at commit and holds it until the commit record is written, so every transaction that notifies, across all tenants, serializes behind it on its commit path. It would put a cost on the move that every other board pays. Its 8,000-byte payload and its loss of messages while a listener is disconnected would still need the table below for catch-up. A `LISTEN` also needs one session connection per instance that a transaction-mode pooler cannot give. Polling needs none of that: **nothing in this design uses a session-level feature**, so it runs unchanged behind PgBouncer in transaction mode or a direct connection. A later `NOTIFY` after the commit, outside the writing transaction, as a wake-up hint only, may shorten the poll interval without changing a rule here.
- **The poller.** Each API instance runs exactly one task. It polls every 200 ms with one statement in a `SystemTx` (a named function of `ats-core`, `pipeline::events::poll_after`, as ADR 0003 requires of every system-scope operation), reading at most 1,000 rows with `(tx_id, id)` after its last position and below the horizon, and hands them to the instance's hub. It starts at the current horizon, not at the beginning of the table. It reads **IDs and kinds only**, so the cross-tenant read exposes no personal data, and the hub delivers by the key `(organization_id, job_id)` in the row, never by anything the subscriber sends. The instance that wrote an event wakes its own poller as soon as the request finishes (`Notify`), so same-instance delivery does not wait for the interval. At most 200 ms plus one statement separates a commit from delivery on another instance, which leaves most of the one-second budget for the browser and the refetch.
- **Retention.** The retention sweeper of ADR 0004 §7 deletes events older than 15 minutes, in batches of 1,000 rows, below the horizon. A client that comes back after that gets a resync (section 5).

### 3. What an event carries

- **IDs and a kind, nothing else.** The wire event is `{ "id": "<tx_id>.<id>", "event": "<kind>", "data": { "job_id", "stage_ids", "application_ids" } }`. The kinds are a closed set: `application_created`, `applications_moved` (a move or a bulk move: the stage it left and the stage it entered are in `stage_ids`), `stages_changed` (create, rename, reorder, archive, automations edit), `panel_changed` and `scorecards_changed` (a request or a submission: the counts on the card). There is no name, email, rating, recommendation, note, interviewer, stage name or automation content, and no field a viewer could be forbidden to see.
- **A type, not a convention.** `PipelineEvent` has exactly these fields, private to `pipeline::events`, and no `Serialize` for any other shape. **Invariant (test):** a test seeds a candidate named with a canary string, a scorecard whose notes, ratings and recommendation carry another, and a stage and an automation with a third, runs every operation that records an event, reads the rows and the wire frames of every subscriber, and asserts that no canary appears. A second test asserts that every field of the row type is an ID, a kind or a time.
- **Recorded for every change.** A hard-coded list of the mutating operations of the pipeline routes (taken from the OpenAPI document) is checked against a test that runs each one and asserts that it wrote at least one event row; an operation missing from the list, or one that writes none, fails the build. A rolled-back change leaves no row (test with the rollback hook of ADR 0008).
- **A scorecard event reveals only what the card already shows.** The counts of requested and submitted scorecards are visible to every viewer of the board (spec §7.3), so an event that says they changed adds nothing, and it never names the interviewer.

### 4. Authorization, revocation, and the idle timeout

- **At connect** the handler runs the same checks as the board read, in this order: cookie session, `BusinessUnitScope` for the path's unit, the permission `applications.read`, and the job in that unit. Another organization's or unit's job answers `404`, as the board does, and no subscription is registered. The hub registers the key `(organization_id, job_id)` that these checks produced.
- **While it runs,** every 30 seconds the stream re-reads, in a `TenantTx`, that the session still exists and is not past its absolute expiry **or its idle expiry**, that the user and the membership are active, that the unit is not archived, and that the role still grants `applications.read`. **A revoked session, a removed membership or a lost permission ends the stream within 30 seconds**: the server sends `event: ended` and closes. A stream also ends at the server's maximum lifetime of 15 minutes, so a browser reconnects and every check runs in full.
- **The stream does not extend the session.** The extractor extends the idle expiry at most once per minute (`auth::sessions`, ADR 0003); the stream's connect check and its 30-second check use a read-only variant, `sessions::check_without_touch`, that writes nothing and never moves `idle_expires_at`. So an open board with no other request ends with its session. The refetch after an event is an ordinary request and extends it, as any other use does. A stream that ends because the session expired sends `event: ended`, and the client shows the sign-in page.
- **Delivery is by key.** The hub hands an event only to subscribers registered for its `(organization_id, job_id)`. A subscriber of another organization, or a viewer without the permission, never receives a frame. **Tests:** two organizations with one job each and a subscriber in each, a move in the first delivers one frame to the first and none to the second; a user without `applications.read` gets `403` on connect; a subscriber whose permission is removed receives `ended` within the check interval (the interval is a setting, the test sets it to 50 ms and waits on the stream closing, with no sleep).
- **The stream is a read.** It writes nothing in the database, so a cross-site request to it can change nothing, and the browser never lets another origin read the response.

### 5. Catch-up and resync

- **Resume.** The event `id` is the pair `<tx_id>.<id>`. A reconnecting `EventSource` sends it as `Last-Event-ID`. The server replays the job's rows after that pair and below the horizon, in order, and then goes live. It replays at most 1,000 rows and only when the pair lies inside the retention window.
- **Resync.** Otherwise the server sends one `event: resync` first: a `Last-Event-ID` older than the retention, a replay of more than 1,000 rows, a pair the server does not recognize, and a connection with no `Last-Event-ID` after a client restart do all this. A first connection sends no resync, because the client has just loaded the board. **On `resync` the client refetches the whole board and every loaded column page.** It is a refetch, never a patch.
- **A slow consumer gets a resync, not a hole.** Each subscriber has a bounded queue of 256 frames. When it is full the hub drops the queue, sends one `resync` and continues from the current position, so the client never keeps a board that missed an event without knowing it. A send that does not finish in 10 seconds closes the stream, and the browser reconnects.
- **The client refetches through the API.** An event names stages and applications, and the client reads the affected columns again (the first page and the counts of each stage in `stage_ids`, and the card of each application ID that is loaded). While a search or a filter is active, the refetch carries it, so a card that no longer matches leaves and one that now matches appears (ADR 0008 §6). Events that arrive while a drag is in progress are applied after the drop. A move made by the same user comes back as an event too, and the refetch makes the optimistic card final.
- **Conflicts are unchanged.** A move from a stale stage still answers `409 stage-conflict` (ADR 0008 §3). Presence, who is viewing or dragging, is Phase 2.

### 6. Limits

- **Per instance:** at most 5,000 open streams. **Per session:** 5. **Per organization:** 500. Beyond a limit the connect answers `429 too-many-streams` with `Retry-After: 10`, and the client falls back to polling the board every 15 seconds while it waits, then tries to stream again. The limits are settings, and an instance reports its open streams as a gauge.
- **Keep-alive.** A comment line, `: keep-alive`, every 15 seconds, so a proxy with a 60-second read timeout never closes an idle stream.
- **Coalescing.** The hub merges the frames of one poll that name the same `job_id` and kind into one, with the union of their IDs capped at 100 application IDs (more than 100 becomes a `resync`), so a bulk move or a burst costs one frame per subscriber.
- **Shutdown.** On SIGTERM the server sends `event: reconnect` to every stream and closes, then drains, so a deploy does not hold connections open.
- **Memory.** A subscriber holds a bounded queue, its key and its check timer. 5,000 streams are about 5,000 small queues of at most 256 frames.

### 7. What a reverse proxy must allow

The deployment guide (`docs/deployment/`) states these, and the response sets what it can itself:

- No response buffering: the server sends `X-Accel-Buffering: no`, `Cache-Control: no-cache` and `Content-Type: text/event-stream`. For nginx, `proxy_buffering off`; for Caddy, `flush_interval -1`.
- A read timeout longer than 15 seconds, and in practice at least 60 seconds, because the keep-alive is the only traffic on a quiet stream.
- No compression of `text/event-stream` that buffers.
- HTTP/2 or HTTP/3 between the browser and the proxy, because HTTP/1.1 limits a browser to 6 connections per origin. With HTTP/1.1, a user with several tabs open stops streaming at the sixth, and the board falls back to polling (section 6).
- The proxy must pass `Last-Event-ID` and must not retry a long `GET` on its own.

### 8. How it is proven

- **E2E, two browser contexts, no sleep** (`frontend/e2e/live-board.spec.ts`, `en-US` and `pt-BR`, Light and Dark): one recruiter moves a card; the second sees the card in its new column and both counts change, by waiting on the visible state. A third context of another organization and a fourth of a user without `applications.read` receive nothing (the test reads the stream's frames through the page's `EventSource` listener). One context's connection is dropped with the browser's offline mode and restored, and the board catches up. A search active in the second context makes a card leave and another appear.
- **Integration tests:** the invariants of sections 3 and 4; a rollback leaves no event; the horizon test, with two connections, holds one writing transaction open, commits a later one, and asserts that the later event is not delivered until the earlier ends and then both are, in order; resume with `Last-Event-ID`; resync for an expired pair, for 1,001 rows and for a full queue; the limits; and the shutdown.
- **Latency is a volume scenario.** The shared volume run (ADR 0008 §6) gets a second scenario in S6: N subscribers on one job, one session making moves, the time from the commit of a move to the arrival of its frame at each subscriber, with the budget of the Board's requirement, p95 below 1 second, and zero lost events. A green run is a release criterion for the epic.

## Considered options

- **WebSocket.** Rejected: see section 1.
- **`LISTEN`/`NOTIFY` as the transport.** Rejected: a database-wide lock on every notifying commit, a payload limit, lost messages while disconnected, and a session connection that a pooler cannot hold (section 2).
- **An outbox read by `id` alone.** Rejected: identity values are not in commit order, so a reader can skip a row that commits late.
- **Logical replication or a change-data-capture tool.** Rejected: it adds a service and replication slots to operate, and the requirement says no new external service.
- **Redis or another broker.** Rejected for the same reason.
- **One poller per subscriber.** Rejected: its cost grows with open boards, where one poller per instance grows with instances.
- **Events that carry the changed data.** Rejected: they would bypass masking and the blind-review rule, which only the normal read path applies.
- **Long polling the board.** Rejected: it meets the 1-second budget only by polling more often than the stream costs.
- **A write of the idle expiry on every frame or check.** Rejected: the Board's rule is that a stream does not extend the session.

## Consequences

- Every board write adds one `pipeline_events` row, and a poller query every 200 ms runs on each API instance, at all times, with no open board needed (it is one indexed statement).
- One long write transaction delays every board's events for its length, and the delay is visible as a metric. This is the price of a gap-free order without a database-wide lock.
- A revocation reaches an open stream within 30 seconds, and every read it triggers is authorized again by the API at once.
- A stream ends with its session's idle timeout unless the user does something else, so a board left open overnight shows the sign-in page, not a stale board.
- S6 is the only slice that depends on this ADR. S1 to S5 do not wait for it. Their moves call `pipeline::events::record` once S6 adds it; until then the function does not exist and no S1 to S5 test relies on an event.
- **The spec follows this ADR before S6 starts:** the closed set of kinds, the 1-second budget, the 30-second revocation time, the idle rule, the limits, the `429` and the fallback polling, and the E2E list of section 8.
- **Not covered:** presence, per-viewer filtering of which events a viewer receives, an event for any board other than a job's pipeline, and a transport for API keys.
