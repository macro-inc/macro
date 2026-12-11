-- What happened to each account manager grant, and every request its
-- credential made. Both tables are append-only and outlive the accounts and
-- the grant: no foreign keys, so deleting either account (which cascades to
-- account_manager_grants) keeps the history. Accounts are recorded by
-- "User".macro_user_id, an opaque uuid, never by the Macro user id (which
-- holds an email).
CREATE TABLE account_manager_grant_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    grant_id uuid NOT NULL,
    kind text NOT NULL CHECK (
        kind IN (
            'requested',
            'approved',
            'declined',
            'claimed',
            'revoked',
            'expired',
            'replaced',
            'renewed'
        )
    ),
    managed_account_id uuid NOT NULL,
    manager_account_id uuid NOT NULL,
    -- Who made the change; NULL when nobody did (a lapsed request expiring).
    actor_account_id uuid,
    -- The kind of credential the actor used ('session', 'user_api_key',
    -- 'account_manager', 'internal', ...), or 'system'.
    actor_credential text NOT NULL,
    -- For 'replaced': the grant whose claim ended this one.
    related_grant_id uuid,
    occurred_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX account_manager_grant_events_grant
    ON account_manager_grant_events (grant_id, occurred_at);

CREATE INDEX account_manager_grant_events_managed
    ON account_manager_grant_events (managed_account_id, occurred_at, id);

-- One row per request a manager credential made, written off the request path
-- by a batching writer. Rows carry the route template, never the URL. Pages
-- read newest first by (occurred_at, id), which the index ends with.
CREATE TABLE account_manager_requests (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    grant_id uuid NOT NULL,
    method text NOT NULL,
    -- The matched route template; NULL when the request matched no route.
    route text,
    -- NULL when the service answered without reporting a status to the writer.
    status_code smallint,
    occurred_at timestamptz NOT NULL
);

CREATE INDEX account_manager_requests_grant
    ON account_manager_requests (grant_id, occurred_at, id);
