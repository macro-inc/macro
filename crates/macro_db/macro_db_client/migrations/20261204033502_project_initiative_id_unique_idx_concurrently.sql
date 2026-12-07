-- no-transaction
-- Enforces at most one backing container per initiative and gives single-probe
-- lookup from initiative_id -> "Project". Partial so plain Drive folders take
-- zero index entries. Built CONCURRENTLY so folder writes keep running. IF NOT
-- EXISTS does not repair an INVALID index left by an interrupted build: check
-- `SELECT indisvalid FROM pg_index WHERE indexrelid =
-- to_regclass('project_initiative_id_unique_idx')`, and if false run
-- `DROP INDEX CONCURRENTLY project_initiative_id_unique_idx` before retrying.
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS project_initiative_id_unique_idx
    ON "Project" (initiative_id)
    WHERE initiative_id IS NOT NULL;
