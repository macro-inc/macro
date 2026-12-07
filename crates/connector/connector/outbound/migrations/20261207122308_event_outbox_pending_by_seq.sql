-- no-transaction
-- The delivery claim takes undelivered rows oldest first (`ORDER BY seq
-- LIMIT n`, events/delivery.rs). Without an index in that order it sorted
-- the whole undelivered backlog each round; with this one it walks the
-- pending rows in order and stops at the limit, checking each row's
-- connection through event_outbox_pending_by_connection.
-- CONCURRENTLY (outside a transaction): a backlog can be large, and the
-- outbox is written while it builds.
CREATE INDEX CONCURRENTLY IF NOT EXISTS event_outbox_pending_by_seq
    ON event_outbox (seq)
    WHERE delivered_at IS NULL AND gave_up_at IS NULL;
