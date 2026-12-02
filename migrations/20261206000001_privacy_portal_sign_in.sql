-- Privacy portal sign-in by magic link (docs/specs/consent-privacy-and-ai-audit.md §5.7, §7.3;
-- ADR 0004 §6).
--
-- Tokens are stored as ADR 0003 stores invitation and session tokens: 32 random bytes, only
-- their SHA-256, looked up by indexed equality. A link opens a session for exactly one candidate.
-- Expired links and sessions are deleted by the existing purge job.

CREATE TABLE portal_links (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    token_sha256 bytea NOT NULL UNIQUE CHECK (octet_length(token_sha256) = 32),
    -- The Message-ID Talvoro generated for the email that carries the link.
    message_id text NOT NULL CHECK (message_id ~ '^[A-Za-z0-9._-]{1,128}@[A-Za-z0-9.-]{1,253}$'),
    created_at timestamptz NOT NULL,
    -- 24 hours after creation.
    expires_at timestamptz NOT NULL,
    -- Set once, by the redemption that opens a session.
    used_at timestamptz,
    CHECK (expires_at > created_at),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id)
);

CREATE INDEX portal_links_candidate_idx
    ON portal_links (organization_id, business_unit_id, candidate_id);
CREATE INDEX portal_links_expires_idx ON portal_links (expires_at);

ALTER TABLE portal_links ENABLE ROW LEVEL SECURITY;
ALTER TABLE portal_links FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON portal_links
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

CREATE TABLE portal_sessions (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    token_sha256 bytea NOT NULL UNIQUE CHECK (octet_length(token_sha256) = 32),
    -- Copied from the link that opened the session; every consent the session writes stores it.
    evidence_message_id text NOT NULL
        CHECK (evidence_message_id ~ '^[A-Za-z0-9._-]{1,128}@[A-Za-z0-9.-]{1,253}$'),
    created_at timestamptz NOT NULL,
    -- When the idle expiry was last extended, at most once per minute.
    last_seen_at timestamptz NOT NULL,
    idle_expires_at timestamptz NOT NULL,
    absolute_expires_at timestamptz NOT NULL,
    CHECK (idle_expires_at <= absolute_expires_at),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id)
);

CREATE INDEX portal_sessions_candidate_idx
    ON portal_sessions (organization_id, business_unit_id, candidate_id);
CREATE INDEX portal_sessions_idle_idx ON portal_sessions (idle_expires_at);

ALTER TABLE portal_sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE portal_sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON portal_sessions
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
