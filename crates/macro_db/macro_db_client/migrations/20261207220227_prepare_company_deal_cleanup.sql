-- Keep the ledger, retirement identities, pipeline pointers and restore-copy
-- operation: archived companies still depend on them. Definitions/options also
-- stay; even an empty team definition can resolve an archived system Stage.
SET LOCAL lock_timeout = '5s';
CREATE PROCEDURE crm_cleanup_company_deal_values()
LANGUAGE plpgsql AS $cleanup$
DECLARE
    after_company UUID := '00000000-0000-0000-0000-000000000000';
    company_ids UUID[];
    company RECORD;
    source RECORD;
    mapped_label TEXT;
    current_label TEXT;
    legacy_ids JSONB;
    settings_held BOOLEAN;
    checked_values JSONB;
    source_ids UUID[];
BEGIN
    LOOP
        SELECT array_agg(company_id ORDER BY company_id) INTO company_ids FROM (
            SELECT company_id FROM crm_company_deal_copies
            WHERE company_id > after_company ORDER BY company_id LIMIT 100
        ) page;
        EXIT WHEN company_ids IS NULL;
        PERFORM set_config('lock_timeout', '5s', true);
        -- Separate cleanup identity; then the same lock restore takes before
        -- company rows. Contention aborts this page, never advances its cursor.
        PERFORM pg_advisory_xact_lock(1413824845, 3);
        PERFORM pg_advisory_xact_lock(1413824845, 2);
        <<companies>>
        FOR company IN
            SELECT c.id, c.team_id, l.source_values, l.stage_label
            FROM unnest(company_ids) requested(id)
            JOIN crm_company_deal_copies l ON l.company_id = requested.id
            JOIN crm_companies c ON c.id = requested.id
            ORDER BY c.id FOR SHARE OF c SKIP LOCKED
        LOOP
            BEGIN
                checked_values := '{}';
                source_ids := '{}';
                -- Freeze stage mappings before their options. Both the source
                -- row and its label are read again after acquiring their locks.
                SELECT s.legacy_stage_ids INTO legacy_ids FROM team_crm_settings s
                WHERE s.team_id = company.team_id FOR SHARE NOWAIT;
                settings_held := FOUND;
                FOR source IN
                    SELECT ep.id, ep.property_definition_id, ep.values
                    FROM entity_properties ep
                    WHERE ep.entity_type = 'COMPANY' AND ep.entity_id = company.id::text
                      AND (company.source_values ? ep.property_definition_id::text OR (
                        coalesce(ep.values -> 'value', 'null') NOT IN ('null'::jsonb, '[]'::jsonb)
                        AND EXISTS (
                            SELECT 1 FROM property_definitions d
                            WHERE d.id = ep.property_definition_id AND (
                                d.id IN ('00000001-0000-0000-0000-000000000010',
                                    '00000001-0000-0000-0000-000000000011',
                                    '00000001-0000-0000-0000-000000000012')
                                OR (d.team_id IS NOT NULL AND d.display_name = 'Deal Stage'
                                    AND NOT d.is_system AND d.data_type = 'SELECT_STRING'
                                    AND NOT d.is_multi_select)))))
                    ORDER BY ep.id FOR UPDATE NOWAIT
                LOOP
                    IF source.values IS DISTINCT FROM
                        company.source_values -> source.property_definition_id::text THEN
                        CONTINUE companies;
                    END IF;
                    -- The ledger can contain an unresolved Stage alongside a
                    -- copied Owner/Revenue. Such a Stage has never been copied.
                    IF source.property_definition_id NOT IN (
                        '00000001-0000-0000-0000-000000000011',
                        '00000001-0000-0000-0000-000000000012'
                    ) THEN
                        mapped_label := NULL;
                        current_label := NULL;
                        IF source.values ->> 'type' IS DISTINCT FROM 'SelectOption'
                            OR company.stage_label IS NULL THEN
                            CONTINUE companies;
                        END IF;
                        IF source.property_definition_id <> '00000001-0000-0000-0000-000000000010' THEN
                            -- A same-name definition belonging to another team
                            -- was not this company's displayed Stage.
                            PERFORM 1 FROM property_definitions d
                            WHERE d.id = source.property_definition_id AND d.team_id = company.team_id
                              AND d.display_name = 'Deal Stage' AND NOT d.is_system
                              AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
                            FOR SHARE NOWAIT;
                            IF NOT FOUND THEN CONTINUE companies; END IF;
                        END IF;
                        IF source.property_definition_id = '00000001-0000-0000-0000-000000000010' THEN
                            -- A missing settings row cannot be row-locked. Keep
                            -- the Stage rather than race a newly inserted mapping.
                            IF NOT settings_held THEN CONTINUE companies; END IF;
                            SELECT o.string_value INTO mapped_label
                            FROM property_options o
                            JOIN property_definitions d ON d.id = o.property_definition_id
                            WHERE o.id = (CASE WHEN (legacy_ids ->> (source.values -> 'value' ->> 0))
                                ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                                THEN legacy_ids ->> (source.values -> 'value' ->> 0) END)::uuid
                              AND d.team_id = company.team_id AND d.display_name = 'Deal Stage'
                              AND NOT d.is_system AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
                            FOR SHARE OF o, d NOWAIT;
                        END IF;
                        IF mapped_label IS NULL THEN
                            SELECT o.string_value INTO current_label FROM property_options o
                            WHERE o.id = (CASE WHEN (source.values -> 'value' ->> 0)
                                ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                                THEN source.values -> 'value' ->> 0 END)::uuid
                              AND o.property_definition_id = source.property_definition_id
                            FOR SHARE NOWAIT;
                        END IF;
                        -- Exact labels, deliberately stricter than the display
                        -- filter's case-insensitive comparison. A rename stays.
                        IF coalesce(mapped_label, current_label) IS DISTINCT FROM company.stage_label THEN
                            CONTINUE companies;
                        END IF;
                    END IF;
                    checked_values := checked_values || jsonb_build_object(
                        source.property_definition_id::text, source.values);
                    source_ids := array_append(source_ids, source.id);
                END LOOP;
                -- Copy idempotency compares the complete snapshot. Never turn
                -- it into a new snapshot by deleting only some of its fields:
                -- a deferred retry needs the full deal, and restore must not
                -- recreate a destination the user already removed.
                IF checked_values IS DISTINCT FROM company.source_values THEN
                    CONTINUE companies;
                END IF;
                DELETE FROM entity_properties ep WHERE ep.id = ANY(source_ids)
                    AND ep.entity_type = 'COMPANY' AND ep.entity_id = company.id::text
                    AND ep.values = company.source_values -> ep.property_definition_id::text;
            EXCEPTION WHEN lock_not_available OR deadlock_detected THEN
                -- Keep the whole snapshot on a busy source, option or mapping.
                -- Later companies in the page can still be cleaned.
                RAISE NOTICE 'Company deal cleanup skipped a contended company';
            END;
        END LOOP;
        after_company := company_ids[cardinality(company_ids)];
        COMMIT;
    END LOOP;
END;
$cleanup$;
