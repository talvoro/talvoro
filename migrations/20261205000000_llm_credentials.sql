-- Per-organization LLM credentials (BYOK) (docs/specs/multi-tenant-workspaces.md §5.6, §7.9;
-- ADR 0003 §1, §6).
--
-- One row per organization. The provider key is never stored in clear: `api_key_ciphertext`
-- holds AES-256-GCM output under `SECRETS_ENCRYPTION_KEYS` (a format byte, the key version, the
-- nonce, and the ciphertext with its tag), bound to the organization, this table, and this
-- column. It is `NULL` for providers that need no key. Row-level security is enabled and forced
-- with the `tenant_isolation` policy.

CREATE TABLE llm_credentials (
    organization_id uuid PRIMARY KEY REFERENCES organizations (id),
    provider text NOT NULL
        CHECK (provider IN ('openai-compatible', 'anthropic', 'gemini', 'ollama')),
    base_url text CHECK (char_length(base_url) BETWEEN 1 AND 2048),
    model text NOT NULL CHECK (char_length(model) BETWEEN 1 AND 200),
    embedding_model text CHECK (char_length(embedding_model) BETWEEN 1 AND 200),
    api_key_ciphertext bytea CHECK (octet_length(api_key_ciphertext) >= 33),
    updated_at timestamptz NOT NULL,
    updated_by uuid NOT NULL,
    FOREIGN KEY (organization_id, updated_by) REFERENCES users (organization_id, id)
);

ALTER TABLE llm_credentials ENABLE ROW LEVEL SECURITY;
ALTER TABLE llm_credentials FORCE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON llm_credentials
    USING (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()))
    WITH CHECK (organization_id = (SELECT talvoro_current_organization()) OR (SELECT talvoro_system_access()));
