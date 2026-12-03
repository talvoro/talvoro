-- Jobs (requisitions) and their openings (docs/specs/job-requisitions.md §5.1, §5.2; ADR 0005 §1).
--
-- A job belongs to one business unit, fixed after creation: the composite foreign key on
-- (organization_id, business_unit_id) keeps its organization equal to its unit's, and a trigger
-- refuses any change of either column. An opening belongs to one job of the same unit, through
-- the composite foreign key on (organization_id, business_unit_id, job_id), also fixed.
--
-- Every closed set of values has a CHECK constraint. The status columns are written only by the
-- job workflow module (ADR 0005 §1); the constraints below are its backstops, not the gate:
-- `filled_at` is set exactly while a job (or an opening) is filled, `closed_at` exactly while a
-- job is closed, `cancelled_at` exactly while an opening is cancelled, and an open or filled job
-- has been approved (`opened_at`).

CREATE TABLE jobs (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    status text NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'pending_approval', 'open', 'closed', 'filled')),
    -- 1 to 200 characters, trimmed.
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200 AND title = btrim(title)),
    language text NOT NULL DEFAULT 'en-US' CHECK (language IN ('en-US', 'pt-BR')),
    -- A contract type ID of the pack of `location_country_code` (checked by the application,
    -- which knows the packs).
    contract_type text CHECK (contract_type IS NULL OR contract_type ~ '^[a-z][a-z0-9_]*$'),
    workplace_type text NOT NULL DEFAULT 'onsite'
        CHECK (workplace_type IN ('onsite', 'hybrid', 'remote')),
    -- ISO 3166-1 alpha-2: the country of employment.
    location_country_code text NOT NULL CHECK (location_country_code ~ '^[A-Z]{2}$'),
    -- ISO 3166-2, a subdivision of that country.
    location_subdivision_code text
        CHECK (location_subdivision_code IS NULL
               OR (location_subdivision_code ~ '^[A-Z]{2}-[A-Z0-9]{1,3}$'
                   AND left(location_subdivision_code, 2) = location_country_code)),
    -- 1 to 120 characters, trimmed.
    location_city text
        CHECK (location_city IS NULL
               OR (char_length(location_city) BETWEEN 1 AND 120
                   AND location_city = btrim(location_city))),
    -- Minor units of `currency` (spec §4). Both set or both null, with a period exactly when set.
    salary_min_cents bigint,
    salary_max_cents bigint,
    -- ISO 4217 alphabetic code.
    currency text NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    salary_period text CHECK (salary_period IN ('year', 'month', 'week', 'day', 'hour')),
    -- Plain text, never rendered as HTML.
    description text NOT NULL DEFAULT '' CHECK (char_length(description) <= 20000),
    -- { criteria: [ { id, name, description, weight, must_have } ] }
    requirements_json jsonb NOT NULL DEFAULT '{"criteria": []}'
        CHECK (jsonb_typeof(requirements_json) = 'object'
               AND jsonb_typeof(requirements_json -> 'criteria') = 'array'
               AND jsonb_array_length(requirements_json -> 'criteria') <= 20),
    -- [ { id, question, disqualifying_answer } ]
    knockout_questions jsonb NOT NULL DEFAULT '[]'
        CHECK (jsonb_typeof(knockout_questions) = 'array'
               AND jsonb_array_length(knockout_questions) <= 10),
    -- { attributes: [ { id, name, description, criterion_id } ] }
    scorecard_template jsonb NOT NULL DEFAULT '{"attributes": []}'
        CHECK (jsonb_typeof(scorecard_template) = 'object'
               AND jsonb_typeof(scorecard_template -> 'attributes') = 'array'
               AND jsonb_array_length(scorecard_template -> 'attributes') <= 20),
    -- Only `off` until ATS-013 adds its modes.
    autopilot_mode text NOT NULL DEFAULT 'off' CHECK (autopilot_mode IN ('off')),
    -- The principal that created it: { kind: "user" | "api_key", id }.
    created_by jsonb NOT NULL
        CHECK (jsonb_typeof(created_by) = 'object'
               AND created_by ->> 'kind' IN ('user', 'api_key')
               AND (created_by ->> 'id') IS NOT NULL),
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    -- The latest approval.
    opened_at timestamptz,
    closed_at timestamptz,
    filled_at timestamptz,
    CHECK ((salary_min_cents IS NULL) = (salary_max_cents IS NULL)),
    CHECK ((salary_min_cents IS NULL) = (salary_period IS NULL)),
    CHECK (salary_min_cents IS NULL
           OR (salary_min_cents >= 0 AND salary_min_cents <= salary_max_cents
               AND salary_max_cents <= 100000000000)),
    CHECK ((status = 'filled') = (filled_at IS NOT NULL)),
    CHECK ((status = 'closed') = (closed_at IS NOT NULL)),
    CHECK (status NOT IN ('open', 'filled') OR opened_at IS NOT NULL),
    -- The target of the composite foreign keys of the tables that hold data about a job.
    UNIQUE (organization_id, business_unit_id, id),
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id)
);

-- The unit's list, newest first.
CREATE INDEX jobs_unit_created_idx
    ON jobs (organization_id, business_unit_id, created_at DESC, id DESC);

CREATE TABLE job_openings (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    job_id uuid NOT NULL,
    status text NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'filled', 'cancelled')),
    target_start_date date,
    created_at timestamptz NOT NULL,
    filled_at timestamptz,
    cancelled_at timestamptz,
    CHECK ((status = 'filled') = (filled_at IS NOT NULL)),
    CHECK ((status = 'cancelled') = (cancelled_at IS NOT NULL)),
    FOREIGN KEY (organization_id, business_unit_id) REFERENCES business_units (organization_id, id),
    FOREIGN KEY (organization_id, business_unit_id, job_id)
        REFERENCES jobs (organization_id, business_unit_id, id)
);

-- A job's openings, in a fixed order.
CREATE INDEX job_openings_job_idx
    ON job_openings (organization_id, business_unit_id, job_id, created_at, id);

CREATE FUNCTION talvoro_jobs_fixed_columns() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    IF NEW.organization_id <> OLD.organization_id
       OR NEW.business_unit_id <> OLD.business_unit_id THEN
        RAISE EXCEPTION 'a job''s business unit is fixed after creation'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER jobs_fixed_columns
    BEFORE UPDATE ON jobs
    FOR EACH ROW EXECUTE FUNCTION talvoro_jobs_fixed_columns();

CREATE FUNCTION talvoro_job_openings_fixed_columns() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
    IF NEW.organization_id <> OLD.organization_id
       OR NEW.business_unit_id <> OLD.business_unit_id
       OR NEW.job_id <> OLD.job_id THEN
        RAISE EXCEPTION 'an opening''s job is fixed after creation'
            USING ERRCODE = 'integrity_constraint_violation';
    END IF;
    RETURN NEW;
END
$$;

CREATE TRIGGER job_openings_fixed_columns
    BEFORE UPDATE ON job_openings
    FOR EACH ROW EXECUTE FUNCTION talvoro_job_openings_fixed_columns();

ALTER TABLE jobs ENABLE ROW LEVEL SECURITY;
ALTER TABLE jobs FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON jobs
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));

ALTER TABLE job_openings ENABLE ROW LEVEL SECURITY;
ALTER TABLE job_openings FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON job_openings
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
