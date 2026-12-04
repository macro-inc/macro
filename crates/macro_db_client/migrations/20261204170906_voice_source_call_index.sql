-- no-transaction
-- A recording discard deletes the voices made from the call's discarded
-- speech by `source_call_id` and `source_spoken_at`. Only voices made after
-- 20261204170905 have a source, so the index starts empty.
--
-- Must stay a single statement: sqlx sends no-transaction migrations as one
-- simple-query batch, and a multi-statement batch gets an implicit
-- transaction, which CONCURRENTLY forbids. No IF NOT EXISTS: an interrupted
-- build that leaves an INVALID index fails the next run instead of recording
-- success; drop it with DROP INDEX CONCURRENTLY and re-run.
CREATE INDEX CONCURRENTLY voice_source_call_idx
    ON voice (source_call_id, source_spoken_at)
    WHERE source_call_id IS NOT NULL;
