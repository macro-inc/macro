-- A user's connections through Composio (Composio-managed auth configs).
-- Composio keeps the grant; Macro keeps which app, under which auth config,
-- and the Composio connected account id.
SET LOCAL lock_timeout = '1s';

CREATE TABLE composio_connections (
    user_id TEXT NOT NULL REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE,
    app_slug TEXT NOT NULL,
    server_name TEXT NOT NULL,
    auth_config_id TEXT NOT NULL,
    connected_account_id TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, app_slug)
);

CREATE INDEX composio_connections_enabled_app_user_idx
    ON composio_connections (app_slug, user_id) WHERE enabled;
