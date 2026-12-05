SET LOCAL lock_timeout = '2s';

ALTER TABLE granola_sync_connections
    ADD COLUMN backfill_handled TEXT[] NOT NULL DEFAULT '{}',
    ADD COLUMN backfill_note_failures JSONB NOT NULL DEFAULT '{}',
    ADD COLUMN backfill_deferrals INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN backfill_skipped JSONB NOT NULL DEFAULT '[]',
    ADD COLUMN backfill_seen_cursors BYTEA[] NOT NULL DEFAULT '{}',
    ADD COLUMN backfill_listing_failures INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN backfill_restarted BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN backfill_gave_up TEXT,
    ADD CONSTRAINT granola_sync_connections_backfill_gave_up_check
        CHECK (backfill_gave_up IN ('repeated_cursor', 'traversal_limit', 'invalid_cursor', 'listing_failed'))
        NOT VALID;
