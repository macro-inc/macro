SET LOCAL lock_timeout = '2s';

-- Existing sync writers can omit the new history backfill state.
ALTER TABLE granola_sync_connections
    ADD COLUMN backfill_cursor TEXT,
    ADD COLUMN backfill_completed_at TIMESTAMPTZ,
    ADD COLUMN backfill_available_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    ADD COLUMN backfill_lease_id UUID,
    ADD COLUMN backfill_attempts INTEGER NOT NULL DEFAULT 0;
