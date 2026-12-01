-- Business unit memberships and the last `business_units` rules (docs/specs/multi-tenant-workspaces.md
-- §5.2, §5.4, §6; ADR 0003 §1-§2).
--
-- A membership gives a `member` user one business unit role in one unit. Its organization must
-- equal both its user's and its unit's: the composite foreign keys on (organization_id, user_id)
-- and (organization_id, business_unit_id) make the database reject anything else.

-- Every `business_units` column of §5.2 exists since the tenancy migration. Names are stored
-- trimmed, as organization names are.
ALTER TABLE business_units
    ADD CONSTRAINT business_units_name_trimmed CHECK (name = btrim(name));

CREATE TABLE business_unit_memberships (
    organization_id uuid NOT NULL REFERENCES organizations (id),
    user_id uuid NOT NULL,
    business_unit_id uuid NOT NULL,
    -- `client_reviewer` is the Enterprise role; the API decides who may assign it (spec §9.1).
    role text NOT NULL
        CHECK (role IN ('recruiter', 'hiring_manager', 'interviewer', 'client_reviewer')),
    created_at timestamptz NOT NULL,
    -- One role per user per unit.
    PRIMARY KEY (user_id, business_unit_id),
    FOREIGN KEY (organization_id, user_id) REFERENCES users (organization_id, id) ON DELETE CASCADE,
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id)
);

CREATE INDEX business_unit_memberships_unit_idx
    ON business_unit_memberships (organization_id, business_unit_id);
CREATE INDEX business_unit_memberships_user_idx
    ON business_unit_memberships (organization_id, user_id);

ALTER TABLE business_unit_memberships ENABLE ROW LEVEL SECURITY;
ALTER TABLE business_unit_memberships FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON business_unit_memberships
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
