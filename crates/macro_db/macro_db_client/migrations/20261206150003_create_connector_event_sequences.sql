-- The sequence of the last connector service event applied to each
-- connection, so an event delivered after a later one of the same
-- connection (a retry, a replay) changes nothing. Its own table, not a
-- column of connector_connections: a Disconnected event deletes the
-- connection's row, and an older Connected arriving after it must still be
-- recognised. Rows of connections that are gone are pruned by age.
--
-- A new, empty table with no foreign keys: it takes no lock on an existing
-- table.
CREATE TABLE connector_event_sequences (
    connection_id TEXT PRIMARY KEY,
    -- The service's per-connection event sequence (global, not dense).
    last_sequence BIGINT NOT NULL,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX connector_event_sequences_applied_at_idx
    ON connector_event_sequences (applied_at);
