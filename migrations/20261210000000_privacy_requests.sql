-- Candidate rights requests (consent and privacy spec §5.6, §7.5).
-- A review may reference only an evaluation of the same candidate.
ALTER TABLE ai_scoring_audit_logs
    ADD UNIQUE (organization_id, business_unit_id, candidate_id, id);

CREATE TABLE privacy_requests (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL REFERENCES organizations (id),
    business_unit_id uuid NOT NULL,
    candidate_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('export', 'erasure', 'human_review', 'dispute')),
    status text NOT NULL CHECK (status IN ('open', 'scheduled', 'completed', 'rejected')),
    ai_audit_entry_id uuid,
    message text CHECK (char_length(message) BETWEEN 1 AND 2000),
    resolution text CHECK (resolution IN ('confirmed', 'changed', 'not_applicable')),
    response text CHECK (char_length(response) BETWEEN 1 AND 4000),
    resolved_by uuid,
    requested_by text NOT NULL CHECK (requested_by IN ('candidate', 'staff')),
    due_at timestamptz NOT NULL,
    execute_after timestamptz,
    created_at timestamptz NOT NULL,
    completed_at timestamptz,
    FOREIGN KEY (organization_id, business_unit_id, candidate_id)
        REFERENCES candidates (organization_id, business_unit_id, id),
    FOREIGN KEY (organization_id, business_unit_id, candidate_id, ai_audit_entry_id)
        REFERENCES ai_scoring_audit_logs (organization_id, business_unit_id, candidate_id, id),
    FOREIGN KEY (organization_id, resolved_by) REFERENCES users (organization_id, id),
    CHECK (ai_audit_entry_id IS NULL OR kind = 'human_review'),
    CHECK (status <> 'scheduled' OR (kind = 'erasure' AND execute_after IS NOT NULL)),
    CHECK (status <> 'rejected' OR kind IN ('human_review', 'dispute')),
    CHECK ((status IN ('completed', 'rejected')) = (completed_at IS NOT NULL))
);

CREATE INDEX privacy_requests_candidate_idx
    ON privacy_requests (organization_id, business_unit_id, candidate_id, created_at DESC, id DESC);
CREATE INDEX privacy_requests_register_idx
    ON privacy_requests (organization_id, created_at DESC, id DESC);

ALTER TABLE privacy_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE privacy_requests FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON privacy_requests
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
