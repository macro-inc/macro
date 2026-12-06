-- A user's own vendor app, for vendors that refuse Connect's app outside its
-- home workspace (Slack). The secret is sealed like a DCR client's.
CREATE TABLE customer_app_clients (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    external_user_id text NOT NULL,
    app_id text NOT NULL,
    client_id text NOT NULL,
    secret_ciphertext bytea NOT NULL,
    secret_nonce bytea NOT NULL CHECK (octet_length(secret_nonce) = 12),
    secret_encrypted_data_key bytea NOT NULL,
    secret_kms_key_id text NOT NULL,
    secret_encryption_version smallint NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (customer_id, external_user_id, app_id)
);

CREATE INDEX customer_app_clients_client_idx ON customer_app_clients (app_id, client_id);
