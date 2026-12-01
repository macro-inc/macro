-- Synced tables: a table of a Macro database kept in sync with an outside
-- source (Granola meetings, a Notion data source) by the agent harness's
-- worker. A sync goes with its table, its database entity, and the user who
-- created it, whose access its writes use; deleting a sync leaves its table
-- and rows as they are.
--
-- The foreign keys lock their existing parents (database_entities,
-- database_tables, "User") until commit; wait for them only briefly.
SET LOCAL lock_timeout = '5s';

CREATE TABLE database_syncs (
    id UUID PRIMARY KEY,
    database_id UUID NOT NULL REFERENCES database_entities(database_id) ON DELETE CASCADE,
    table_id UUID NOT NULL UNIQUE REFERENCES database_tables(id) ON DELETE CASCADE,
    created_by TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('granola_meetings', 'notion_data_source')),
    -- What names the source within its kind, such as a Notion data source id.
    source_config JSONB NOT NULL CHECK (jsonb_typeof(source_config) = 'object'),
    -- Which source field each column holds.
    columns JSONB NOT NULL CHECK (jsonb_typeof(columns) = 'array'),
    -- Columns that stopped syncing: deleted, or retyped.
    detached_columns JSONB NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(detached_columns) = 'array'),
    last_synced_at TIMESTAMPTZ,
    last_failure TEXT CHECK (last_failure IN (
        'source_disconnected',
        'source_not_found',
        'source_unavailable',
        'creator_lost_access',
        'database_unavailable',
        'internal'
    )),
    -- Source rows the last successful run left unwritten because the table
    -- refused them.
    last_skipped_rows INTEGER NOT NULL DEFAULT 0 CHECK (last_skipped_rows >= 0),
    -- Whether the last successful run read the whole source. A run that
    -- stops reading early writes what it read and deletes nothing.
    last_read_complete BOOLEAN NOT NULL DEFAULT true,
    -- Where the next run resumes reading the source, when the last one
    -- stopped early; NULL starts a new scan from the beginning.
    read_cursor TEXT,
    -- The scan of the source in progress, or last finished: a scan may span
    -- runs, and each row it reads is stamped with it, so the run that ends
    -- it deletes exactly the rows no part of it read.
    scan_generation BIGINT NOT NULL DEFAULT 0,
    -- Whether every part of that scan read every row it was given; only a
    -- clean scan deletes rows.
    scan_clean BOOLEAN NOT NULL DEFAULT true,
    -- The W3C traceparent of the request that last made the sync due, so
    -- the run links to it.
    due_traceparent TEXT CHECK (octet_length(due_traceparent) <= 256),
    -- When the next run is due; 'infinity' while a run holds the lease, so
    -- marking it due meanwhile makes it run again once that run finishes.
    due_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    lease_id UUID,
    lease_expires_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- A worker claims a sync that is due and unleased, or whose lease ran out:
-- one index for each half, so a claim reads only those rows.
CREATE INDEX database_syncs_due_at_idx ON database_syncs(due_at) WHERE lease_expires_at IS NULL;
CREATE INDEX database_syncs_lease_expires_at_idx ON database_syncs(lease_expires_at)
    WHERE lease_expires_at IS NOT NULL;
CREATE INDEX database_syncs_database_id_idx ON database_syncs(database_id);
CREATE INDEX database_syncs_created_by_source_idx ON database_syncs(created_by, source);

-- The source rows a sync wrote, by the source's id for them.
CREATE TABLE database_sync_rows (
    sync_id UUID NOT NULL REFERENCES database_syncs(id) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    -- No foreign key: an id is reserved before its row is inserted, and a
    -- row someone deletes is inserted again under a new id.
    row_id UUID NOT NULL UNIQUE,
    -- SHA-256 of the row's cells as last written; NULL while its insert is
    -- in flight.
    fingerprint BYTEA,
    -- When the table last refused the row's write; NULL once written.
    -- Later runs retry refused rows after the others, least recently
    -- refused first, so none holds the others back or waits forever.
    refused_at TIMESTAMPTZ,
    -- The source's revision of the row as last written (its edit time), so
    -- an older read never overwrites a newer one.
    source_revision TIMESTAMPTZ,
    -- The last scan that read the row.
    seen_generation BIGINT NOT NULL DEFAULT 0,
    PRIMARY KEY (sync_id, external_id)
);

-- A synced database being created, claimed under the sync's client-minted
-- id before anything is made. The database's id derives from the sync's,
-- so every attempt (a retry, a parallel request, the worker finishing an
-- abandoned one) makes or finds the same database and none is made twice.
-- Removed once the sync is stored.
CREATE TABLE database_sync_creates (
    sync_id UUID PRIMARY KEY,
    created_by TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    source TEXT NOT NULL CHECK (source IN ('granola_meetings', 'notion_data_source')),
    source_config JSONB NOT NULL CHECK (jsonb_typeof(source_config) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- When the worker next finishes the create, should its request not.
    retry_at TIMESTAMPTZ NOT NULL DEFAULT now() + interval '10 minutes'
);

-- The worker's pick of abandoned creates, and the cascade from "User".
CREATE INDEX database_sync_creates_retry_at_idx ON database_sync_creates(retry_at);
CREATE INDEX database_sync_creates_created_by_idx ON database_sync_creates(created_by);
