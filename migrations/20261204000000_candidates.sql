-- Candidate records and the business unit privacy contact
-- (docs/specs/consent-privacy-and-ai-audit.md §5.1, §5.2; ADR 0003 §1).
--
-- A candidate belongs to one business unit, fixed after creation: the composite foreign key on
-- (organization_id, business_unit_id) keeps its organization equal to its unit's, and a trigger
-- refuses any change of either column. `anonymized_at` is set once by erasure and never cleared;
-- the same trigger enforces it. Every PII column is null only after anonymization.

-- The address notices show as the controller's privacy contact. Stored trimmed and lowercased.
ALTER TABLE business_units
    ADD COLUMN privacy_contact_email text
        CHECK (privacy_contact_email IS NULL
               OR (char_length(privacy_contact_email) BETWEEN 3 AND 254
                   AND privacy_contact_email = lower(btrim(privacy_contact_email))));

CREATE TABLE candidates (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    -- 1 to 200 characters, trimmed.
    full_name text
        CHECK (full_name IS NULL
               OR (char_length(full_name) BETWEEN 1 AND 200 AND full_name = btrim(full_name))),
    -- Trimmed and lowercased.
    email text
        CHECK (email IS NULL
               OR (char_length(email) BETWEEN 3 AND 254 AND email = lower(btrim(email)))),
    -- E.164.
    phone text CHECK (phone IS NULL OR phone ~ '^\+[1-9][0-9]{1,14}$'),
    -- Country of residence, ISO 3166-1 alpha-2: selects the second privacy profile.
    country_code text CHECK (country_code IS NULL OR country_code ~ '^[A-Z]{2}$'),
    locale text NOT NULL DEFAULT 'en-US' CHECK (locale IN ('en-US', 'pt-BR')),
    -- The principal that created it: { kind: "user" | "api_key", id }.
    created_by jsonb NOT NULL
        CHECK (jsonb_typeof(created_by) = 'object'
               AND created_by ->> 'kind' IN ('user', 'api_key')
               AND (created_by ->> 'id') IS NOT NULL),
    last_activity_at timestamptz NOT NULL,
    -- Derived from the effective privacy profile (spec §6.4).
    retention_until timestamptz NOT NULL,
    anonymized_at timestamptz,
    created_at timestamptz NOT NULL,
    CHECK (anonymized_at IS NOT NULL OR (full_name IS NOT NULL AND email IS NOT NULL)),
    -- The target of the composite foreign keys of the tables that hold data about a candidate.
    UNIQUE (organization_id, business_unit_id, id),
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id)
);

-- An email is used once per unit among candidates that are not anonymized.
CREATE UNIQUE INDEX candidates_unit_email_idx
    ON candidates (organization_id, business_unit_id, email) WHERE anonymized_at IS NULL;
-- The unit's list, newest first.
CREATE INDEX candidates_unit_created_idx
    ON candidates (organization_id, business_unit_id, created_at DESC, id DESC);

CREATE FUNCTION talvoro_candidates_fixed_columns() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    IF NEW.organization_id <> OLD.organization_id
       OR NEW.business_unit_id <> OLD.business_unit_id THEN
        RAISE EXCEPTION 'a candidate''s business unit is fixed after creation'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    IF OLD.anonymized_at IS NOT NULL AND NEW.anonymized_at IS DISTINCT FROM OLD.anonymized_at THEN
        RAISE EXCEPTION 'a candidate''s anonymization is never undone'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER candidates_fixed_columns
    BEFORE UPDATE ON candidates
    FOR EACH ROW EXECUTE FUNCTION talvoro_candidates_fixed_columns();

ALTER TABLE candidates ENABLE ROW LEVEL SECURITY;
ALTER TABLE candidates FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON candidates
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
