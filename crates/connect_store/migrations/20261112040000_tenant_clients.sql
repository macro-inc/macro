-- A vendor account's own OAuth client and MCP connection, for vendors whose
-- accounts bring their own (Zendesk's "Bring your own provider"). One per
-- customer, app, account, and client: a replaced client keeps its row, so
-- grants made through it still refresh. The secret is sealed like a customer
-- app's.
CREATE TABLE tenant_clients (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    app_id text NOT NULL,
    tenant text NOT NULL,
    client_id text NOT NULL,
    mcp_url text NOT NULL,
    secret_ciphertext bytea NOT NULL,
    secret_nonce bytea NOT NULL CHECK (octet_length(secret_nonce) = 12),
    secret_encrypted_data_key bytea NOT NULL,
    secret_kms_key_id text NOT NULL,
    secret_encryption_version smallint NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, app_id, tenant, client_id)
);

-- What an admin entered on the connect page, held with that connect session
-- until a consent through it succeeds. Only then does it become the account's
-- (tenant_clients): typing a subdomain proves nothing about who owns it.
CREATE TABLE tenant_client_setups (
    session_token text PRIMARY KEY REFERENCES connect_sessions(token) ON DELETE CASCADE,
    client_id text NOT NULL,
    mcp_url text NOT NULL,
    secret_ciphertext bytea NOT NULL,
    secret_nonce bytea NOT NULL CHECK (octet_length(secret_nonce) = 12),
    secret_encrypted_data_key bytea NOT NULL,
    secret_kms_key_id text NOT NULL,
    secret_encryption_version smallint NOT NULL
);

-- The MCP server a connection's grant was made for, when it isn't the app's
-- templated address: the account's own connection URL.
ALTER TABLE connection_tenants ADD COLUMN mcp_url text;
