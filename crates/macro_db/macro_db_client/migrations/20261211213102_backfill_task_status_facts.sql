-- no-transaction
-- Store the facts of every Status value written before the columns existed,
-- 5000 rows per transaction so writers wait only on the rows of one batch.
-- Setting the columns fires no value trigger. Values that pods on the
-- previous release write during the deploy are re-synced by the follow-up
-- that switches the completion guard to the stored group. A run stopped by a
-- timeout leaves the remaining rows NULL; rerunning the file finishes them
-- and skips the rows already stored.
DO $$
DECLARE
    batch_start BIGINT := 0;
    batch_size CONSTANT INT := 5000;
    total BIGINT;
BEGIN
    PERFORM set_config('statement_timeout', '600s', true);
    DROP TABLE IF EXISTS pg_temp.task_status_fact_rows;
    CREATE TEMP TABLE task_status_fact_rows AS
    SELECT row_number() OVER (ORDER BY id) AS position, id
    FROM entity_properties
    WHERE property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid;
    CREATE INDEX ON task_status_fact_rows (position);
    SELECT count(*) INTO total FROM task_status_fact_rows;
    COMMIT;

    WHILE batch_start < total LOOP
        PERFORM set_config('lock_timeout', '5s', true);
        PERFORM set_config('statement_timeout', '60s', true);
        UPDATE entity_properties ep
        SET (status_option_group, status_source_option_id) = (
            SELECT option.option_group, option.source_option_id
            FROM property_options option
            WHERE option.id = CASE
                WHEN ep.values->'value'->>0
                    ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                THEN (ep.values->'value'->>0)::uuid
            END
        )
        -- By primary key: a join to the batch table was planned as a scan of
        -- the whole table per batch.
        WHERE ep.id = ANY(ARRAY(
                SELECT batch.id FROM task_status_fact_rows batch
                WHERE batch.position > batch_start
                    AND batch.position <= batch_start + batch_size
            ))
            -- Already stored by the trigger, or a value with no option.
            AND ep.status_option_group IS NULL
            AND jsonb_typeof(ep.values->'value') = 'array'
            AND jsonb_array_length(ep.values->'value') > 0;
        COMMIT;
        batch_start := batch_start + batch_size;
        -- Spread the WAL so replicas keep up.
        PERFORM pg_sleep(0.1);
    END LOOP;
END;
$$;
