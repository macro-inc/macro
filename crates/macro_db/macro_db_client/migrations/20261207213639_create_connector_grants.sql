-- Macro's grants at the connector service (Macro is its OAuth client), one
-- per `connect` row of pipedream_mcp_connections, whose account_id is the
-- grant id. The refresh token is KMS ciphertext bound to its user and grant
-- (macro_kms::DirectCipher). A `connect` row with no grant here is an old
-- Macro Connect connection, which must be authorized again.
SET LOCAL lock_timeout = '1s';

CREATE TABLE connector_grants (
    grant_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE,
    provider_id TEXT NOT NULL,
    refresh_token_ciphertext BYTEA NOT NULL,
    kms_key_id TEXT NOT NULL,
    encryption_version SMALLINT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active'
        CONSTRAINT connector_grants_status_check CHECK (status IN ('active', 'needs_reauth')),
    -- The last event sequence applied (the connector's per-grant `seq`).
    event_seq BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX connector_grants_user_id_idx ON connector_grants (user_id);
