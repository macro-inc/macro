-- Copy each visible company's own Stage, Owner and Revenue onto a pipeline
-- entry, so those fields can leave Company. Additive: the company values,
-- the team's "Deal Stage" definition and every existing entry stay as they are.
--
-- A company is copied unless one of its entries in a live company pipeline
-- shared with its team already holds every value it has (the Stage by label,
-- trimmed, without regard to case): an entry in a pipeline only its owner can
-- see, as new pipelines are by default, shows the deal to no teammate. Each team's copies go into one "Company deals" pipeline built as a new
-- company pipeline is today: Company, Stage (the team's default stages), Outcome,
-- Owner, Revenue, Revenue currency. The Stage is resolved as the record showed
-- it; one that resolves to nothing showed as no stage and is copied as none.
-- Hidden companies are left out, as the legacy Sales copy left them.
--
-- crm_company_deal_copies records every company dealt with, copied or already
-- present, and is never reconsidered: rerunning this file (the release that
-- deletes the company values runs it first) copies only companies that got
-- values after this run, into the team's earlier copy pipeline when it is
-- still live, shared with the team and with its fields. Its stage rules are
-- not checked: like an entry already in a stage when a rule was added, a
-- copied entry meets a rule when it next enters that stage or has a required
-- field edited. That append takes the pipeline's locks in the
-- writers' order and journals its rows; a team whose pipeline is busy for 5s
-- is skipped and left for the next run, so it stays out of the ledger.
-- No table locks: a company that old code gives a value while this runs is
-- copied by the rerun, and a value read here that old code then changes no
-- longer matches source_values, so the cleanup keeps it. Row locks only: the
-- companies dealt with (key share, so none is deleted under the ledger) and
-- the entries counted as already holding their values (share, until commit),
-- team by team: a team whose entries stay busy for 5s has its companies
-- copied instead, and the other teams' entries still count.
SELECT pg_advisory_xact_lock(1413824845, 2);
SET LOCAL lock_timeout = '5s';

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

-- The visible companies holding a value that no earlier run dealt with. A
-- company's own Stage is on its team's "Deal Stage" definition once the team
-- customized its stages, else (and before that) on the system Stage.
CREATE TEMP TABLE deal_values ON COMMIT DROP AS
WITH team_def AS (
    SELECT d.team_id, d.id FROM property_definitions d
    WHERE d.team_id IS NOT NULL AND d.display_name = 'Deal Stage' AND NOT d.is_system
        AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
), held AS MATERIALIZED (
    -- One index probe per definition (an OR across them reads the whole
    -- table), each company's values gathered by definition id.
    SELECT ep.entity_id, jsonb_object_agg(definition.id::text, ep.values) AS held
    FROM (VALUES ('00000001-0000-0000-0000-000000000010'::uuid),
            ('00000001-0000-0000-0000-000000000011'), ('00000001-0000-0000-0000-000000000012')
        UNION ALL SELECT id FROM team_def) definition(id)
    CROSS JOIN LATERAL (
        SELECT ep.entity_id, ep.values FROM entity_properties ep
        WHERE ep.property_definition_id = definition.id AND ep.entity_type = 'COMPANY'
            AND coalesce(ep.values -> 'value', 'null') NOT IN ('null'::jsonb, '[]'::jsonb)
        OFFSET 0
    ) ep
    GROUP BY ep.entity_id
)
SELECT c.id AS company_id, c.team_id, td.id AS team_def,
    coalesce(s.legacy_stage_ids, '{}') AS legacy_stage_ids, h.held AS source_values,
    h.held -> td.id::text AS direct,
    h.held -> '00000001-0000-0000-0000-000000000010' AS sys,
    h.held -> '00000001-0000-0000-0000-000000000011' AS owner,
    h.held -> '00000001-0000-0000-0000-000000000012' AS revenue
FROM held h
-- A company's entity id is its id's canonical text; anything else names none.
JOIN crm_companies c ON c.id = (CASE
    WHEN h.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
    THEN h.entity_id END)::uuid
LEFT JOIN team_def td ON td.team_id = c.team_id
LEFT JOIN team_crm_settings s ON s.team_id = c.team_id
WHERE NOT c.hidden
    AND NOT EXISTS (SELECT 1 FROM crm_company_deal_copies l WHERE l.company_id = c.id);

-- Validate before copying so a malformed value cannot silently disappear.
DO $$ BEGIN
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
END $$;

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
-- A company being deleted or merged right now is locked by that writer: it is
-- skipped and left for the next run. One hidden since it was read is left out.
CREATE TEMP TABLE deal_companies (id UUID PRIMARY KEY) ON COMMIT DROP;
INSERT INTO deal_companies
SELECT c.id FROM crm_companies c WHERE c.id IN (SELECT w.company_id FROM deal_wanted w)
    AND NOT c.hidden
ORDER BY c.id FOR KEY SHARE OF c SKIP LOCKED;
DELETE FROM deal_wanted w WHERE NOT EXISTS (SELECT 1 FROM deal_companies c WHERE c.id = w.company_id);
ALTER TABLE deal_wanted ADD PRIMARY KEY (company_id);
-- The copy below reads each team's companies once per statement.
CREATE INDEX ON deal_wanted (team_id);
ANALYZE deal_wanted;

-- The companies' live entries: rows of the team's live company pipelines
-- shared with the team (the grant the legacy Sales copy wrote, at any level)
-- whose Company cell names them, with the Stage, Owner and Revenue (in
-- dollars) they hold, each from the first field of that name and type. Each pipeline's Company
-- cells are read in one fenced scan of
-- idx_entity_properties_property_definition_id, so the cost follows the
-- teams' entries; a probe per company through
-- idx_ep_database_row_references_gin read that index's whole pending list
-- every time.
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
FROM (
    SELECT p.team_id, p.id AS pipeline_id, p.table_id, cell.entity_id,
        reference ->> 'entity_id' AS company_id
    FROM crm_pipeline_entities p
    JOIN database_columns pc ON pc.id = p.primary_column_id
    CROSS JOIN LATERAL (
        SELECT ep.entity_id, ep.values -> 'value' AS refs FROM entity_properties ep
        WHERE ep.property_definition_id = pc.property_definition_id
          AND ep.entity_type = 'DATABASE_ROW' AND ep.values ->> 'type' = 'EntityReference'
        OFFSET 0
    ) cell
    CROSS JOIN LATERAL jsonb_array_elements(
        CASE WHEN jsonb_typeof(cell.refs) = 'array' THEN cell.refs ELSE '[]' END) reference
    WHERE p.team_id IN (SELECT team_id FROM deal_wanted)
      AND p.record_type = 'company' AND p.trashed_at IS NULL
      AND EXISTS (SELECT 1 FROM entity_access ea
          WHERE ea.entity_id = p.id AND ea.entity_type = 'crm_pipeline'
            AND ea.source_type = 'team' AND ea.source_id = p.team_id::text)
    OFFSET 0
) cells
JOIN deal_wanted w ON w.company_id = (CASE
        WHEN cells.company_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
        THEN cells.company_id END)::uuid
    AND w.team_id = cells.team_id
CROSS JOIN LATERAL (
    SELECT r.id, r.table_id, r.position FROM database_rows r
    WHERE r.id = (CASE
        WHEN cells.entity_id ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
        THEN cells.entity_id END)::uuid
      AND r.table_id = cells.table_id
    OFFSET 0
) r;

CREATE TEMP TABLE deal_entries ON COMMIT DROP AS SELECT * FROM deal_entry_cells;

-- The entries holding every value their company has. Team by team, their
-- rows, their cells and the options those cells name (so no Stage label they
-- show is renamed) are locked, then read again: one edited in between no
-- longer counts, and one that still holds the values keeps them until commit.
-- A team whose locks are not granted within 5s counts none of its entries, and
-- every one of its companies is copied instead.
CREATE TEMP TABLE deal_matches ON COMMIT DROP AS
SELECT DISTINCT w.team_id, e.row_id FROM deal_wanted w JOIN deal_entries e ON e.company_id = w.company_id
WHERE (w.stage_label IS NULL OR lower(trim(w.stage_label)) = e.stage_label)
  AND (w.owner_id IS NULL OR w.owner_id = e.owner_id)
  AND (w.revenue_value IS NULL OR w.revenue_value = e.revenue_value);
CREATE INDEX ON deal_matches (team_id, row_id);
ANALYZE deal_matches;
DO $$
DECLARE
    t RECORD;
BEGIN
    FOR t IN SELECT DISTINCT m.team_id FROM deal_matches m ORDER BY m.team_id LOOP
        BEGIN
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
END $$;
TRUNCATE deal_entries;
INSERT INTO deal_entries SELECT * FROM deal_entry_cells e WHERE e.row_id IN (SELECT m.row_id FROM deal_matches m);
DROP VIEW deal_entry_cells;

-- Already present: the first entry holding every value the company has.
INSERT INTO crm_company_deal_copies (company_id, pipeline_id, row_id, copied, source_values, stage_label)
SELECT DISTINCT ON (w.company_id) w.company_id, e.pipeline_id, e.row_id, false, w.source_values, w.stage_label
FROM deal_wanted w JOIN deal_entries e ON e.company_id = w.company_id
WHERE (w.stage_label IS NULL OR lower(trim(w.stage_label)) = e.stage_label)
  AND (w.owner_id IS NULL OR w.owner_id = e.owner_id)
  AND (w.revenue_value IS NULL OR w.revenue_value = e.revenue_value)
ORDER BY w.company_id, e.pipeline_id, e.position, e.row_id;
DELETE FROM deal_wanted w USING crm_company_deal_copies l WHERE l.company_id = w.company_id;

CREATE TEMP TABLE deal_rows (
    company_id UUID NOT NULL,
    row_id UUID NOT NULL,
    position TEXT COLLATE "C" NOT NULL
) ON COMMIT DROP;

DO $$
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
              AND EXISTS (SELECT 1 FROM entity_access ea
                  WHERE ea.entity_id = p.id AND ea.entity_type = 'crm_pipeline'
                    AND ea.source_type = 'team' AND ea.source_id = t.team_id::text)
              AND p.id IN (SELECT l.pipeline_id FROM crm_company_deal_copies l
                           JOIN crm_companies c ON c.id = l.company_id
                           WHERE c.team_id = t.team_id AND l.copied)
            ORDER BY p.created_at DESC, p.id DESC LIMIT 1
            FOR NO KEY UPDATE;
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
            FROM deal_rows r JOIN deal_wanted w ON w.company_id = r.company_id;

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
            -- Undone with its subtransaction; the next run copies the team.
            RAISE NOTICE 'Company deal copy skipped team % whose pipeline was busy', t.team_id;
        END;
    END LOOP;
END $$;

DROP FUNCTION pg_temp.deal_column(UUID, UUID, TEXT, TEXT, TEXT, TEXT, BOOLEAN, BOOLEAN, TEXT[]);
DROP FUNCTION pg_temp.deal_color(BIGINT);
DROP FUNCTION pg_temp.deal_uuid();
