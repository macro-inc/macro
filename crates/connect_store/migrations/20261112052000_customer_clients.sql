-- A company's OAuth client for an app. Replaced rows stay so grants made
-- through them can still refresh with their original client and secret.
CREATE TABLE customer_clients (
    customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
    app_id text NOT NULL,
    client_id text NOT NULL,
    secret_ciphertext bytea NOT NULL,
    secret_nonce bytea NOT NULL CHECK (octet_length(secret_nonce) = 12),
    secret_encrypted_data_key bytea NOT NULL,
    secret_kms_key_id text NOT NULL,
    secret_encryption_version smallint NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    replaced_at timestamptz,
    PRIMARY KEY (customer_id, app_id, client_id)
);

CREATE UNIQUE INDEX customer_clients_current_idx
    ON customer_clients (customer_id, app_id) WHERE replaced_at IS NULL;
