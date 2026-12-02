-- The consent ledger and the compliance audit trail
-- (docs/specs/consent-privacy-and-ai-audit.md §4, §5.3, §5.5; ADR 0004 §1, §3).
--
-- Both tables are append-only: they accept INSERT and SELECT only. Three layers enforce it:
--
-- 1. Right after each CREATE TABLE, UPDATE, DELETE, and TRUNCATE are revoked from PUBLIC and from
--    every role other than the owner that holds a grant on the table, including grants that
--    ALTER DEFAULT PRIVILEGES gave it. The DO block reads the grants from
--    information_schema.role_table_grants and names no role.
-- 2. A row trigger refuses UPDATE and DELETE, and a statement trigger refuses TRUNCATE, with
--    SQLSTATE 55000 and the table's name, for every role, the owner included.
-- 3. A production deployment runs the API as a role that does not own the tables and holds only
--    SELECT and INSERT on them (docs/deployment/database.md). The API warns at startup while its
--    role can still change them.
--
-- Neither table holds personal data: candidates are referenced by ID only, and no name, email,
-- phone, IP address, user agent, or free text is stored. Erasure therefore never needs to change
-- a row of either table.

CREATE FUNCTION talvoro_append_only() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    RAISE EXCEPTION '% is append-only: % is not allowed', TG_TABLE_NAME, TG_OP
        USING ERRCODE = 'object_not_in_prerequisite_state';
END
$$;

-- One row per consent event. The current state of a (candidate, purpose) pair is its latest row,
-- by occurred_at: every writer locks the candidate's row first and writes a time strictly after
-- the pair's latest row, so the order is total.
CREATE TABLE privacy_consents (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('ai_scoring', 'interview_recording', 'talent_pool')),
    action text NOT NULL CHECK (action IN ('granted', 'withdrawn', 'expired')),
    -- The pack whose notice was shown.
    notice_pack_id text NOT NULL CHECK (notice_pack_id ~ '^[a-z]{2,16}$'),
    notice_version integer NOT NULL CHECK (notice_version >= 1),
    -- SHA-256 of the notice template as shown, in the shown locale: 64 lowercase hex digits.
    notice_sha256 text NOT NULL CHECK (notice_sha256 ~ '^[0-9a-f]{64}$'),
    locale text NOT NULL CHECK (locale IN ('en-US', 'pt-BR')),
    source text NOT NULL CHECK (source IN ('portal')),
    -- The Message-ID Talvoro generated for the magic link email that opened the portal session.
    evidence_message_id text
        CHECK (evidence_message_id IS NULL
               OR evidence_message_id ~ '^[A-Za-z0-9._-]{1,128}@[A-Za-z0-9.-]{1,253}$'),
    -- For grants of purposes with a validity period.
    expires_at timestamptz,
    occurred_at timestamptz NOT NULL,
    CHECK (action <> 'expired' OR evidence_message_id IS NULL),
    CHECK (action = 'granted' OR expires_at IS NULL),
    -- The latest row of a pair is unambiguous.
    UNIQUE (organization_id, candidate_id, purpose, occurred_at),
    -- The target of the AI audit log's composite foreign key (spec §5.4).
    UNIQUE (organization_id, candidate_id, purpose, id),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id)
);

REVOKE UPDATE, DELETE, TRUNCATE ON privacy_consents FROM PUBLIC;
DO $$
DECLARE
    grantee_name text;
BEGIN
    FOR grantee_name IN
        SELECT DISTINCT g.grantee
        FROM information_schema.role_table_grants g
        WHERE g.table_schema = current_schema()
          AND g.table_name = 'privacy_consents'
          AND g.privilege_type IN ('UPDATE', 'DELETE', 'TRUNCATE')
          AND g.grantee <> 'PUBLIC'
          AND g.grantee <> (SELECT pg_get_userbyid(c.relowner)
                            FROM pg_class c WHERE c.oid = 'privacy_consents'::regclass)
    LOOP
        EXECUTE format('REVOKE UPDATE, DELETE, TRUNCATE ON privacy_consents FROM %I', grantee_name);
    END LOOP;
END
$$;

CREATE TRIGGER privacy_consents_append_only
    BEFORE UPDATE OR DELETE ON privacy_consents
    FOR EACH ROW EXECUTE FUNCTION talvoro_append_only();
CREATE TRIGGER privacy_consents_no_truncate
    BEFORE TRUNCATE ON privacy_consents
    FOR EACH STATEMENT EXECUTE FUNCTION talvoro_append_only();

-- The latest row per pair, and a candidate's ledger.
CREATE INDEX privacy_consents_pair_idx
    ON privacy_consents (organization_id, candidate_id, purpose, occurred_at DESC);

ALTER TABLE privacy_consents ENABLE ROW LEVEL SECURITY;
ALTER TABLE privacy_consents FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON privacy_consents
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

-- One row per privacy-relevant action by staff, candidates, and the system (spec §7.7).
CREATE TABLE audit_logs (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid,
    -- { kind: "user" | "api_key" | "candidate" | "system", id }; id is null for the system.
    actor jsonb NOT NULL
        CHECK (jsonb_typeof(actor) = 'object'
               AND actor ->> 'kind' IN ('user', 'api_key', 'candidate', 'system')
               AND ((actor ->> 'kind') = 'system') = ((actor ->> 'id') IS NULL)),
    -- One of the actions of spec §7.7, such as consent.granted.
    action text NOT NULL CHECK (action ~ '^[a-z_]+(\.[a-z_]+)+$'),
    -- { kind, id }, such as { kind: "candidate", id }.
    subject jsonb NOT NULL
        CHECK (jsonb_typeof(subject) = 'object'
               AND (subject ->> 'kind') ~ '^[a-z_]+$'
               AND (subject ->> 'id') IS NOT NULL),
    -- Typed per action: IDs, purposes, versions, and outcomes only.
    details jsonb NOT NULL CHECK (jsonb_typeof(details) = 'object'),
    -- The request ID Talvoro generated (a UUID), or null.
    trace_id text CHECK (trace_id IS NULL OR trace_id ~ '^[0-9a-f-]{36}$'),
    occurred_at timestamptz NOT NULL,
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id)
);

REVOKE UPDATE, DELETE, TRUNCATE ON audit_logs FROM PUBLIC;
DO $$
DECLARE
    grantee_name text;
BEGIN
    FOR grantee_name IN
        SELECT DISTINCT g.grantee
        FROM information_schema.role_table_grants g
        WHERE g.table_schema = current_schema()
          AND g.table_name = 'audit_logs'
          AND g.privilege_type IN ('UPDATE', 'DELETE', 'TRUNCATE')
          AND g.grantee <> 'PUBLIC'
          AND g.grantee <> (SELECT pg_get_userbyid(c.relowner)
                            FROM pg_class c WHERE c.oid = 'audit_logs'::regclass)
    LOOP
        EXECUTE format('REVOKE UPDATE, DELETE, TRUNCATE ON audit_logs FROM %I', grantee_name);
    END LOOP;
END
$$;

CREATE TRIGGER audit_logs_append_only
    BEFORE UPDATE OR DELETE ON audit_logs
    FOR EACH ROW EXECUTE FUNCTION talvoro_append_only();
CREATE TRIGGER audit_logs_no_truncate
    BEFORE TRUNCATE ON audit_logs
    FOR EACH STATEMENT EXECUTE FUNCTION talvoro_append_only();

-- The trail, newest first; and the rows about one subject.
CREATE INDEX audit_logs_org_occurred_idx ON audit_logs (organization_id, occurred_at DESC, id DESC);
CREATE INDEX audit_logs_subject_idx
    ON audit_logs (organization_id, (subject ->> 'kind'), (subject ->> 'id'), occurred_at DESC);

ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_logs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON audit_logs
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
