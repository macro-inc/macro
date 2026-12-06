-- The teammate guest daemon on an agent computer: the one-time claim secret
-- each enrollment generation carries, the computer credential (`mgc_...`) a
-- claim trades it for, and the presence of the daemon's socket. Secrets and
-- credentials are stored only as SHA-256 hashes. All three are new and empty;
-- their foreign keys take SHARE ROW EXCLUSIVE on `hosted_runtime` briefly, so
-- wait for it no longer than this rather than queue writers behind us.
SET LOCAL lock_timeout = '3s';

-- One row per enrollment generation that issued a secret. `claimed_at` is set
-- at each claim; destroying the computer deletes its unclaimed rows.
CREATE TABLE hosted_runtime_guest_claim (
    computer_id UUID NOT NULL REFERENCES hosted_runtime (id) ON DELETE CASCADE,
    generation BIGINT NOT NULL CHECK (generation BETWEEN 1 AND 4294967295),
    secret_hash BYTEA NOT NULL CHECK (octet_length(secret_hash) = 32),
    issued_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    claimed_at TIMESTAMPTZ,
    PRIMARY KEY (computer_id, generation)
);

-- A credential of a claimed generation. A later claim (of this generation or
-- a newer one), or destroying the computer, sets `revoked_at`; rows are kept
-- for audit and go with the computer.
CREATE TABLE hosted_runtime_guest_credential (
    id UUID PRIMARY KEY,
    computer_id UUID NOT NULL,
    generation BIGINT NOT NULL,
    token_hash BYTEA NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    prefix TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_used_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    FOREIGN KEY (computer_id, generation)
        REFERENCES hosted_runtime_guest_claim (computer_id, generation) ON DELETE CASCADE
);

-- Revocation finds a computer's credentials (a handful), and the foreign key's
-- checks and cascade from the claim table find a generation's.
CREATE INDEX hosted_runtime_guest_credential_generation_idx
    ON hosted_runtime_guest_credential (computer_id, generation);

-- The computer's one socket: the newest connection replaces the row, so the
-- replica holding an older one sees its renewal miss and closes it. The
-- replica renews `lease_expires_at`; a lapsed row is a replica that died.
-- The rest is what the daemon's hello said.
CREATE TABLE hosted_runtime_guest_connection (
    computer_id UUID PRIMARY KEY REFERENCES hosted_runtime (id) ON DELETE CASCADE,
    connection_id UUID NOT NULL,
    credential_id UUID NOT NULL
        REFERENCES hosted_runtime_guest_credential (id) ON DELETE CASCADE,
    replica_id UUID NOT NULL,
    lease_expires_at TIMESTAMPTZ NOT NULL,
    protocol INTEGER NOT NULL,
    build_version TEXT NOT NULL,
    build_commit TEXT NOT NULL,
    capabilities TEXT[] NOT NULL,
    image TEXT,
    runtime_version TEXT,
    home_status TEXT NOT NULL,
    connected_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- The FK's cascade from a credential finds its connection.
CREATE INDEX hosted_runtime_guest_connection_credential_idx
    ON hosted_runtime_guest_connection (credential_id);
