-- no-transaction
-- Keep one top-level statement so PostgreSQL can commit each keyset page.
-- Failure preserves committed progress; rerunning resumes before policy activation.
-- statement_timeout belongs to the enclosing DO, not each nested page. Bound
-- pages by row count and lock waits; cap total elapsed work between pages too.
DO $$
DECLARE
    finished_at TIMESTAMPTZ;
    started_at TIMESTAMPTZ := clock_timestamp();
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_index
        WHERE indexrelid = to_regclass('public.idx_document_sub_type_task_catalog_backfill')
          AND indisvalid AND indisready
    ) THEN
        RAISE EXCEPTION 'task catalog backfill requires its valid partial index';
    END IF;
    LOOP
        IF clock_timestamp() - started_at > INTERVAL '2 hours' THEN
            RAISE EXCEPTION 'task catalog backfill timed out; rerun to resume committed pages'
                USING ERRCODE = '57014';
        END IF;
        PERFORM set_config('lock_timeout', '5s', TRUE);
        SELECT completed_at INTO STRICT finished_at
        FROM public.advance_task_catalog_binding_backfill(1000);
        COMMIT;
        EXIT WHEN finished_at IS NOT NULL;
    END LOOP;
END;
$$;
