-- Catalog and control reads only: cheap on the primary and on a replica.
SELECT
    pg_catalog.pg_is_in_recovery() AS "in_recovery!",
    pg_catalog.current_setting('server_version') AS "server_version!",
    pg_catalog.current_setting('statement_timeout') AS "statement_timeout!",
    c.maintained_since::text AS maintained_since,
    c.backfilled_at::text AS backfilled_at,
    public.source_items_enabled_triggers() AS "enabled_triggers!",
    public.source_items_exact() AS "exact!",
    -- The projection's read index and the two read indexes the enabling migrations build:
    -- missing, or left invalid by an interrupted concurrent build.
    ARRAY(
        SELECT wanted.name
        FROM unnest(ARRAY['source_items_read', 'idx_document_owner_updated_live',
                          'idx_user_history_user_type_updated']) AS wanted(name)
        LEFT JOIN pg_catalog.pg_index i
            ON i.indexrelid = pg_catalog.to_regclass('public.' || wanted.name)
        WHERE i.indisvalid IS NOT TRUE
        ORDER BY wanted.name
    ) AS "unusable_indexes!",
    -- A logical slot means a subscriber (RDS Blue/Green, DMS) whose apply worker would fire the
    -- ALWAYS triggers too.
    ARRAY(
        SELECT s.slot_name::text FROM pg_catalog.pg_replication_slots s
        WHERE s.slot_type = 'logical'
        ORDER BY s.slot_name
    ) AS "logical_slots!",
    -- How far this server's WAL goes: inserted on a primary, replayed on a standby.
    (CASE WHEN pg_catalog.pg_is_in_recovery() THEN pg_catalog.pg_last_wal_replay_lsn()
          ELSE pg_catalog.pg_current_wal_insert_lsn() END)::text AS wal_lsn,
    -- On a standby, how long ago the last transaction it replayed committed on the primary.
    CASE WHEN pg_catalog.pg_is_in_recovery()
        THEN (pg_catalog.now() - pg_catalog.pg_last_xact_replay_timestamp())::text
    END AS last_replayed_commit_age,
    pg_catalog.current_setting('hot_standby_feedback') AS "hot_standby_feedback!",
    pg_catalog.current_setting('max_standby_streaming_delay') AS "max_standby_streaming_delay!",
    -- Planner estimates, not counts: a count would scan the tables.
    (SELECT pg_catalog.sum(GREATEST(r.reltuples, 0))::bigint FROM pg_catalog.pg_class r
     WHERE r.oid IN ('public."Document"'::regclass, 'public."Chat"'::regclass,
                     'public."Project"'::regclass)) AS "items_estimate!",
    (SELECT GREATEST(r.reltuples, 0)::bigint FROM pg_catalog.pg_class r
     WHERE r.oid = 'public.source_items'::regclass) AS "rows_estimate!",
    pg_catalog.pg_size_pretty(pg_catalog.pg_total_relation_size('public.source_items'))
        AS "table_size!"
FROM public.source_items_control c
