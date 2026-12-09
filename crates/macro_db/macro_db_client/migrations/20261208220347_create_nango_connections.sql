-- A user's connections through Nango Cloud (Nango-managed OAuth apps). Nango
-- keeps the grant; Macro keeps which app, under which integration, and the
-- Nango connection id.
SET LOCAL lock_timeout = '1s';

CREATE TABLE nango_connections (
    user_id TEXT NOT NULL REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE,
    app_slug TEXT NOT NULL,
    server_name TEXT NOT NULL,
    integration_key TEXT NOT NULL,
    connection_id TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, app_slug)
);

CREATE INDEX nango_connections_enabled_app_user_idx
    ON nango_connections (app_slug, user_id) WHERE enabled;
