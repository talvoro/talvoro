# Database roles for a Talvoro deployment

Talvoro runs on PostgreSQL 17. This page says which database roles a deployment needs and which
privileges each one holds. It follows ADR 0003 (tenant isolation) and ADR 0004 §3 (append-only
records), and decision B5 of the consent and privacy spec (`docs/specs/consent-privacy-and-ai-audit.md` §4).

## The rules

1. **The API never bypasses row-level security.** The role the API connects as is not a
   superuser and does not have `BYPASSRLS` (ADR 0003). The API checks this at startup and refuses
   to start otherwise, unless `DATABASE_ALLOW_RLS_BYPASS=true` is set, in which case it logs a
   warning on every start. Production and staging leave that variable unset.
2. **In production, the API does not own the tables.** A production deployment uses these two application roles:
   - an **owner role** (below, `talvoro_owner`) that owns the schema and runs the migrations;
   - an **API role** (below, `talvoro_api`) that the API and the job workers connect as. It
     owns nothing and holds only `SELECT` and `INSERT` on the append-only tables.
   Deployments that enable the assessment runner also need the registry roles described below.
3. **The append-only tables accept `INSERT` and `SELECT` only.** They are:
   - `privacy_consents`, the consent ledger;
   - `audit_logs`, the compliance audit trail;
   - `ai_scoring_audit_logs`, the hash-chained AI audit log (since migration
     `20261207000000_ai_audit_log.sql`).

   Its companion tables are ordinary: `ai_audit_payloads` (the erasable evaluations, which
   erasure deletes) and `ai_audit_chain_heads` (each organization's last link, which every append
   moves forward) keep read and write access.

### What protects the append-only tables

| Layer | What it does | Who it stops |
| :--- | :--- | :--- |
| Triggers | A row trigger refuses `UPDATE` and `DELETE`, and a statement trigger refuses `TRUNCATE`, with SQLSTATE `55000`. | Every role, until the table owner disables the triggers. |
| Revoked privileges in the migration | The migration that creates each table revokes `UPDATE`, `DELETE`, and `TRUNCATE` from `PUBLIC` and from every role other than the owner that holds a grant on it, including grants from `ALTER DEFAULT PRIVILEGES`. | Every role except the owner. |
| A separate API role | The API connects as a role that does not own the tables, so it cannot disable the triggers or grant itself the privileges back. | The API, and anyone who takes over the API's connection. |

**Without a separate API role, the consent ledger, the compliance audit trail, and the AI audit
log are protected by the triggers only.** A table owner can disable a trigger (`ALTER TABLE … DISABLE TRIGGER`), so an
API that connects as the owner could still change or delete their rows. The API detects this: at
startup, it logs one warning naming every append-only table its role can still update, delete
from, or truncate. A change to the AI audit log is still detected afterwards: it is hash-chained,
and `POST /v1/ai-audit-logs/verify` reports a changed, removed, or inserted row. A single-role install (the API connects as the owner) stays supported for
development and CI, with that warning.

## Setting up the two roles

Run these statements as a superuser (or a role with `CREATEROLE`), once per database. Replace the
database name, the passwords, and the role names to suit your install.

```sql
-- The owner: owns the schema and runs the migrations. Not a superuser, no BYPASSRLS.
CREATE ROLE talvoro_owner LOGIN PASSWORD 'change-me' NOSUPERUSER NOBYPASSRLS;
-- The API and the workers. Not a superuser, no BYPASSRLS, owns nothing.
CREATE ROLE talvoro_api LOGIN PASSWORD 'change-me-too' NOSUPERUSER NOBYPASSRLS;

CREATE DATABASE talvoro OWNER talvoro_owner;
```

Then connect to the `talvoro` database as `talvoro_owner` and run:

```sql
GRANT USAGE ON SCHEMA public TO talvoro_api;

-- Tables the migrations create from now on: read and write for the API. The migration that
-- creates an append-only table revokes UPDATE, DELETE, and TRUNCATE from talvoro_api again.
ALTER DEFAULT PRIVILEGES FOR ROLE talvoro_owner IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO talvoro_api;
```

Apply the migrations as the owner, with the API binary's `migrate` command:

```sh
DATABASE_URL=postgres://talvoro_owner:…@db.example.com/talvoro ats-api migrate
```

After the migrations, and again after any upgrade, run these statements as `talvoro_owner`. They
are idempotent:

```sql
-- Application tables in public: read and write for the API.
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO talvoro_api;

-- The append-only tables: SELECT and INSERT only.
REVOKE UPDATE, DELETE, TRUNCATE ON privacy_consents, audit_logs, ai_scoring_audit_logs FROM talvoro_api;
GRANT SELECT, INSERT ON privacy_consents, audit_logs, ai_scoring_audit_logs TO talvoro_api;
```

Run the API and the workers as `talvoro_api`, and let only the owner migrate:

```sh
DATABASE_URL=postgres://talvoro_api:…@db.example.com/talvoro
TALVORO_MIGRATE_ON_START=false
```

Erasure and the retention sweeper (consent and privacy spec §7.6, §7.8) only insert into the
append-only tables: they write `withdrawn` and `expired` consent rows and audit rows, and never
change or delete one. They need no privilege beyond the ones above.

### Assessment signing registry and maintenance gate

When the assessment runner is enabled, provision the signing registry as specified in
[ADR 0013 §A1](../adr/0013-assessment-runner-and-finalization.md#a1-a-credential-for-one-submission).
Keep its tables and routines in their own non-public schema, owned by a dedicated non-login
role. The bulk and default grants above apply to `public` only. Never extend them to the
registry schema. Revoke public privileges on that schema and its objects, including default
public execution on registry routines. Grant schema usage and execution of the fixed
lock-and-read routine to the API and worker roles. Reserve rotation for the operator maintenance
role. Runtime roles cannot inherit or assume either the owner or maintenance role.
Create or replace registry routines and apply their restrictive grants in the same
transaction. No committed definition may grant rotation to a runtime role.

Apply the same schema and ownership restrictions to the assessment maintenance gate.
The runtime identities can execute only the fixed gate routine that acquires the
transaction's shared fence and then reads the committed gate state, incident
identifier, and transition revision. With an advisory fence, use separate SQL
statements at READ COMMITTED and verify that the routine takes a fresh snapshot
for the read. Require equivalent post-acquisition visibility for any other locking
design. Apply the same visibility rule to operator transitions under the exclusive
fence. If a fresh read cannot be established, keep the operation paused. Runtime
identities have no direct access to gate tables or transition routines. Grant transition execution only to the deployment
maintenance role. Install gate routines and their restrictive grants together.
Runner writes and scoring transactions acquire the maintenance fence and read the
gate before taking cutoff admission or tenant row locks. They hold the fence
through commit or rollback. The receipt and finalization transactions of a late
write each follow this order.

For a planned upgrade, reject new starts across all replicas with the maintenance retry
response. Close the durable start gate under the exclusive database fence described in
ATS-011 §7.6 before counting active attempts. The fence waits for previously admitted
starts to commit or roll back. Keep saves, submits, status reads, and finalization
available for existing attempts, including untimed ones. Wait until all started attempts
have reached a terminal state and their admitted writes have finished. If the drain cannot
finish in the maintenance window, defer the upgrade. Reopen only the matching
planned drain under the fence. The planned-abort operation rejects emergency incidents.

Before changing the schema or reapplying grants, pause runner requests, invitation
issuance, and every signing-dependent worker across all replicas, including previous
releases. Drain in-flight work or stop it with its database work rolled back and
unacknowledged jobs retained for retry. Runner ingress in maintenance returns the retry
response specified in ATS-011 §7.5.

For an emergency pause, use the interruption procedure in ATS-011 §7.6. Close
the durable assessment gate under the exclusive fence. If the outage prevents that
write, keep runner ingress and scoring consumers stopped during recovery until the
closed gate is confirmed. Record the incident identifier. Cancel all remaining
started attempts through tenant-scoped cancellation, without scoring them. Revoke
runner access immediately. Preserve answers and their saved timestamp under an
applicable legal hold, including when no erasure request exists yet. Normal
erasure clears them when policy permits. Preserve terminal results. Keep runner
requests and signing-dependent work paused through the privilege checks below.

Restore and validate the serving routes while maintenance mode still controls
traffic. The deployment operator then explicitly opens the recorded incident. The
database checks the expected closed state, transition revision and incident, then
checks for remaining started attempts across all organizations under the exclusive
fence. Use the fixed deployment-only check in transaction-local system scope with
forced row-level security. If scope cannot be established and verified or the check
fails, keep the gate closed. Only committed cancellation counts. A rolled-back
opening leaves the gate closed. The close command also requires the expected state
and revision and its incident identifier. A duplicate or stale close or open makes
no transition. After restart or an uncertain result, read back the durable state
and incident before lifting maintenance mode. Resume ingress and consumers only
after the checks pass and the gate reads open. Keep rollback API replicas and
workers paused unless they enforce the current gate contract. Keep the overdue
monitor and its independent stale-sample alert running throughout maintenance.
Verify that the alert expires health during database unavailability without another
database read.

After fresh setup and each upgrade, compare effective privileges with an allowlist for
every deployed API and worker identity. Enumerate the registry and gate schemas' routines by
qualified name and full argument signature, including overloads and procedures. Resolve
effective privileges through direct, inherited, assumable, and PUBLIC grants. The fixed
lock-and-read signature in each schema is the only routine any runtime identity
may execute there. Verify schema usage, deny direct table access and object creation,
and deny inheritance or assumption of the owner and maintenance roles. Check that
only the designated operator can rotate the registry or transition the gate. An additional callable signature or any other failed check keeps all
entry points paused. To enable the runner on a single-role installation, first configure
separate runtime, registry owner, and maintenance roles.

## Portal credential migration cutover

When upgrading across [`20261215000000_portal_credential_email.sql`](../../migrations/20261215000000_portal_credential_email.sql),
schedule an API maintenance window. The migration invalidates all existing candidate portal
links and sessions. Candidates must request a new magic link after the upgrade.

1. Stop routing new requests to every old API instance. Drain all in-flight requests, including
   portal sign-in and staff candidate updates. Disable automatic restarts of the old release and
   confirm every old API process has exited before starting the migration.
2. With the API stopped, run the new release's `ats-api migrate` as the database owner. Confirm
   it succeeds and apply the post-upgrade grants above. Keep API traffic stopped if this step fails.
3. Start only the new API version with the API role and `TALVORO_MIGRATE_ON_START=false`. Keep
   public traffic paused and use a private route to run the checks against the new instances.
   When the checks pass, route traffic only to the new version. Keep the old version stopped.
   It does not enforce the new portal credential binding and cannot safely serve against the
   migrated database.

### Verify the upgrade

Rehearse the cutover in staging and repeat these checks during the deployment with a test
candidate and mailboxes you control. Before the cutover, keep one unused magic link and one
signed-in session. Verify that the session can read `GET /v1/portal/me` and that neither
credential will expire during the checks. After starting the new API, check these outcomes
before restoring traffic.

1. The old link fails with HTTP 400 and problem type `invalid-token` on
   `POST /v1/portal/sessions`. The old session receives HTTP 401 on `GET /v1/portal/me`.
2. Request and redeem a fresh magic link for the candidate's current address. Verify that the
   new session receives HTTP 200 on `GET /v1/portal/me`. Request a second link and leave it unused.
3. As staff, correct the candidate's email to a second test mailbox and confirm the update
   succeeds. Verify that the unused link now receives HTTP 400 `invalid-token` and the signed-in
   session receives HTTP 401. Request and redeem a link at the corrected address and verify the
   resulting session receives HTTP 200.

Record the API versions, migration result, and check outcomes without saving tokens or cookies.
Keep traffic paused if any check fails.

## Connections

One API process opens two connection pools with the same `DATABASE_URL`: the API's own, of
`TALVORO_DB_MAX_CONNECTIONS` (default 10), and the job workers', of 30. The workers hold 20 of
theirs while idle (two notification listeners for each of the 7 jobs, and an advisory lock and a
listener for each of the 3 scheduled jobs' schedulers), and use the other 10 for the jobs that
run, so they have their own pool and never take a connection the API's requests need. The
workers' pool does not follow `TALVORO_DB_MAX_CONNECTIONS`.

One API process therefore opens up to `TALVORO_DB_MAX_CONNECTIONS` + 30 connections: 40 with the
default. Size the server's `max_connections` for that per API process, counting the old and the
new processes together during a rolling deploy, plus your other clients (the owner role that
migrates, backups, monitoring), plus the connections the server reserves for superusers
(`superuser_reserved_connections`, 3 by default). For example, two API processes with the
default pool, deployed one at a time, need 3 × 40 = 120 connections, plus the other clients,
plus 3.

## Checking an install

Connected as the API role, this query must return no rows:

```sql
SELECT table_name, privilege_type
FROM information_schema.role_table_grants
WHERE grantee = current_user
  AND table_name IN ('privacy_consents', 'audit_logs', 'ai_scoring_audit_logs')
  AND privilege_type IN ('UPDATE', 'DELETE', 'TRUNCATE');
```

The API's startup log shows the same thing: with the roles above, it logs no warning about the
append-only tables.
