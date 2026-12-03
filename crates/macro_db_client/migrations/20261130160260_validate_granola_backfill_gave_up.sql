SET LOCAL lock_timeout = '2s';

ALTER TABLE granola_sync_connections
    VALIDATE CONSTRAINT granola_sync_connections_backfill_gave_up_check;
