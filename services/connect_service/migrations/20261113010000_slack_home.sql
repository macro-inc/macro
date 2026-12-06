-- What a Slack user's App Home shows: their agents' recent tool calls through
-- an API connector (the tool, whether it worked, and when; never arguments,
-- results, or message contents), and the hash of the disconnect link on the
-- Home Connect last published.
CREATE TABLE tool_calls (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    connection_id uuid NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    tool text NOT NULL,
    ok boolean NOT NULL,
    called_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX tool_calls_connection_called_at
    ON tool_calls (connection_id, called_at DESC);

CREATE TABLE slack_homes (
    connection_id uuid PRIMARY KEY REFERENCES connections(id) ON DELETE CASCADE,
    disconnect_link_hash bytea NOT NULL CHECK (octet_length(disconnect_link_hash) = 32),
    published_at timestamptz NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX slack_homes_disconnect_link_hash
    ON slack_homes (disconnect_link_hash);
