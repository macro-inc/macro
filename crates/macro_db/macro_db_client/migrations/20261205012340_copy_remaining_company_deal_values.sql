-- Keep archived source values private until restore. Record the identities
-- actually handled by the copy, never retire an unrelated field by its name.
SET LOCAL lock_timeout = '5s';
CREATE TABLE crm_retired_company_deal_definitions (
    property_definition_id UUID PRIMARY KEY
);
-- No FK: this short-lived retirement record must not add locks/cascades to
-- property deletion. Definition ids are never reused; cleanup drops this table.
INSERT INTO crm_retired_company_deal_definitions (property_definition_id)
SELECT DISTINCT key::uuid FROM crm_company_deal_copies l
CROSS JOIN LATERAL jsonb_object_keys(l.source_values) key
ON CONFLICT DO NOTHING;

-- One lookup on restore, instead of scanning the team's copied companies.
-- Deliberately no FK to the pipeline: a pipeline delete must not wait on this.
CREATE TABLE crm_company_deal_copy_pipelines (
    team_id UUID PRIMARY KEY,
    pipeline_id UUID NOT NULL
);
INSERT INTO crm_company_deal_copy_pipelines (team_id, pipeline_id)
SELECT DISTINCT ON (c.team_id) c.team_id, l.pipeline_id
FROM crm_company_deal_copies l JOIN crm_companies c ON c.id = l.company_id
JOIN crm_pipeline_entities p ON p.id = l.pipeline_id
WHERE l.copied ORDER BY c.team_id, p.created_at DESC, p.id DESC
ON CONFLICT DO NOTHING;

-- The original additive copy, with explicit scope for transactional restore
-- and a second pass for source snapshots changed during the rolling deploy.
-- Existing entries are never overwritten. Matching snapshots are never replayed,
-- even after a copied entry is edited or deleted. The source rows remain intact.
CREATE FUNCTION crm_copy_company_deal_fields(p_company_ids UUID[], p_strict BOOLEAN)
RETURNS VOID LANGUAGE plpgsql AS $copy$
BEGIN
    IF p_company_ids IS NULL OR cardinality(p_company_ids) > 100 THEN
        RAISE EXCEPTION 'Company deal copy requires at most 100 explicit company ids';
    END IF;
    -- The restore path takes this before its company row lock, preserving lock order.
    PERFORM pg_advisory_xact_lock(1413824845, 2);
CREATE TEMP TABLE deal_held (entity_id TEXT PRIMARY KEY, held JSONB NOT NULL) ON COMMIT DROP;
    -- Restore is bounded by its explicit company ids, including under a generic plan.
    INSERT INTO deal_held
    SELECT requested.id::text, jsonb_object_agg(ep.property_definition_id::text, ep.values)
    FROM (SELECT DISTINCT id FROM unnest(p_company_ids) ids(id)) requested
    CROSS JOIN LATERAL (
        SELECT ep.property_definition_id, ep.values FROM entity_properties ep
        WHERE ep.entity_id = requested.id::text AND ep.entity_type = 'COMPANY'
          AND coalesce(ep.values -> 'value', 'null') NOT IN ('null'::jsonb, '[]'::jsonb)
        OFFSET 0
    ) ep
    CROSS JOIN LATERAL (
        SELECT d.id, d.team_id, d.display_name, d.is_system, d.data_type, d.is_multi_select
        FROM property_definitions d WHERE d.id = ep.property_definition_id OFFSET 0
    ) d
    WHERE d.id IN ('00000001-0000-0000-0000-000000000010',
          '00000001-0000-0000-0000-000000000011', '00000001-0000-0000-0000-000000000012')
       OR (d.team_id IS NOT NULL AND d.display_name = 'Deal Stage' AND NOT d.is_system
           AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select)
    GROUP BY requested.id;

CREATE TEMP TABLE deal_values ON COMMIT DROP AS
SELECT c.id AS company_id, c.team_id, td.id AS team_def,
    coalesce(s.legacy_stage_ids, '{}') AS legacy_stage_ids, h.held AS source_values,
    h.held -> td.id::text AS direct,
    h.held -> '00000001-0000-0000-0000-000000000010' AS sys,
    h.held -> '00000001-0000-0000-0000-000000000011' AS owner,
    h.held -> '00000001-0000-0000-0000-000000000012' AS revenue
FROM deal_held h
JOIN crm_companies c ON c.id = (CASE
    WHEN h.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
    THEN h.entity_id END)::uuid
LEFT JOIN LATERAL (
    SELECT d.id FROM property_definitions d
    WHERE d.team_id = c.team_id AND d.display_name = 'Deal Stage' AND NOT d.is_system
      AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
    OFFSET 0
) td ON true
LEFT JOIN team_crm_settings s ON s.team_id = c.team_id
WHERE NOT c.hidden;
IF NOT EXISTS (SELECT 1 FROM deal_values) THEN
    DROP TABLE deal_values, deal_held;
    RETURN;
END IF;
-- Migration-local UUIDv7 (uuidv7() needs PG18); dropped below.
CREATE FUNCTION pg_temp.deal_uuid() RETURNS UUID LANGUAGE SQL VOLATILE AS $$
    SELECT encode(set_byte(set_byte(bytes, 6, (get_byte(bytes, 6) & 15) | 112),
        8, (get_byte(bytes, 8) & 63) | 128), 'hex')::uuid
    FROM (SELECT overlay(gen_random_bytes(16) placing
        decode(lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint), 12, '0'), 'hex')
        FROM 1 FOR 6) AS bytes) random;
$$;

-- An option takes the palette color of its position (properties::TagColor::for_position).
CREATE FUNCTION pg_temp.deal_color(p_index BIGINT) RETURNS TEXT LANGUAGE SQL IMMUTABLE AS $$
    SELECT (ARRAY['#0091FF', '#46A758', '#8E4EC6', '#F76B15', '#E93D82', '#12A594',
        '#FFB224', '#3E63DD', '#E5484D', '#F5D90A', '#889096', '#E54D2E'])[p_index % 12 + 1];
$$;

-- One field of a new pipeline, as DatabaseStorageProvisioner writes it.
CREATE FUNCTION pg_temp.deal_column(p_database UUID, p_table UUID, p_name TEXT,
    p_type TEXT, p_entity_type TEXT, p_position TEXT, p_nullable BOOLEAN, p_protected BOOLEAN,
    p_labels TEXT[]) RETURNS UUID LANGUAGE plpgsql AS $$
DECLARE
    v_column UUID := pg_temp.deal_uuid();
    v_definition UUID := pg_temp.deal_uuid();
BEGIN
    INSERT INTO property_definitions (id, database_id, display_name, data_type, is_multi_select, specific_entity_type)
    VALUES (v_definition, p_database, p_name, p_type::property_data_type, false, p_entity_type::property_entity_type);
    INSERT INTO database_columns (id, table_id, property_definition_id, position, nullable)
    VALUES (v_column, p_table, v_definition, p_position, p_nullable);
    IF p_protected THEN
        INSERT INTO database_column_protections (column_id, capability)
        VALUES (v_column, 'delete'), (v_column, 'change_type');
    END IF;
    INSERT INTO property_options (id, property_definition_id, string_value, display_order, color)
    SELECT pg_temp.deal_uuid(), v_definition, l.label, l.ordinality - 1, pg_temp.deal_color(l.ordinality - 1)
    FROM unnest(p_labels) WITH ORDINALITY AS l(label, ordinality);
    RETURN v_column;
END $$;

-- Validate before copying so a malformed value cannot silently disappear.
BEGIN
    IF EXISTS (SELECT 1 FROM deal_values v CROSS JOIN LATERAL (VALUES (v.direct), (v.sys)) s(value)
        WHERE value IS NOT NULL AND value <> 'null'::jsonb AND CASE
            WHEN value ->> 'type' IS DISTINCT FROM 'SelectOption'
              OR jsonb_typeof(value -> 'value') IS DISTINCT FROM 'array' THEN true
            ELSE jsonb_array_length(value -> 'value') > 1
              OR (jsonb_array_length(value -> 'value') = 1 AND (jsonb_typeof(value -> 'value' -> 0) <> 'string'
                  OR NOT (value -> 'value' ->> 0) ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$')) END) THEN
        RAISE EXCEPTION 'Company deal copy found an invalid single-select stage';
    END IF;
    IF EXISTS (SELECT 1 FROM deal_values WHERE owner IS NOT NULL AND owner <> 'null'::jsonb AND CASE
        WHEN owner ->> 'type' IS DISTINCT FROM 'EntityReference'
          OR jsonb_typeof(owner -> 'value') IS DISTINCT FROM 'array' THEN true
        ELSE jsonb_array_length(owner -> 'value') > 1 OR EXISTS (
            SELECT 1 FROM jsonb_array_elements(owner -> 'value') ref
            WHERE ref ->> 'entity_type' IS DISTINCT FROM 'USER'
               OR jsonb_typeof(ref -> 'entity_id') IS DISTINCT FROM 'string'
               OR ref ->> 'entity_id' = '') END) THEN
        RAISE EXCEPTION 'Company deal copy found an invalid owner';
    END IF;
    IF EXISTS (SELECT 1 FROM deal_values WHERE revenue IS NOT NULL AND revenue <> 'null'::jsonb
        AND (revenue ->> 'type' IS DISTINCT FROM 'Number'
             OR jsonb_typeof(revenue -> 'value') IS DISTINCT FROM 'number')) THEN
        RAISE EXCEPTION 'Company deal copy found invalid revenue';
    END IF;
END;

-- What each company showed: its Stage as the web's resolveCompanyStage
-- resolves it (the customized team's own value, else the system value through
-- legacy_stage_ids, else the system label matched without regard to case;
-- without customization the system label), its Owner and its Revenue.
CREATE TEMP TABLE deal_wanted ON COMMIT DROP AS
SELECT v.company_id, v.team_id, v.source_values,
    CASE WHEN v.team_def IS NULL THEN (
            SELECT so.string_value FROM property_options so
            WHERE so.property_definition_id = '00000001-0000-0000-0000-000000000010'
              AND so.id::text = v.sys -> 'value' ->> 0)
         ELSE coalesce(
            (SELECT o.string_value FROM property_options o
             WHERE o.property_definition_id = v.team_def AND o.id::text = v.direct -> 'value' ->> 0),
            (SELECT o.string_value FROM property_options o
             WHERE o.property_definition_id = v.team_def
               AND o.id::text = v.legacy_stage_ids ->> (v.sys -> 'value' ->> 0)),
            (SELECT o.string_value FROM property_options o
             JOIN property_options so ON so.property_definition_id = '00000001-0000-0000-0000-000000000010'
              AND so.id::text = v.sys -> 'value' ->> 0
             WHERE o.property_definition_id = v.team_def AND lower(o.string_value) = lower(so.string_value)
             ORDER BY o.display_order, o.id LIMIT 1)) END AS stage_label,
    CASE WHEN v.owner -> 'value' -> 0 IS NOT NULL THEN v.owner END AS owner,
    v.owner -> 'value' -> 0 ->> 'entity_id' AS owner_id,
    CASE WHEN jsonb_typeof(v.revenue -> 'value') = 'number' THEN v.revenue END AS revenue,
    CASE WHEN jsonb_typeof(v.revenue -> 'value') = 'number' THEN (v.revenue ->> 'value')::numeric END AS revenue_value
FROM deal_values v;
DELETE FROM deal_wanted WHERE stage_label IS NULL AND owner_id IS NULL AND revenue_value IS NULL;
DELETE FROM deal_wanted w USING crm_company_deal_copies l
WHERE l.company_id = w.company_id AND l.source_values = w.source_values
  AND l.stage_label IS NOT DISTINCT FROM w.stage_label;
-- Skip a company being changed and recheck visibility at the lock. Holding
-- a share lock also prevents archive from committing before this batch copies it.
CREATE TEMP TABLE deal_companies (id UUID PRIMARY KEY) ON COMMIT DROP;
INSERT INTO deal_companies
SELECT c.id FROM crm_companies c WHERE c.id IN (SELECT w.company_id FROM deal_wanted w)
    AND NOT c.hidden
ORDER BY c.id FOR SHARE OF c SKIP LOCKED;
DELETE FROM deal_wanted w WHERE NOT EXISTS (SELECT 1 FROM deal_companies c WHERE c.id = w.company_id);
ALTER TABLE deal_wanted ADD PRIMARY KEY (company_id);
-- The copy below reads each team's companies once per statement.
CREATE INDEX ON deal_wanted (team_id);
ANALYZE deal_wanted;

-- The companies' live entries: rows of the team's live company pipelines
-- shared with the team (the grant the legacy Sales copy wrote, at any level)
-- whose Company cell names them, with the Stage, Owner and Revenue (in
-- dollars) they hold, each from the first field of that name and type. The
-- bounded batch probes the reference GIN index once per requested company,
-- avoiding a scan of the team's entries during a single-company restore.
CREATE TEMP TABLE deal_references (
    company_id UUID NOT NULL, pipeline_id UUID NOT NULL, row_id UUID NOT NULL
) ON COMMIT DROP;
    -- One indexed reference probe per explicitly restored company; never scan
    -- the team's other entries on a request path.
    INSERT INTO deal_references
    SELECT w.company_id, p.id, r.id
    FROM deal_wanted w
    CROSS JOIN LATERAL (
        SELECT ep.entity_id, ep.property_definition_id FROM entity_properties ep
        WHERE ep.entity_type = 'DATABASE_ROW'
          AND ep.values ->> 'type' = 'EntityReference'
          AND ep.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', w.company_id::text))
        OFFSET 0
    ) ep
    JOIN database_rows r ON r.id = (CASE
        WHEN ep.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
        THEN ep.entity_id END)::uuid
    JOIN LATERAL (
        SELECT p.id, p.team_id, p.record_type, p.trashed_at, p.primary_column_id
        FROM crm_pipeline_entities p WHERE p.table_id = r.table_id OFFSET 0
    ) p ON p.team_id = w.team_id AND p.record_type = 'company' AND p.trashed_at IS NULL
    JOIN database_columns pc ON pc.id = p.primary_column_id
      AND pc.property_definition_id = ep.property_definition_id
    WHERE EXISTS (SELECT 1 FROM (
        SELECT ea.source_type, ea.source_id FROM entity_access ea
        WHERE ea.entity_id = p.id AND ea.entity_type = 'crm_pipeline' OFFSET 0
    ) grant_row WHERE grant_row.source_type = 'team' AND grant_row.source_id = p.team_id::text);

CREATE TEMP VIEW deal_entry_cells AS
SELECT w.company_id, cells.pipeline_id, r.id AS row_id, r.position,
    (SELECT lower(trim(o.string_value))
     FROM database_columns c JOIN property_definitions d ON d.id = c.property_definition_id
     JOIN entity_properties cell ON cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = r.id::text
         AND cell.property_definition_id = d.id
     JOIN property_options o ON o.property_definition_id = d.id AND o.id::text = cell.values -> 'value' ->> 0
     WHERE c.table_id = r.table_id AND d.data_type = 'SELECT_STRING'
       AND lower(coalesce(c.display_name, d.display_name)) = 'stage'
     ORDER BY c.position, c.id LIMIT 1) AS stage_label,
    (SELECT cell.values -> 'value' -> 0 ->> 'entity_id'
     FROM database_columns c JOIN property_definitions d ON d.id = c.property_definition_id
     JOIN entity_properties cell ON cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = r.id::text
         AND cell.property_definition_id = d.id
     WHERE c.table_id = r.table_id AND d.data_type = 'ENTITY'
       AND lower(coalesce(c.display_name, d.display_name)) = 'owner'
     ORDER BY c.position, c.id LIMIT 1) AS owner_id,
    -- Company revenue was kept in dollars: an amount in another currency
    -- (its pair's currency, USD when unset) is not the company's.
    (SELECT CASE WHEN jsonb_typeof(cell.values -> 'value') = 'number'
            AND coalesce((SELECT o.string_value
                FROM crm_pipeline_entities p
                CROSS JOIN LATERAL jsonb_array_elements(p.commercial_fields -> 'money') pair
                JOIN database_columns cc ON cc.id::text = pair ->> 'currency'
                JOIN entity_properties cur ON cur.entity_type = 'DATABASE_ROW'
                    AND cur.entity_id = r.id::text AND cur.property_definition_id = cc.property_definition_id
                JOIN property_options o ON o.property_definition_id = cc.property_definition_id
                    AND o.id::text = cur.values -> 'value' ->> 0
                WHERE p.id = cells.pipeline_id AND pair ->> 'amount' = c.id::text
                LIMIT 1), 'USD') = 'USD'
        THEN (cell.values ->> 'value')::numeric END
     FROM database_columns c JOIN property_definitions d ON d.id = c.property_definition_id
     JOIN entity_properties cell ON cell.entity_type = 'DATABASE_ROW' AND cell.entity_id = r.id::text
         AND cell.property_definition_id = d.id
     WHERE c.table_id = r.table_id AND d.data_type = 'NUMBER'
       AND lower(coalesce(c.display_name, d.display_name)) = 'revenue'
     ORDER BY c.position, c.id LIMIT 1) AS revenue_value
FROM deal_references cells
JOIN deal_wanted w ON w.company_id = cells.company_id
JOIN database_rows r ON r.id = cells.row_id
JOIN LATERAL (
    SELECT p.id, p.table_id, p.primary_column_id, p.team_id, p.record_type, p.trashed_at
    FROM crm_pipeline_entities p WHERE p.id = cells.pipeline_id OFFSET 0
) p ON p.table_id = r.table_id AND p.team_id = w.team_id
    AND p.record_type = 'company' AND p.trashed_at IS NULL
JOIN database_columns primary_column ON primary_column.id = p.primary_column_id
JOIN entity_properties company_cell ON company_cell.entity_type = 'DATABASE_ROW'
    AND company_cell.entity_id = r.id::text
    AND company_cell.property_definition_id = primary_column.property_definition_id
WHERE company_cell.values ->> 'type' = 'EntityReference'
  AND company_cell.values -> 'value' @> jsonb_build_array(jsonb_build_object('entity_id', w.company_id::text))
  AND EXISTS (SELECT 1 FROM (
      SELECT ea.source_type, ea.source_id FROM entity_access ea
      WHERE ea.entity_id = p.id AND ea.entity_type = 'crm_pipeline' OFFSET 0
  ) grant_row WHERE grant_row.source_type = 'team' AND grant_row.source_id = w.team_id::text);

CREATE TEMP TABLE deal_entries ON COMMIT DROP AS SELECT * FROM deal_entry_cells;

-- The entries holding every value their company has. Team by team, their
-- rows, their cells and the options those cells name (so no Stage label they
-- show is renamed) are locked, then read again: one edited in between no
-- longer counts, and one that still holds the values keeps them until commit.
-- A team whose locks are not granted within 5s counts none of its entries, and
-- every one of its companies is copied instead.
CREATE TEMP TABLE deal_matches ON COMMIT DROP AS
SELECT DISTINCT w.team_id, e.pipeline_id, e.row_id FROM deal_wanted w JOIN deal_entries e ON e.company_id = w.company_id
WHERE (w.stage_label IS NULL OR lower(trim(w.stage_label)) = e.stage_label)
  AND (w.owner_id IS NULL OR w.owner_id = e.owner_id)
  AND (w.revenue_value IS NULL OR w.revenue_value = e.revenue_value);
CREATE INDEX ON deal_matches (team_id, row_id);
ANALYZE deal_matches;
CREATE TEMP TABLE deal_shared_pipelines (pipeline_id UUID PRIMARY KEY) ON COMMIT DROP;
DECLARE
    t RECORD;
BEGIN
    FOR t IN SELECT DISTINCT m.team_id FROM deal_matches m ORDER BY m.team_id LOOP
        BEGIN
            PERFORM set_config('lock_timeout', '5s', true);
            -- Pipeline writes take the pipeline lock before rows. Hold both its
            -- lifecycle and team grants stable until the ledger commits; a writer
            -- that won discovery is observed by the post-lock view reread below.
            PERFORM 1 FROM crm_pipeline_entities p
            WHERE p.id IN (SELECT m.pipeline_id FROM deal_matches m WHERE m.team_id = t.team_id)
            ORDER BY p.id FOR SHARE;
            INSERT INTO deal_shared_pipelines
            SELECT requested.pipeline_id FROM (
                SELECT DISTINCT m.pipeline_id FROM deal_matches m
                WHERE m.team_id = t.team_id ORDER BY m.pipeline_id
            ) requested
            CROSS JOIN LATERAL (
                SELECT ea.source_type, ea.source_id FROM entity_access ea
                WHERE ea.entity_id = requested.pipeline_id AND ea.entity_type = 'crm_pipeline'
                ORDER BY ea.id OFFSET 0 FOR SHARE
            ) grant_row
            WHERE grant_row.source_type = 'team' AND grant_row.source_id = t.team_id::text
            ON CONFLICT DO NOTHING;
            PERFORM 1 FROM database_rows r
            WHERE r.id IN (SELECT m.row_id FROM deal_matches m WHERE m.team_id = t.team_id)
            ORDER BY r.id FOR SHARE;
            PERFORM 1 FROM entity_properties cell
            WHERE cell.entity_type = 'DATABASE_ROW'
              AND cell.entity_id IN (SELECT m.row_id::text FROM deal_matches m WHERE m.team_id = t.team_id)
            ORDER BY cell.id FOR SHARE;
            PERFORM 1 FROM property_options o
            WHERE o.id IN (
                SELECT CASE WHEN chosen.id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                    THEN chosen.id::uuid END
                FROM entity_properties cell
                CROSS JOIN LATERAL jsonb_array_elements_text(
                    CASE WHEN jsonb_typeof(cell.values -> 'value') = 'array' THEN cell.values -> 'value' ELSE '[]' END
                ) chosen(id)
                WHERE cell.entity_type = 'DATABASE_ROW'
                  AND cell.entity_id IN (SELECT m.row_id::text FROM deal_matches m WHERE m.team_id = t.team_id)
                  AND cell.values ->> 'type' = 'SelectOption')
            ORDER BY o.id FOR SHARE;
        EXCEPTION WHEN lock_not_available OR deadlock_detected THEN
            RAISE NOTICE 'Company deal copy could not hold the existing entries of team %; copying its companies', t.team_id;
            DELETE FROM deal_matches m WHERE m.team_id = t.team_id;
        END;
    END LOOP;
END;
TRUNCATE deal_entries;
-- Re-read the Company cell too: discovery may have raced with a reference edit.
-- The row/cell locks above keep the confirmed association stable through the ledger write.
INSERT INTO deal_entries SELECT * FROM deal_entry_cells e
WHERE e.row_id IN (SELECT m.row_id FROM deal_matches m)
  AND e.pipeline_id IN (SELECT pipeline_id FROM deal_shared_pipelines);
DROP VIEW deal_entry_cells;

-- Already present: the first entry holding every value the company has.
INSERT INTO crm_company_deal_copies (company_id, pipeline_id, row_id, copied, source_values, stage_label)
SELECT DISTINCT ON (w.company_id) w.company_id, e.pipeline_id, e.row_id, false, w.source_values, w.stage_label
FROM deal_wanted w JOIN deal_entries e ON e.company_id = w.company_id
WHERE (w.stage_label IS NULL OR lower(trim(w.stage_label)) = e.stage_label)
  AND (w.owner_id IS NULL OR w.owner_id = e.owner_id)
  AND (w.revenue_value IS NULL OR w.revenue_value = e.revenue_value)
ORDER BY w.company_id, e.pipeline_id, e.position, e.row_id
ON CONFLICT (company_id) DO UPDATE SET
    pipeline_id = EXCLUDED.pipeline_id, row_id = EXCLUDED.row_id, copied = EXCLUDED.copied,
    source_values = EXCLUDED.source_values, stage_label = EXCLUDED.stage_label, created_at = now();
DELETE FROM deal_wanted w USING crm_company_deal_copies l
WHERE l.company_id = w.company_id AND l.source_values = w.source_values
  AND l.stage_label IS NOT DISTINCT FROM w.stage_label;

CREATE TEMP TABLE deal_rows (
    company_id UUID NOT NULL,
    row_id UUID NOT NULL,
    position TEXT COLLATE "C" NOT NULL
) ON COMMIT DROP;

DECLARE
    t RECORD;
    v_pipeline UUID;
    v_database UUID;
    v_table UUID;
    v_company UUID;
    v_stage UUID;
    v_outcome UUID;
    v_owner UUID;
    v_revenue UUID;
    v_currency UUID;
    v_stage_definition UUID;
    v_appending BOOLEAN;
    v_base_position TEXT;
    v_added_options INTEGER;
    v_version BIGINT;
    v_change BIGINT;
BEGIN
    FOR t IN SELECT w.team_id, team.owner_id, s.default_stages
        FROM (SELECT DISTINCT team_id FROM deal_wanted) w
        JOIN team ON team.id = w.team_id
        LEFT JOIN team_crm_settings s ON s.team_id = w.team_id
        ORDER BY w.team_id
    LOOP
        BEGIN
            PERFORM set_config('lock_timeout', '5s', true);
            TRUNCATE deal_rows;
            v_pipeline := NULL;
            v_stage := NULL;
            v_owner := NULL;
            v_revenue := NULL;
            v_outcome := NULL;
            v_currency := NULL;

            -- The pipeline an earlier run made for the team, while it is live.
            SELECT p.id, p.database_id, p.table_id, p.primary_column_id,
                (p.commercial_fields ->> 'outcome')::uuid
            INTO v_pipeline, v_database, v_table, v_company, v_outcome
            FROM crm_pipeline_entities p
            WHERE p.team_id = t.team_id AND p.record_type = 'company' AND p.trashed_at IS NULL
              AND p.id = (SELECT pointer.pipeline_id FROM crm_company_deal_copy_pipelines pointer
                          WHERE pointer.team_id = t.team_id)
            ORDER BY p.created_at DESC, p.id DESC LIMIT 1
            FOR NO KEY UPDATE;
            -- Read sharing after the pipeline lock is granted, and retain the
            -- actual grant proving it. Direct permission writers need not lock p.
            IF v_pipeline IS NOT NULL AND NOT EXISTS (
                SELECT 1 FROM (
                    SELECT ea.source_type, ea.source_id FROM entity_access ea
                    WHERE ea.entity_id = v_pipeline AND ea.entity_type = 'crm_pipeline'
                    ORDER BY ea.id OFFSET 0 FOR SHARE
                ) grant_row
                WHERE grant_row.source_type = 'team' AND grant_row.source_id = t.team_id::text
            ) THEN
                v_pipeline := NULL;
            END IF;
            IF v_pipeline IS NOT NULL THEN
                SELECT c.id INTO v_stage FROM database_columns c
                JOIN property_definitions d ON d.id = c.property_definition_id
                WHERE c.table_id = v_table AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
                  AND lower(coalesce(c.display_name, d.display_name)) = 'stage'
                ORDER BY c.position, c.id LIMIT 1;
                SELECT c.id INTO v_owner FROM database_columns c
                JOIN property_definitions d ON d.id = c.property_definition_id
                WHERE c.table_id = v_table AND d.data_type = 'ENTITY' AND d.specific_entity_type = 'USER'
                  AND lower(coalesce(c.display_name, d.display_name)) = 'owner'
                ORDER BY c.position, c.id LIMIT 1;
                SELECT c.id INTO v_revenue FROM database_columns c
                JOIN property_definitions d ON d.id = c.property_definition_id
                WHERE c.table_id = v_table AND d.data_type = 'NUMBER'
                  AND lower(coalesce(c.display_name, d.display_name)) = 'revenue'
                ORDER BY c.position, c.id LIMIT 1;
                SELECT (pair ->> 'currency')::uuid INTO v_currency
                FROM crm_pipeline_entities p, jsonb_array_elements(p.commercial_fields -> 'money') pair
                WHERE p.id = v_pipeline AND pair ->> 'amount' = v_revenue::text;
            END IF;
            -- Fields are the ones the team names Stage, Owner and Revenue, as
            -- for entries already holding the values; an earlier pipeline
            -- whose Revenue has no currency field takes no dollars, and the
            -- team gets a new one.
            v_appending := v_pipeline IS NOT NULL AND v_stage IS NOT NULL
                AND v_owner IS NOT NULL AND v_revenue IS NOT NULL AND v_currency IS NOT NULL;

            IF v_appending THEN
                -- Row writers serialize on the table row; take it after the pipeline, as they do.
                PERFORM 1 FROM database_tables d WHERE d.id = v_table FOR UPDATE;
                SELECT coalesce(max(r.position), '') INTO v_base_position
                FROM database_rows r WHERE r.table_id = v_table;
            ELSE
                v_pipeline := pg_temp.deal_uuid();
                v_database := pg_temp.deal_uuid();
                v_table := pg_temp.deal_uuid();
                v_base_position := '';
                INSERT INTO databases (id) VALUES (v_database);
                INSERT INTO database_tables (id, database_id, name, position)
                VALUES (v_table, v_database, 'Records', '80');
                -- Positions are models_databases::position::keys_between(None, None, 6).
                v_company := pg_temp.deal_column(v_database, v_table, 'Company', 'ENTITY', 'COMPANY',
                    '7e80', false, true, '{}');
                v_stage := pg_temp.deal_column(v_database, v_table, 'Stage', 'SELECT_STRING', NULL,
                    '7f80', true, false, coalesce(
                        (SELECT array_agg(stage ->> 'label' ORDER BY ordinality)
                         FROM jsonb_array_elements(t.default_stages) WITH ORDINALITY AS s(stage, ordinality)),
                        ARRAY['Lead', 'Qualified', 'Demo', 'Trial', 'Negotiation', 'Customer', 'Churned']));
                v_outcome := pg_temp.deal_column(v_database, v_table, 'Outcome', 'SELECT_STRING', NULL,
                    '7f8180', true, true, ARRAY['Open', 'Won', 'Lost', 'Declined']);
                v_owner := pg_temp.deal_column(v_database, v_table, 'Owner', 'ENTITY', 'USER',
                    '80', true, false, '{}');
                v_revenue := pg_temp.deal_column(v_database, v_table, 'Revenue', 'NUMBER', NULL,
                    '817f80', true, true, '{}');
                v_currency := pg_temp.deal_column(v_database, v_table, 'Revenue currency', 'SELECT_STRING', NULL,
                    '8180', true, true, ARRAY['USD', 'EUR', 'GBP', 'CAD', 'AUD', 'JPY', 'CHF', 'CNY', 'INR',
                        'BRL', 'MXN', 'SGD', 'HKD', 'NZD', 'SEK', 'NOK', 'DKK', 'ZAR', 'AED', 'KRW', 'PLN',
                        'CZK', 'ILS', 'SAR', 'TRY', 'THB', 'IDR', 'MYR', 'PHP', 'TWD', 'VND']);
                INSERT INTO crm_pipeline_entities (id, team_id, database_id, table_id, record_type, name,
                    user_id, primary_column_id, commercial_fields)
                VALUES (v_pipeline, t.team_id, v_database, v_table, 'company', 'Company deals',
                    t.owner_id, v_company, jsonb_build_object('outcome', v_outcome,
                        'money', jsonb_build_array(jsonb_build_object('amount', v_revenue,
                            'currency', v_currency))));
                INSERT INTO crm_company_deal_copy_pipelines (team_id, pipeline_id)
                VALUES (t.team_id, v_pipeline)
                ON CONFLICT (team_id) DO UPDATE SET pipeline_id = EXCLUDED.pipeline_id;
                INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
                VALUES (v_pipeline, 'crm_pipeline', t.owner_id, 'user', 'owner'),
                    (v_pipeline, 'crm_pipeline', t.team_id::text, 'team', 'edit');
            END IF;

            -- Stages the companies showed that the field lacks (only on an
            -- earlier pipeline whose stages were since edited) go after its last.
            SELECT c.property_definition_id INTO v_stage_definition FROM database_columns c WHERE c.id = v_stage;
            PERFORM 1 FROM property_definitions d WHERE d.id = v_stage_definition FOR UPDATE;
            INSERT INTO property_options (id, property_definition_id, string_value, display_order, color)
            SELECT pg_temp.deal_uuid(), v_stage_definition, missing.label, last.next_order + missing.n - 1,
                pg_temp.deal_color(last.options + missing.n - 1)
            FROM (SELECT label, row_number() OVER (ORDER BY lower(trim(label)), label) AS n
                  FROM (SELECT DISTINCT ON (lower(trim(w.stage_label))) w.stage_label AS label
                        FROM deal_wanted w
                        WHERE w.team_id = t.team_id AND w.stage_label IS NOT NULL
                          AND NOT EXISTS (SELECT 1 FROM property_options o
                              WHERE o.property_definition_id = v_stage_definition
                                AND lower(trim(o.string_value)) = lower(trim(w.stage_label)))
                        ORDER BY lower(trim(w.stage_label)), w.stage_label) labels) missing
            CROSS JOIN (SELECT coalesce(max(display_order) + 1, 0) AS next_order, count(*) AS options
                FROM property_options WHERE property_definition_id = v_stage_definition) last;
            GET DIAGNOSTICS v_added_options = ROW_COUNT;

            INSERT INTO deal_rows (company_id, row_id, position)
            SELECT w.company_id, pg_temp.deal_uuid(),
                v_base_position || lpad(to_hex(row_number() OVER (ORDER BY w.company_id)), 16, '0') || '80'
            FROM deal_wanted w WHERE w.team_id = t.team_id;

            INSERT INTO database_rows (id, table_id, position, created_by)
            SELECT r.row_id, v_table, r.position, t.owner_id FROM deal_rows r;

            INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
            SELECT pg_temp.deal_uuid(), r.row_id::text, 'DATABASE_ROW', c.property_definition_id, v.value
            FROM deal_rows r
            JOIN deal_wanted w ON w.company_id = r.company_id
            CROSS JOIN LATERAL (VALUES
                (v_company, jsonb_build_object('type', 'EntityReference', 'value', jsonb_build_array(
                    jsonb_build_object('entity_type', 'COMPANY', 'entity_id', w.company_id::text,
                        'specific_message_id', NULL)))),
                (v_stage, (SELECT jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array(o.id))
                    FROM property_options o
                    WHERE o.property_definition_id = v_stage_definition
                      AND lower(trim(o.string_value)) = lower(trim(w.stage_label))
                    ORDER BY o.display_order, o.id LIMIT 1)),
                (v_owner, w.owner),
                (v_revenue, w.revenue),
                -- Outcome from an unambiguous closed stage label, as the
                -- commercial-fields seeding set it; currency USD, an insert's
                -- default, in which company revenue was always kept.
                (v_outcome, (SELECT jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array(o.id))
                    FROM database_columns oc JOIN property_options o ON o.property_definition_id = oc.property_definition_id
                    WHERE oc.id = v_outcome AND o.string_value = CASE lower(trim(w.stage_label))
                        WHEN 'closed won' THEN 'Won' WHEN 'closed lost' THEN 'Lost' ELSE 'Open' END
                    ORDER BY o.display_order, o.id LIMIT 1)),
                (v_currency, (SELECT jsonb_build_object('type', 'SelectOption', 'value', jsonb_build_array(o.id))
                    FROM database_columns cc JOIN property_options o ON o.property_definition_id = cc.property_definition_id
                    WHERE cc.id = v_currency AND o.string_value = 'USD'
                    ORDER BY o.display_order, o.id LIMIT 1))
            ) v(column_id, value)
            JOIN database_columns c ON c.id = v.column_id
            WHERE v.value IS NOT NULL;

            INSERT INTO crm_company_deal_copies (company_id, pipeline_id, row_id, copied, source_values, stage_label)
            SELECT r.company_id, v_pipeline, r.row_id, true, w.source_values, w.stage_label
            FROM deal_rows r JOIN deal_wanted w ON w.company_id = r.company_id
            ON CONFLICT (company_id) DO UPDATE SET
                pipeline_id = EXCLUDED.pipeline_id, row_id = EXCLUDED.row_id, copied = EXCLUDED.copied,
                source_values = EXCLUDED.source_values, stage_label = EXCLUDED.stage_label, created_at = now();

            -- An earlier pipeline gets a new version journaled by row (and by
            -- Stage when it gained options), so open editors reload it. No ops
            -- and an incomplete inverse: a migration is not an undoable user action.
            IF v_appending THEN
                UPDATE database_tables d SET version = d.version + 1 WHERE d.id = v_table
                RETURNING d.version INTO v_version;
                INSERT INTO database_changes (database_id, table_id, version, ops, inverse)
                VALUES (v_database, v_table, v_version, '[]'::jsonb,
                    '{"formatVersion":1,"incomplete":true,"ops":[],"before":{"cells":{}},"after":{"cells":{}}}'::jsonb)
                RETURNING id INTO v_change;
                INSERT INTO database_change_rows (change_id, row_id, kind, columns)
                SELECT v_change, r.row_id, 'insert', array_agg(c.id ORDER BY c.position)
                FROM deal_rows r
                JOIN entity_properties ep ON ep.entity_type = 'DATABASE_ROW' AND ep.entity_id = r.row_id::text
                JOIN database_columns c ON c.table_id = v_table AND c.property_definition_id = ep.property_definition_id
                GROUP BY r.row_id;
                IF v_added_options > 0 THEN
                    INSERT INTO database_change_columns (change_id, column_id, kind)
                    VALUES (v_change, v_stage, 'add_options');
                END IF;
            END IF;
        EXCEPTION WHEN lock_not_available OR deadlock_detected THEN
            -- A restore must not commit half-complete. The migration can defer
            -- a contended team because its uncopied source values stay readable.
            IF p_strict THEN RAISE; END IF;
            RAISE NOTICE 'Company deal copy skipped team % whose pipeline was busy', t.team_id;
        END;
    END LOOP;
END;

DROP FUNCTION pg_temp.deal_column(UUID, UUID, TEXT, TEXT, TEXT, TEXT, BOOLEAN, BOOLEAN, TEXT[]);
DROP FUNCTION pg_temp.deal_color(BIGINT);
DROP FUNCTION pg_temp.deal_uuid();

INSERT INTO crm_retired_company_deal_definitions (property_definition_id)
SELECT DISTINCT key::uuid
FROM deal_values v JOIN crm_company_deal_copies l ON l.company_id = v.company_id
CROSS JOIN LATERAL jsonb_object_keys(l.source_values) key
ON CONFLICT DO NOTHING;
DROP TABLE deal_rows, deal_shared_pipelines, deal_matches, deal_entries, deal_references, deal_companies, deal_wanted, deal_values, deal_held;

END;
$copy$;

-- Run only at top level, outside a SQLx transaction. Each committed batch
-- leaves its exact source snapshot in the ledger, so a failed migration can
-- restart safely without replaying previously copied values or user edits.
CREATE PROCEDURE crm_retry_company_deal_copies()
LANGUAGE plpgsql AS $retry$
DECLARE
    after_company UUID := '00000000-0000-0000-0000-000000000000';
    company_ids UUID[];
BEGIN
    LOOP
        SELECT array_agg(id ORDER BY id) INTO company_ids FROM (
            SELECT id FROM crm_companies WHERE id > after_company ORDER BY id LIMIT 100
        ) page;
        EXIT WHEN company_ids IS NULL;
        PERFORM set_config('lock_timeout', '5s', true);
        BEGIN
            PERFORM crm_copy_company_deal_fields(company_ids, false);
        EXCEPTION WHEN lock_not_available THEN
            RAISE EXCEPTION 'Company deal retry could not acquire the copy lock; this page was not committed'
                USING ERRCODE = '55P03',
                    HINT = 'Run CALL crm_retry_company_deal_copies() again; earlier pages are committed and safe to repeat.';
        END;
        after_company := company_ids[cardinality(company_ids)];
        COMMIT;
    END LOOP;
END;
$retry$;
