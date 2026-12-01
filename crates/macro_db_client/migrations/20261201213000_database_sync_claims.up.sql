-- A create of a synced table, claimed before its table is made: the
-- database's slot for one source, held under the new sync's id until that
-- sync is stored, whichever create stores it. A create that stops after
-- making its table leaves the claim, and the next create of the source
-- finishes it under the same id and table instead of making another.
--
-- A new table, so only expands the schema: code already deployed never reads
-- it. Its foreign keys lock their existing parents (database_entities,
-- "User") until commit; wait for them only briefly.
SET LOCAL lock_timeout = '5s';

CREATE TABLE database_sync_claims (
    sync_id UUID PRIMARY KEY,
    database_id UUID NOT NULL REFERENCES database_entities(database_id) ON DELETE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('granola_meetings', 'notion_data_source')),
    source_config JSONB NOT NULL CHECK (jsonb_typeof(source_config) = 'object'),
    -- Whose meetings, for Granola; NULL for a Notion data source, one source
    -- for every editor.
    owner TEXT REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- One claim per slot. COALESCE rather than NULLS NOT DISTINCT, which
-- PostgreSQL 14 lacks; the lookup uses the same expression.
CREATE UNIQUE INDEX database_sync_claims_slot_key
    ON database_sync_claims (database_id, source, source_config, COALESCE(owner, ''));
