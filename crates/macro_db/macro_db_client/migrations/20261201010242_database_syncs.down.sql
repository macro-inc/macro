SET LOCAL lock_timeout = '5s';

DROP FUNCTION database_sync_fenced_write(UUID, UUID, JSONB);
DROP TABLE database_sync_tombstones;
DROP TABLE database_sync_rows;
DROP TABLE database_syncs;
