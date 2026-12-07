-- A create of a synced table, claimed before its table is made: the
-- database's slot for one source, held under the new sync's id until that
-- sync is stored, whichever create stores it. A create that stops after
-- making its table leaves the claim, and the next create of the source
-- finishes it under the same id and table instead of making another.
--
-- A new table, so only expands the schema: code already deployed never reads
-- it. Its foreign key locks its existing parent (database_entities) until
-- commit, and the trigger below locks database_tables; wait for them only
-- briefly.
SET LOCAL lock_timeout = '5s';

CREATE TABLE database_sync_claims (
    sync_id UUID PRIMARY KEY,
    database_id UUID NOT NULL REFERENCES database_entities(database_id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('granola_meetings', 'notion_data_source')),
    source_config JSONB NOT NULL CHECK (jsonb_typeof(source_config) = 'object'),
    -- Whose meetings, for Granola; NULL for a Notion data source, one source
    -- for every editor. No foreign key: a claim goes with its database
    -- alone, so a profile delete reaches it through one cascade path only.
    -- A claim whose owner's profile is gone ends at its next claim or
    -- finish, which locks the creator's "User" row first and finds it gone.
    owner TEXT,
    -- The table the sync's id derives, made by whichever create finishes
    -- the claim; no foreign key, as the claim comes before it.
    table_id UUID NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- One claim per slot. COALESCE rather than NULLS NOT DISTINCT, which
-- PostgreSQL 14 lacks; the lookup uses the same expression.
CREATE UNIQUE INDEX database_sync_claims_slot_key
    ON database_sync_claims (database_id, source, source_config, COALESCE(owner, ''));

-- A create's table write, checked in the write's own transaction after the
-- database's locks: whether its claim still stands. The claim stays locked
-- until the write commits or rolls back, so a stop or a finish of the claim
-- waits for it, and a write after either finds the claim gone and writes
-- nothing.
CREATE FUNCTION database_sync_claim_fenced_write(p_sync_id UUID)
RETURNS BOOLEAN
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM 1 FROM database_sync_claims WHERE sync_id = p_sync_id FOR SHARE;
    RETURN FOUND;
END;
$$;

-- A synced or claimed table deleted: its sync id is retired with it, in the
-- delete's transaction. The sync, or the claim that would make it, goes, and
-- the id is tombstoned, so no create claims it again and collides with the
-- deleted table's history; the source's next create claims a fresh id.
--
-- In the syncs' lock order (crates/database_syncs/AGENTS.md): the table
-- delete already holds the entity, database and table rows; this takes the
-- id's advisory lock (the key `lock_sync_id` uses), then the sync or claim
-- row, then the tombstone. A stop, a claim or a finish of the id therefore
-- waits for this delete or runs before it, never across it.
CREATE FUNCTION database_sync_table_deleted()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    retired UUID;
BEGIN
    -- At most one: a table's id derives from its sync's.
    SELECT id INTO retired FROM database_syncs WHERE table_id = OLD.id;
    IF retired IS NULL THEN
        SELECT sync_id INTO retired FROM database_sync_claims WHERE table_id = OLD.id;
    END IF;
    IF retired IS NULL THEN
        RETURN OLD;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended(retired::text, 0));
    DELETE FROM database_syncs WHERE id = retired AND table_id = OLD.id;
    DELETE FROM database_sync_claims WHERE sync_id = retired;
    INSERT INTO database_sync_tombstones (sync_id) VALUES (retired)
    ON CONFLICT (sync_id) DO NOTHING;
    RETURN OLD;
END;
$$;

CREATE TRIGGER database_sync_table_deleted
    BEFORE DELETE ON database_tables
    FOR EACH ROW EXECUTE FUNCTION database_sync_table_deleted();
