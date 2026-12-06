-- The bot Slack's combined install puts in the user's workspace, kept beside
-- the connection's grant: its token publishes the user's App Home. Sealed
-- like a grant, under a context of its own. A connection keeps the copy its
-- own consent returned; a consent without a bot deletes the row.
CREATE TABLE slack_bots (
    connection_id uuid PRIMARY KEY REFERENCES connections(id) ON DELETE CASCADE,
    team_id text NOT NULL,
    slack_user_id text NOT NULL,
    ciphertext bytea NOT NULL,
    nonce bytea NOT NULL CHECK (octet_length(nonce) = 12),
    encrypted_data_key bytea NOT NULL,
    kms_key_id text NOT NULL,
    encryption_version smallint NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);
