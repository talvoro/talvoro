-- Invitations, their intended memberships, password reset tokens, and password reset throttling
-- (docs/specs/multi-tenant-workspaces.md §5.6, §7.4, §7.5; ADR 0003 §1, §3).
--
-- Invitation and reset tokens are 32 random bytes sent only in an email link; these tables store
-- their SHA-256, never the token. Every table with an `organization_id` has row-level security
-- enabled and forced with the `tenant_isolation` policy. Composite foreign keys keep an
-- invitation's inviter, its memberships' units, and a reset token's user in the row's own
-- organization.

CREATE TABLE invitations (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    -- Trimmed and lowercased.
    email text NOT NULL CHECK (char_length(email) BETWEEN 3 AND 254),
    org_role text NOT NULL CHECK (org_role IN ('owner', 'admin', 'member')),
    invited_by uuid NOT NULL,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL,
    -- When the current link was sent; a resend moves it.
    sent_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    accepted_at timestamptz,
    revoked_at timestamptz,
    CHECK (expires_at > sent_at),
    CHECK (accepted_at IS NULL OR revoked_at IS NULL),
    UNIQUE (organization_id, id),
    FOREIGN KEY (organization_id, invited_by) REFERENCES users (organization_id, id)
);

-- At most one pending invitation per address and organization: a re-invitation revokes the old
-- one first (spec §7.5).
CREATE UNIQUE INDEX invitations_pending_email_idx
    ON invitations (organization_id, email) WHERE accepted_at IS NULL AND revoked_at IS NULL;

-- The business unit roles an invitation grants on acceptance. Only `member` invitations have
-- them.
CREATE TABLE invitation_memberships (
    organization_id uuid NOT NULL REFERENCES organizations (id),
    invitation_id uuid NOT NULL,
    business_unit_id uuid NOT NULL,
    role text NOT NULL
        CHECK (role IN ('recruiter', 'hiring_manager', 'interviewer', 'client_reviewer')),
    PRIMARY KEY (invitation_id, business_unit_id),
    FOREIGN KEY (organization_id, invitation_id) REFERENCES invitations (organization_id, id)
        ON DELETE CASCADE,
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id)
);

CREATE INDEX invitation_memberships_unit_idx
    ON invitation_memberships (organization_id, business_unit_id);

-- Single-use, one-hour password reset links. Requesting a new link deletes the user's unused
-- ones, so at most one works at a time.
CREATE TABLE password_reset_tokens (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    user_id uuid NOT NULL,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    used_at timestamptz,
    CHECK (expires_at > created_at),
    FOREIGN KEY (organization_id, user_id) REFERENCES users (organization_id, id) ON DELETE CASCADE
);

CREATE INDEX password_reset_tokens_user_idx ON password_reset_tokens (organization_id, user_id);
CREATE INDEX password_reset_tokens_expires_at_idx ON password_reset_tokens (expires_at);

-- Password reset request counters, one row per key per fixed one-hour window (UTC): requests per
-- client IP, and emails per (organization slug, email). Keys are SHA-256 hashes with a domain
-- prefix, never the slug, email, or address in clear. No `organization_id`: a request may name
-- an organization that does not exist. Kept apart from `login_throttle_windows`, whose windows
-- last 15 minutes and are purged on that schedule.
CREATE TABLE password_reset_windows (
    key_hash bytea NOT NULL CHECK (octet_length(key_hash) = 32),
    window_start timestamptz NOT NULL,
    count integer NOT NULL CHECK (count >= 0),
    PRIMARY KEY (key_hash, window_start)
);

CREATE INDEX password_reset_windows_window_start_idx ON password_reset_windows (window_start);

ALTER TABLE invitations ENABLE ROW LEVEL SECURITY;
ALTER TABLE invitations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON invitations
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE invitation_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE invitation_memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON invitation_memberships
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE password_reset_tokens ENABLE ROW LEVEL SECURITY;
ALTER TABLE password_reset_tokens FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON password_reset_tokens
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
