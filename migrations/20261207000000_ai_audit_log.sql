-- The hash-chained AI audit log, its erasable payloads, and the chain heads
-- (docs/specs/consent-privacy-and-ai-audit.md §4, §5.4, §5.4.1, §7.2; ADR 0004 §1-§5).
--
-- ai_scoring_audit_logs is append-only, like privacy_consents and audit_logs: it accepts INSERT and
-- SELECT only. The same three layers enforce it:
--
-- 1. Right after CREATE TABLE, UPDATE, DELETE, and TRUNCATE are revoked from PUBLIC and from every
--    role other than the owner that holds a grant on the table, including grants that
--    ALTER DEFAULT PRIVILEGES gave it. The DO block reads the grants from
--    information_schema.role_table_grants and names no role.
-- 2. A row trigger refuses UPDATE and DELETE, and a statement trigger refuses TRUNCATE, with
--    SQLSTATE 55000 (talvoro_append_only(), from the consent ledger's migration).
-- 3. A production deployment runs the API as a role that holds only SELECT and INSERT on it
--    (docs/deployment/database.md).
--
-- It holds no personal data: IDs, closed-set values, names Talvoro chooses (feature, gateway
-- purpose, provider, model, prompt version), the criteria and weights of the evaluation (they
-- describe the job, not the person), digests, the trace ID, and times. The evaluation itself,
-- which quotes the candidate, lives in ai_audit_payloads, which erasure deletes.
--
-- One hash chain per organization: row_hash = SHA-256(prev_hash || encoding(row)) over every
-- other column, in the versioned binary encoding of ADR 0004 §4 (chain_version 1 =
-- talvoro.ai-audit.v1). ai_audit_chain_heads holds each organization's last link; every append
-- locks it, links to it, and moves it forward in the same transaction.

CREATE TABLE ai_scoring_audit_logs (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('ai_scoring', 'interview_recording')),
    -- The granted ledger row that authorized the operation.
    consent_id uuid NOT NULL,
    -- Stable names chosen by Talvoro developers, never free text.
    feature text NOT NULL CHECK (feature ~ '^[a-z0-9_]+(\.[a-z0-9_]+)+$' AND length(feature) <= 64),
    llm_purpose text NOT NULL CHECK (llm_purpose ~ '^[a-z0-9_.-]{1,64}$'),
    provider text NOT NULL CHECK (provider ~ '^[a-z0-9_-]{1,32}$'),
    model text NOT NULL CHECK (length(model) BETWEEN 1 AND 200),
    prompt_version text NOT NULL CHECK (prompt_version ~ '^[A-Za-z0-9_.-]{1,64}$'),
    -- The criteria and weights, as the exact JSON bytes that were hashed (not jsonb, which
    -- reorders keys and rewrites numbers).
    weights text NOT NULL,
    -- HMAC-SHA-256(salt, canonical inputs): comparison only, never verified (decision B3).
    input_digest bytea NOT NULL CHECK (length(input_digest) = 32),
    -- HMAC-SHA-256(salt, outcome bytes).
    payload_digest bytea NOT NULL CHECK (length(payload_digest) = 32),
    usage_record_id uuid NOT NULL,
    -- The request ID Talvoro generated for the request or job, or an empty string.
    request_id text NOT NULL CHECK (request_id ~ '^[0-9a-f-]{0,36}$'),
    occurred_at timestamptz NOT NULL,
    chain_version integer NOT NULL CHECK (chain_version = 1),
    chain_seq bigint NOT NULL CHECK (chain_seq >= 1),
    prev_hash bytea NOT NULL CHECK (length(prev_hash) = 32),
    row_hash bytea NOT NULL CHECK (length(row_hash) = 32),
    UNIQUE (organization_id, chain_seq),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id),
    -- A mismatched consent reference is impossible: the grant is of this organization,
    -- candidate, and purpose.
    FOREIGN KEY (organization_id, candidate_id, purpose, consent_id)
        REFERENCES privacy_consents (organization_id, candidate_id, purpose, id)
);

REVOKE UPDATE, DELETE, TRUNCATE ON ai_scoring_audit_logs FROM PUBLIC;
DO $$
DECLARE
    grantee_name text;
BEGIN
    FOR grantee_name IN
        SELECT DISTINCT g.grantee
        FROM information_schema.role_table_grants g
        WHERE g.table_schema = current_schema()
          AND g.table_name = 'ai_scoring_audit_logs'
          AND g.privilege_type IN ('UPDATE', 'DELETE', 'TRUNCATE')
          AND g.grantee <> 'PUBLIC'
          AND g.grantee <> (SELECT pg_get_userbyid(c.relowner)
                            FROM pg_class c WHERE c.oid = 'ai_scoring_audit_logs'::regclass)
    LOOP
        EXECUTE format('REVOKE UPDATE, DELETE, TRUNCATE ON ai_scoring_audit_logs FROM %I',
                       grantee_name);
    END LOOP;
END
$$;

CREATE TRIGGER ai_scoring_audit_logs_append_only
    BEFORE UPDATE OR DELETE ON ai_scoring_audit_logs
    FOR EACH ROW EXECUTE FUNCTION talvoro_append_only();
CREATE TRIGGER ai_scoring_audit_logs_no_truncate
    BEFORE TRUNCATE ON ai_scoring_audit_logs
    FOR EACH STATEMENT EXECUTE FUNCTION talvoro_append_only();

-- ADR 0004 §2 item 5: an audit row is refused unless its consent is a granted ledger row of the
-- same organization, candidate, and purpose and is the latest ledger row of that pair. Expiry and
-- the minimum notice version stay in the application's guard: they depend on the injectable
-- clock and on the Country Pack.
CREATE FUNCTION talvoro_ai_audit_requires_latest_grant() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
DECLARE
    latest_id uuid;
    latest_action text;
BEGIN
    SELECT c.id, c.action INTO latest_id, latest_action
    FROM privacy_consents c
    WHERE c.organization_id = NEW.organization_id
      AND c.candidate_id = NEW.candidate_id
      AND c.purpose = NEW.purpose
    ORDER BY c.occurred_at DESC
    LIMIT 1;
    IF latest_id IS DISTINCT FROM NEW.consent_id OR latest_action IS DISTINCT FROM 'granted' THEN
        RAISE EXCEPTION 'ai_scoring_audit_logs: the consent is not the latest granted ledger row'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER ai_scoring_audit_logs_requires_latest_grant
    BEFORE INSERT ON ai_scoring_audit_logs
    FOR EACH ROW EXECUTE FUNCTION talvoro_ai_audit_requires_latest_grant();

-- A candidate's entries, newest first (the staff list and the portal).
CREATE INDEX ai_scoring_audit_logs_candidate_idx
    ON ai_scoring_audit_logs (organization_id, candidate_id, occurred_at DESC);

ALTER TABLE ai_scoring_audit_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_scoring_audit_logs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON ai_scoring_audit_logs
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

-- The erasable half of an entry: the evaluation, which quotes the candidate, and the salt of both
-- digests. Not append-only: erasure deletes a candidate's payloads, and the chained rows still
-- verify without them.
CREATE TABLE ai_audit_payloads (
    entry_id uuid PRIMARY KEY REFERENCES ai_scoring_audit_logs (id),
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    -- The exact JSON bytes that were hashed. Personal data.
    outcome text NOT NULL,
    salt bytea NOT NULL CHECK (length(salt) = 32),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id)
);

CREATE INDEX ai_audit_payloads_candidate_idx
    ON ai_audit_payloads (organization_id, candidate_id);

ALTER TABLE ai_audit_payloads ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_audit_payloads FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON ai_audit_payloads
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

-- Each organization's last link. Created on the first append with chain_seq 0 and 32 zero bytes.
CREATE TABLE ai_audit_chain_heads (
    organization_id uuid PRIMARY KEY REFERENCES organizations (id),
    chain_seq bigint NOT NULL CHECK (chain_seq >= 0),
    row_hash bytea NOT NULL CHECK (length(row_hash) = 32)
);

ALTER TABLE ai_audit_chain_heads ENABLE ROW LEVEL SECURITY;
ALTER TABLE ai_audit_chain_heads FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON ai_audit_chain_heads
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
