-- Sign-in for the read-only /admin page. One pending code per address: a new
-- code replaces the row, so it invalidates the one before it. Codes and session
-- tokens are stored only as hashes.
CREATE TABLE admin_login_codes (
    email text PRIMARY KEY,
    salt bytea NOT NULL CHECK (octet_length(salt) = 16),
    code_hash bytea NOT NULL CHECK (octet_length(code_hash) = 32),
    attempts integer NOT NULL DEFAULT 0,
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz
);

CREATE INDEX admin_login_codes_expires_at_idx ON admin_login_codes (expires_at);

CREATE TABLE admin_sessions (
    token_hash bytea PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    email text NOT NULL,
    expires_at timestamptz NOT NULL
);

CREATE INDEX admin_sessions_expires_at_idx ON admin_sessions (expires_at);

CREATE TABLE admin_login_throttle (
    bucket text NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX admin_login_throttle_bucket_at_idx ON admin_login_throttle (bucket, at);
CREATE INDEX admin_login_throttle_at_idx ON admin_login_throttle (at);
