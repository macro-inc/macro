-- The connections a user holds in the connector service, as Macro knows
-- them. The service keeps the grants; Macro keeps which connection is to
-- which app, its account label and status (from the service's events),
-- and the user's own toggle and name. A user may connect several accounts
-- to one app, so the key is the service's connection id, not (user, app).
--
-- A new, empty table: the only lock on an existing table is the brief one
-- the foreign key takes on "User", bounded by the timeout.
SET LOCAL lock_timeout = '1s';

CREATE TABLE connector_connections (
    connection_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL
        REFERENCES "User"(id) ON UPDATE CASCADE ON DELETE CASCADE,
    -- The service's provider id, e.g. `linear` or `notion-mcp`.
    provider_id TEXT NOT NULL,
    -- The connectors catalog's app the provider serves.
    app_slug TEXT NOT NULL,
    -- What the service shows for the account: an email, a workspace.
    account_label TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active'
        CONSTRAINT connector_connections_status_check
        CHECK (status IN ('active', 'needs_reauth')),
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    -- The display name, which the user may change.
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- A user's connections, for every request that resolves them.
CREATE INDEX connector_connections_user_id_idx
    ON connector_connections (user_id);

-- The users holding an app, for background syncs, in user order.
CREATE INDEX connector_connections_enabled_app_slug_user_id_idx
    ON connector_connections (app_slug, user_id) WHERE enabled;

-- The connector service's event deliveries already applied, so a retried
-- delivery (the same event id) changes nothing. Pruned by age.
CREATE TABLE connector_events_applied (
    event_id TEXT PRIMARY KEY,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX connector_events_applied_applied_at_idx
    ON connector_events_applied (applied_at);
