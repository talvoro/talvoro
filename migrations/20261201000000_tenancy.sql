-- Tenants, business units, users, sessions, login throttling, and the foreign keys of the LLM
-- metering tables (docs/specs/multi-tenant-workspaces.md §5, ADR 0003 §1-§3).
--
-- Every table with an `organization_id` column, and `organizations` itself on `id`, has
-- row-level security enabled and forced with the `tenant_isolation` policy. The policy reads two
-- transaction-local settings: `talvoro.organization_id` (a tenant transaction) and
-- `talvoro.system_access` (a system transaction). Without either, it matches no row.
-- The LLM metering tables stay exempt (ADR 0003 §1).

CREATE FUNCTION talvoro_current_organization() RETURNS uuid
    LANGUAGE sql STABLE
    AS $$ SELECT NULLIF(current_setting('talvoro.organization_id', true), '')::uuid $$;

CREATE FUNCTION talvoro_system_access() RETURNS boolean
    LANGUAGE sql STABLE
    AS $$ SELECT COALESCE(current_setting('talvoro.system_access', true) = 'on', false) $$;

-- The tenant. The slug is globally unique and fixed after creation.
CREATE TABLE organizations (
    id uuid PRIMARY KEY,
    slug text NOT NULL UNIQUE
        CHECK (slug ~ '^[a-z0-9][a-z0-9-]{1,61}[a-z0-9]$'),
    name text NOT NULL
        CHECK (char_length(name) BETWEEN 1 AND 120 AND name = btrim(name)),
    created_at timestamptz NOT NULL
);

CREATE TABLE business_units (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    country_code text NOT NULL CHECK (country_code ~ '^[A-Z]{2}$'),
    tax_id text,
    currency_code text NOT NULL CHECK (currency_code ~ '^[A-Z]{3}$'),
    distance_unit text NOT NULL CHECK (distance_unit IN ('km', 'mi')),
    is_external_client boolean NOT NULL DEFAULT false,
    branding_config jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(branding_config) = 'object'),
    archived_at timestamptz,
    created_at timestamptz NOT NULL,
    -- The target of composite foreign keys that keep a row's organization equal to its unit's.
    UNIQUE (organization_id, id)
);

CREATE UNIQUE INDEX business_units_active_name_idx
    ON business_units (organization_id, lower(name)) WHERE archived_at IS NULL;

-- A user belongs to exactly one organization. Email is unique per organization, not globally.
CREATE TABLE users (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    -- Stored trimmed and lowercased.
    email text NOT NULL CHECK (char_length(email) BETWEEN 3 AND 254),
    display_name text NOT NULL CHECK (char_length(display_name) BETWEEN 1 AND 120),
    -- An Argon2id PHC string; null until the user sets a password.
    password_hash text,
    org_role text NOT NULL CHECK (org_role IN ('owner', 'admin', 'member')),
    status text NOT NULL CHECK (status IN ('active', 'deactivated')),
    last_sign_in_at timestamptz,
    created_at timestamptz NOT NULL,
    UNIQUE (organization_id, email),
    UNIQUE (organization_id, id)
);

-- Server-side browser sessions. Only the SHA-256 of the 32-byte token is stored; no IP address
-- or user agent. `idle_expires_at` never passes `absolute_expires_at`.
CREATE TABLE sessions (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    user_id uuid NOT NULL,
    token_hash bytea NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    created_at timestamptz NOT NULL,
    last_seen_at timestamptz NOT NULL,
    idle_expires_at timestamptz NOT NULL,
    absolute_expires_at timestamptz NOT NULL,
    CHECK (idle_expires_at <= absolute_expires_at),
    FOREIGN KEY (organization_id, user_id) REFERENCES users (organization_id, id) ON DELETE CASCADE
);

CREATE INDEX sessions_user_idx ON sessions (organization_id, user_id);
CREATE INDEX sessions_idle_expires_at_idx ON sessions (idle_expires_at);

-- Failed sign-in counters, one row per key per fixed 15-minute window (UTC), shared by every API
-- process. The key is a SHA-256 of the (organization slug, email) pair or of the client IP,
-- never the slug, email, or address in clear. No `organization_id`: the attempt may name an
-- organization that does not exist.
CREATE TABLE login_throttle_windows (
    key_hash bytea NOT NULL CHECK (octet_length(key_hash) = 32),
    window_start timestamptz NOT NULL,
    failures integer NOT NULL CHECK (failures >= 0),
    PRIMARY KEY (key_hash, window_start)
);

CREATE INDEX login_throttle_windows_window_start_idx ON login_throttle_windows (window_start);

-- §5.7: the LLM metering tables reference organizations. A row for an organization that does
-- not exist stops the migration and names its table; no row is ever deleted here. The foreign
-- keys have no ON DELETE action. These checks run before row-level security is enabled on
-- `organizations`, so they see every organization.
DO $$
DECLARE
    metering_table text;
    orphaned boolean;
BEGIN
    FOREACH metering_table IN ARRAY ARRAY[
        'llm_token_budgets', 'llm_token_budget_overrides', 'llm_rate_windows', 'llm_usage_records'
    ] LOOP
        EXECUTE format(
            'SELECT EXISTS (SELECT 1 FROM %I m WHERE NOT EXISTS '
            '(SELECT 1 FROM organizations o WHERE o.id = m.organization_id))',
            metering_table
        ) INTO orphaned;
        IF orphaned THEN
            RAISE EXCEPTION '% has rows for an organization that does not exist', metering_table
                USING ERRCODE = 'foreign_key_violation';
        END IF;
    END LOOP;
END
$$;

ALTER TABLE llm_token_budgets
    ADD CONSTRAINT llm_token_budgets_organization_id_fkey
    FOREIGN KEY (organization_id) REFERENCES organizations (id);
ALTER TABLE llm_token_budget_overrides
    ADD CONSTRAINT llm_token_budget_overrides_organization_id_fkey
    FOREIGN KEY (organization_id) REFERENCES organizations (id);
ALTER TABLE llm_rate_windows
    ADD CONSTRAINT llm_rate_windows_organization_id_fkey
    FOREIGN KEY (organization_id) REFERENCES organizations (id);
ALTER TABLE llm_usage_records
    ADD CONSTRAINT llm_usage_records_organization_id_fkey
    FOREIGN KEY (organization_id) REFERENCES organizations (id);

-- Row-level security, forced so that the table owner (the application role) is subject to it.
ALTER TABLE organizations ENABLE ROW LEVEL SECURITY;
ALTER TABLE organizations FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON organizations
    USING (id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE business_units ENABLE ROW LEVEL SECURITY;
ALTER TABLE business_units FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON business_units
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE users ENABLE ROW LEVEL SECURITY;
ALTER TABLE users FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON users
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE sessions ENABLE ROW LEVEL SECURITY;
ALTER TABLE sessions FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON sessions
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
