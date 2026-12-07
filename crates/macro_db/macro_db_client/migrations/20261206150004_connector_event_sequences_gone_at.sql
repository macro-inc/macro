-- When the connection of a sequence row was last seen gone (NULL while it
-- exists), so pruning the rows of connections gone for a week reads only
-- those rows: a prune keyed on applied_at that skipped live connections
-- walked every live connection older than the window on each event.
--
-- connector_event_sequences is new on this branch and empty: the column
-- (nullable, no default) and the index take no time.
SET LOCAL lock_timeout = '3s';

ALTER TABLE connector_event_sequences ADD COLUMN gone_at TIMESTAMPTZ;

CREATE INDEX connector_event_sequences_gone_at_idx
    ON connector_event_sequences (gone_at)
    WHERE gone_at IS NOT NULL;

-- The prune no longer reads applied_at; the index only cost every event's
-- write.
DROP INDEX connector_event_sequences_applied_at_idx;
