-- Macro Connect's tables the migration reads, as its migrations leave them
-- (macro-inc/macro-connect 30d466b, services/connect_api/migrations), in a
-- schema of their own so they sit beside the connector's tables.
CREATE SCHEMA connect;
SET search_path = connect;

CREATE TABLE customers (
    id uuid PRIMARY KEY,
    name text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE connections (
    id uuid PRIMARY KEY,
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    external_user_id text NOT NULL,
    app_id text NOT NULL,
    status text NOT NULL CHECK (status IN ('active', 'needs_reauth')),
    scopes text[] NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    oauth_issuer text,
    oauth_client_id text,
    oauth_registration_kind text,
    vendor_account text,
    reauth_reason text,
    UNIQUE (customer_id, external_user_id, app_id)
);

CREATE TABLE grants (
    connection_id uuid PRIMARY KEY REFERENCES connections(id) ON DELETE CASCADE,
    ciphertext bytea NOT NULL,
    nonce bytea NOT NULL CHECK (octet_length(nonce) = 12),
    encrypted_data_key bytea NOT NULL,
    kms_key_id text NOT NULL,
    encryption_version smallint NOT NULL,
    access_token_expires_at timestamptz,
    updated_at timestamptz NOT NULL DEFAULT now(),
    refresh_by timestamptz
);

CREATE TABLE connection_tenants (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    external_user_id text NOT NULL,
    app_id text NOT NULL,
    tenant text NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    mcp_url text,
    PRIMARY KEY (customer_id, external_user_id, app_id)
);

CREATE TABLE oauth_clients (
    issuer text NOT NULL,
    redirect_uri text NOT NULL,
    client_id text NOT NULL,
    secret_ciphertext bytea,
    secret_nonce bytea,
    secret_encrypted_data_key bytea,
    secret_kms_key_id text,
    secret_encryption_version smallint,
    scopes text NOT NULL DEFAULT '',
    replaced_at timestamptz,
    PRIMARY KEY (issuer, redirect_uri, scopes, client_id)
);
