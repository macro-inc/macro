-- A DCR client is registered with the scopes its app asked for, and some
-- vendors (Superhuman) never grant a token more than that. Clients are kept per
-- scope set, so an app that asks for scopes gets a client registered with them.
-- Existing clients were registered with whatever their app asked for then; they
-- keep serving apps that ask for none, and their grants refresh by client id.
ALTER TABLE oauth_clients ADD COLUMN scopes text NOT NULL DEFAULT '';
ALTER TABLE oauth_clients DROP CONSTRAINT oauth_clients_pkey;
ALTER TABLE oauth_clients ADD PRIMARY KEY (issuer, redirect_uri, scopes);
