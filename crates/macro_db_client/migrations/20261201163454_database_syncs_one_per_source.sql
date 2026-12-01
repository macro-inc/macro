-- no-transaction
-- At most one live sync of each source per database: a second create for a
-- source the database already mirrors answers the existing sync instead of
-- adding another table. Deleted syncs leave database_syncs (their ids move to
-- database_sync_tombstones), so every row here is live. Built CONCURRENTLY so
-- writers are not blocked; it must stay a single statement, so it takes no
-- lock_timeout (CONCURRENTLY waits for running transactions rather than
-- blocking new ones). Syncs are behind a flag that is off in production; if
-- the build fails on an existing duplicate, or is interrupted, it leaves an
-- INVALID index: drop it, remove the duplicate, and re-run.
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS database_syncs_database_source_key
    ON database_syncs (database_id, source, source_config);
