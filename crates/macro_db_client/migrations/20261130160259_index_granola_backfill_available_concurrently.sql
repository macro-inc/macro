-- no-transaction
-- On an interrupted build, inspect pg_index.indisvalid and drop the INVALID
-- granola_sync_connections_backfill_idx CONCURRENTLY before retrying.
CREATE INDEX CONCURRENTLY IF NOT EXISTS granola_sync_connections_backfill_idx
    ON granola_sync_connections(backfill_available_at)
    WHERE enabled AND backfill_completed_at IS NULL;
