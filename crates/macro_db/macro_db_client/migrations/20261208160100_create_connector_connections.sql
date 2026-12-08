-- A user's connections through the connector service (ConnectV2): one per
-- app, pointing at its grant in connector_grants.
SET LOCAL lock_timeout = '1s';

CREATE TABLE connector_connections (
    user_id TEXT NOT NULL REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE,
    app_slug TEXT NOT NULL,
    server_name TEXT NOT NULL,
    grant_id TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, app_slug)
);

CREATE INDEX connector_connections_enabled_app_user_idx
    ON connector_connections (app_slug, user_id) WHERE enabled;
