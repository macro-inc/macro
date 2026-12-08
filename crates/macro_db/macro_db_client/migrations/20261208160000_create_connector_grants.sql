-- Macro's grants at the connector service (ConnectV2; Macro is its OAuth
-- client), one per connector_connections row, whose grant_id names it. The
-- refresh token is KMS ciphertext bound to its user and grant
-- (macro_kms::DirectCipher).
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
    -- Scopes a call needed that the grant lacks (the connector's
    -- missing_scope answer); the next connect asks for them, merged into this
    -- grant (step-up), and clears them.
    wanted_scopes TEXT[] NOT NULL DEFAULT '{}',
    -- Whether a call was refused for a missing scope since the last connect.
    wants_step_up BOOLEAN NOT NULL DEFAULT FALSE,
    -- The last event sequence applied (the connector's per-grant `seq`).
    event_seq BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX connector_grants_user_id_idx ON connector_grants (user_id);
