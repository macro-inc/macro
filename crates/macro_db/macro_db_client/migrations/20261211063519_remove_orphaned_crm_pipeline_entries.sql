-- no-transaction
-- Remove pipeline entries whose tracked company or person no longer exists.
-- An entry qualifies when every record its primary cell names is of the
-- pipeline's type and is gone: not a company or person, not in the CRM
-- Trash, not a merged record's old id. The first transaction notes them with
-- their cell; then one pipeline per transaction is locked the way the Trash
-- purge locks it (pipeline, database, table), its noted entries whose cell is
-- still unchanged are deleted as a row delete does (cells by trigger, board
-- positions by cascade), and its table's version is bumped and journaled so
-- open editors drop them. A pipeline still busy after three 5s lock waits is
-- skipped with a warning rather than failing the deploy; a rerun of this
-- file would find its entries again.
DO $$
DECLARE
    p RECORD;
    attempt INT;
    new_version BIGINT;
    change_id BIGINT;
BEGIN
    DROP TABLE IF EXISTS pg_temp.crm_orphaned_pipeline_entries;
    CREATE TEMP TABLE crm_orphaned_pipeline_entries AS
    SELECT pipeline.id AS pipeline_id, pipeline.database_id, pipeline.table_id, r.id AS row_id,
        cell.property_definition_id, cell.values
    FROM crm_pipeline_entities pipeline
    JOIN database_columns primary_column ON primary_column.id = pipeline.primary_column_id
    JOIN database_rows r ON r.table_id = pipeline.table_id
    JOIN entity_properties cell ON cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = r.id::text
        AND cell.property_definition_id = primary_column.property_definition_id
    WHERE pipeline.record_type IS NOT NULL
      AND cell.values ->> 'type' = 'EntityReference'
      AND jsonb_typeof(cell.values -> 'value') = 'array'
      AND jsonb_array_length(cell.values -> 'value') > 0
      AND NOT EXISTS (
          SELECT 1 FROM jsonb_array_elements(cell.values -> 'value') reference
          CROSS JOIN LATERAL (
              SELECT CASE WHEN reference ->> 'entity_id' ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                  THEN (reference ->> 'entity_id')::uuid END AS id
          ) record
          WHERE reference ->> 'entity_type' IS DISTINCT FROM upper(pipeline.record_type)
             OR record.id IS NULL
             OR EXISTS (SELECT 1 FROM crm_companies WHERE id = record.id)
             OR EXISTS (SELECT 1 FROM crm_contacts WHERE id = record.id)
             OR EXISTS (SELECT 1 FROM crm_removed_records WHERE record_id = record.id)
             OR EXISTS (SELECT 1 FROM crm_company_aliases WHERE retired_id = record.id)
             OR EXISTS (SELECT 1 FROM crm_contact_aliases WHERE retired_id = record.id)
             OR EXISTS (SELECT 1 FROM crm_merges WHERE record.id = ANY(source_ids))
      );
    COMMIT;

    FOR p IN SELECT DISTINCT pipeline_id, database_id, table_id FROM crm_orphaned_pipeline_entries ORDER BY pipeline_id
    LOOP
        FOR attempt IN 1..3 LOOP
            BEGIN
                PERFORM set_config('lock_timeout', '5s', true);
                PERFORM 1 FROM crm_pipeline_entities WHERE id = p.pipeline_id FOR SHARE;
                PERFORM 1 FROM databases WHERE id = p.database_id FOR SHARE;
                PERFORM 1 FROM database_tables WHERE id = p.table_id FOR UPDATE;

                CREATE TEMP TABLE crm_removed_pipeline_entries ON COMMIT DROP AS
                SELECT r.id FROM crm_orphaned_pipeline_entries orphan
                JOIN database_rows r ON r.id = orphan.row_id AND r.table_id = orphan.table_id
                JOIN entity_properties cell ON cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = orphan.row_id::text
                    AND cell.property_definition_id = orphan.property_definition_id AND cell.values = orphan.values
                WHERE orphan.pipeline_id = p.pipeline_id;

                -- No inverse: a migration is not an undoable user action.
                IF EXISTS (SELECT 1 FROM crm_removed_pipeline_entries) THEN
                    DELETE FROM database_rows WHERE id IN (SELECT id FROM crm_removed_pipeline_entries);
                    UPDATE database_tables SET version = version + 1 WHERE id = p.table_id RETURNING version INTO new_version;
                    INSERT INTO database_changes (database_id, table_id, version, ops, inverse)
                    SELECT p.database_id, p.table_id, new_version,
                        jsonb_build_array(jsonb_build_object('kind', 'rows', 'table', p.table_id,
                            'change', jsonb_build_object('kind', 'delete', 'rows', jsonb_agg(id ORDER BY id)))),
                        '{"formatVersion":1,"incomplete":true,"ops":[],"before":{"cells":{}},"after":{"cells":{}}}'::jsonb
                    FROM crm_removed_pipeline_entries
                    RETURNING id INTO change_id;
                    INSERT INTO database_change_rows (change_id, row_id, kind, columns)
                    SELECT change_id, id, 'delete', ARRAY[]::uuid[] FROM crm_removed_pipeline_entries;
                END IF;
                EXIT;
            EXCEPTION WHEN lock_not_available OR deadlock_detected THEN
                IF attempt = 3 THEN
                    RAISE WARNING 'skipped busy pipeline %', p.pipeline_id;
                END IF;
            END;
        END LOOP;
        COMMIT;
    END LOOP;
    DROP TABLE crm_orphaned_pipeline_entries;
END $$;
