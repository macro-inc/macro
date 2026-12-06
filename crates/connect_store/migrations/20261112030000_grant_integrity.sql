-- A DCR client that gets replaced (the vendor forgot it, or a new scope set)
-- keeps its row: grants made with it refresh with its own secret until they
-- end. One row per (issuer, redirect_uri, scopes) is current. The key widens
-- the old one, so every existing row stays valid.
ALTER TABLE oauth_clients ADD COLUMN replaced_at timestamptz;
ALTER TABLE oauth_clients DROP CONSTRAINT oauth_clients_pkey;
ALTER TABLE oauth_clients ADD PRIMARY KEY (issuer, redirect_uri, scopes, client_id);
CREATE UNIQUE INDEX oauth_clients_current_idx ON oauth_clients (issuer, redirect_uri, scopes)
    WHERE replaced_at IS NULL;
CREATE INDEX oauth_clients_client_idx ON oauth_clients (issuer, client_id);

-- A tenant typed on the connect page belongs to that attempt until its
-- consent succeeds; only then does it replace the connection's tenant.
ALTER TABLE connect_sessions ADD COLUMN tenant text;
-- A session that connected can't be used again.
ALTER TABLE connect_sessions ADD COLUMN used_at timestamptz;
ALTER TABLE oauth_states ADD COLUMN tenant text;
ALTER TABLE oauth_states ADD COLUMN session_token text;
-- A repeated callback reports success only for a connection made after its
-- state was issued.
ALTER TABLE oauth_states ADD COLUMN created_at timestamptz NOT NULL DEFAULT now();
UPDATE oauth_states SET created_at = expires_at - interval '10 minutes';
