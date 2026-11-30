-- LLM gateway guardrails and usage records (spec §5.6, Board decision D2).
--
-- `organization_id` has no foreign key yet: organizations arrive with tenants (ATS-001), which
-- adds the foreign keys. Window starts are UTC instants. No table stores provider keys.

-- One row per organization per budget window (UTC calendar month).
CREATE TABLE llm_token_budgets (
    organization_id uuid NOT NULL,
    window_start timestamptz NOT NULL,
    -- Tokens the provider reported for settled calls.
    used_tokens bigint NOT NULL DEFAULT 0 CHECK (used_tokens >= 0),
    -- Tokens held by calls in flight.
    reserved_tokens bigint NOT NULL DEFAULT 0 CHECK (reserved_tokens >= 0),
    PRIMARY KEY (organization_id, window_start)
);

-- A per-organization monthly token budget that replaces the configured default.
CREATE TABLE llm_token_budget_overrides (
    organization_id uuid PRIMARY KEY,
    monthly_token_budget bigint NOT NULL CHECK (monthly_token_budget >= 0)
);

-- One row per organization per rate window (UTC minute). A periodic job deletes past windows.
CREATE TABLE llm_rate_windows (
    organization_id uuid NOT NULL,
    window_start timestamptz NOT NULL,
    calls integer NOT NULL CHECK (calls >= 0),
    PRIMARY KEY (organization_id, window_start)
);

CREATE INDEX llm_rate_windows_window_start_idx ON llm_rate_windows (window_start);

-- One row per gateway call. Never prompt text, output text, or candidate data.
CREATE TABLE llm_usage_records (
    id uuid PRIMARY KEY,
    organization_id uuid NOT NULL,
    purpose text NOT NULL,
    operation text NOT NULL,
    provider text,
    model text,
    input_tokens bigint NOT NULL CHECK (input_tokens >= 0),
    output_tokens bigint NOT NULL CHECK (output_tokens >= 0),
    attempts integer NOT NULL CHECK (attempts >= 0),
    truncated_inputs integer NOT NULL CHECK (truncated_inputs >= 0),
    duration_ms bigint NOT NULL CHECK (duration_ms >= 0),
    outcome text NOT NULL,
    request_id text NOT NULL,
    occurred_at timestamptz NOT NULL
);

CREATE INDEX llm_usage_records_organization_idx ON llm_usage_records (organization_id, occurred_at);
