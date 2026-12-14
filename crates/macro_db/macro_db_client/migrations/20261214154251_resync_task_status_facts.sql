-- no-transaction
-- Re-store the facts of every Status value whose stored group or source no
-- longer matches its selected option: values written by pods on releases
-- before the stored facts existed, during and after that deploy. The next
-- migration switches the completion guard and task_open_blockers to the stored
-- group, so they must be right first. Pods on releases since then set the facts
-- in the statement that writes the value.
--
-- 5000 rows per transaction, so writers wait only on the rows of one batch.
-- The facts are computed from the row being updated, so a value a writer
-- changes between the read and the update is re-read under the row lock.
-- Setting the columns fires no value trigger. Rerunning the file is safe: it
-- updates only rows whose facts differ. The whole file is one statement, so
-- the migration connection's statement_timeout bounds all batches together
-- (a timeout set inside the block would not re-arm); lock_timeout applies to
-- each wait.
DO $$
DECLARE
    batch_start BIGINT := 0;
    batch_size CONSTANT INT := 5000;
    total BIGINT;
BEGIN
    DROP TABLE IF EXISTS pg_temp.task_status_resync_rows;
    CREATE TEMP TABLE task_status_resync_rows AS
    SELECT row_number() OVER (ORDER BY id) AS position, id
    FROM entity_properties
    WHERE property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid;
    CREATE INDEX ON task_status_resync_rows (position);
    SELECT count(*) INTO total FROM task_status_resync_rows;
    COMMIT;

    WHILE batch_start < total LOOP
        PERFORM set_config('lock_timeout', '5s', true);
        UPDATE entity_properties ep
        SET (status_option_group, status_source_option_id) = (
            SELECT option.option_group, option.source_option_id
            FROM property_options option
            WHERE option.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
                AND option.id = CASE
                WHEN jsonb_typeof(ep.values->'value') = 'array'
                    AND ep.values->'value'->>0
                        ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                THEN (ep.values->'value'->>0)::uuid
            END
        )
        -- By primary key: a join to the batch table plans as a scan of the
        -- whole table per batch.
        WHERE ep.id = ANY(ARRAY(
                SELECT batch.id FROM task_status_resync_rows batch
                WHERE batch.position > batch_start
                    AND batch.position <= batch_start + batch_size
            ))
            AND (
                ep.status_option_group IS DISTINCT FROM (
                    SELECT option.option_group FROM property_options option
                    WHERE option.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
                        AND option.id = CASE
                        WHEN jsonb_typeof(ep.values->'value') = 'array'
                            AND ep.values->'value'->>0
                                ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                        THEN (ep.values->'value'->>0)::uuid
                    END
                )
                OR ep.status_source_option_id IS DISTINCT FROM (
                    SELECT option.source_option_id FROM property_options option
                    WHERE option.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
                        AND option.id = CASE
                        WHEN jsonb_typeof(ep.values->'value') = 'array'
                            AND ep.values->'value'->>0
                                ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                        THEN (ep.values->'value'->>0)::uuid
                    END
                )
            );
        COMMIT;
        batch_start := batch_start + batch_size;
        -- Spread the WAL so replicas keep up.
        PERFORM pg_sleep(0.1);
    END LOOP;
END;
$$;
