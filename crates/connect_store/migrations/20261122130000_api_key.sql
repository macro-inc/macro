-- The vendor API key a user pasted on the connect page of an app whose API
-- takes only keys (Granola's), held with that connect session until its MCP
-- consent succeeds. Then it becomes the user's '<app>:api' grant and leaves
-- here. Sealed like a grant, under a context of the session's own.
CREATE TABLE api_key_setups (
    session_token text PRIMARY KEY REFERENCES connect_sessions(token) ON DELETE CASCADE,
    ciphertext bytea NOT NULL,
    nonce bytea NOT NULL CHECK (octet_length(nonce) = 12),
    encrypted_data_key bytea NOT NULL,
    kms_key_id text NOT NULL,
    encryption_version smallint NOT NULL
);
