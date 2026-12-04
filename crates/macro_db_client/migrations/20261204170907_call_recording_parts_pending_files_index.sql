-- no-transaction
-- The call sweeper takes the discarded stretches whose files are not deleted
-- yet, those it tried longest ago (or never) first. Few rows match at any
-- time; built concurrently so writes to the table go on meanwhile.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. No IF NOT EXISTS: an interrupted
-- build that leaves an INVALID index fails the next run instead of recording
-- success; drop it with DROP INDEX CONCURRENTLY and re-run.
CREATE INDEX CONCURRENTLY call_recording_parts_discarded_files_pending_idx
    ON call_recording_parts (files_attempted_at NULLS FIRST, discarded_at)
    WHERE discarded_at IS NOT NULL AND files_deleted_at IS NULL;
