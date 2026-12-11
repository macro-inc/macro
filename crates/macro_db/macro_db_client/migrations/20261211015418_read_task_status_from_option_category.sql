-- Status semantics come from the selected option's category, so a catalog's own
-- options read like the system ones. Readers and completion admission use these.
-- STABLE now: they read property_options. No index or generated column uses them.
SET LOCAL lock_timeout = '5s';

CREATE FUNCTION task_status_categories(status_value JSONB) RETURNS TEXT[]
LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT ARRAY(
        SELECT option.option_group
        FROM jsonb_array_elements_text(
            CASE WHEN jsonb_typeof(status_value->'value') = 'array'
                THEN status_value->'value' ELSE '[]'::jsonb END
        ) selected(option_id)
        JOIN property_options option ON option.id = CASE
            WHEN selected.option_id
                ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN selected.option_id::uuid
        END
        WHERE option.option_group IS NOT NULL
    )
$$;

CREATE OR REPLACE FUNCTION task_status_is_completed(status_value JSONB) RETURNS BOOLEAN
LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT 'completed' = ANY(task_status_categories(status_value))
$$;

CREATE OR REPLACE FUNCTION task_status_is_closed(status_value JSONB) RETURNS BOOLEAN
LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT task_status_categories(status_value) && ARRAY['completed', 'canceled']
$$;

-- A task's own catalog option for a Status option from outside its catalog: a
-- system option (the deprecated legacy writers, system_properties_core
-- legacy_status_write) or another catalog's (a template captured elsewhere).
-- The pick, in order: the task catalog's option that is, or was copied from,
-- the requested option's built-in (source_option_id); the catalog's first
-- option in display order with the requested group; then the same two in the
-- system catalog, for a catalog without the status. An option already in the
-- task's catalog, or with no equivalent, returns option_id. A task created in
-- the same transaction has no binding yet; its initial scope stands in. Every
-- lookup seeks an owner key (unique_property_options_source_per_owner,
-- idx_property_options_definition_owner), so the cost does not grow with the
-- number of catalogs.
CREATE FUNCTION task_catalog_status_option(task_id TEXT, option_id UUID) RETURNS UUID
LANGUAGE SQL STABLE AS $$
    WITH scope AS (
        SELECT binding.scope_kind, binding.user_id, binding.team_id
        FROM task_catalog_bindings binding WHERE binding.document_id = task_id
        UNION ALL
        SELECT initial.scope_kind, initial.user_id, initial.team_id
        FROM initial_task_catalog_scope(task_id) initial
        WHERE NOT EXISTS (
            SELECT 1 FROM task_catalog_bindings WHERE document_id = task_id
        )
    ),
    -- Owner keys in the indexes' form: the task's catalog, then the system
    -- catalog (unowned options).
    catalog AS (
        SELECT 0 AS rank,
            CASE scope.scope_kind WHEN 'personal' THEN scope.user_id ELSE '' END AS owner_user,
            CASE scope.scope_kind WHEN 'team' THEN scope.team_id
                ELSE '00000000-0000-0000-0000-000000000000'::uuid END AS owner_team
        FROM (SELECT * FROM scope LIMIT 1) scope
        UNION ALL
        SELECT 1, '', '00000000-0000-0000-0000-000000000000'::uuid
        WHERE EXISTS (SELECT 1 FROM scope)
    ),
    requested AS (
        SELECT option.property_definition_id, option.option_group,
            COALESCE(option.source_option_id, option.id) AS built_in
        FROM property_options option
        JOIN catalog own_catalog ON own_catalog.rank = 0
        WHERE option.id = option_id
            AND option.option_group IS NOT NULL
            AND (COALESCE(option.owner_user_id, ''),
                COALESCE(option.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid))
                IS DISTINCT FROM (own_catalog.owner_user, own_catalog.owner_team)
    )
    SELECT COALESCE((
        SELECT pick.id
        FROM requested
        CROSS JOIN catalog
        CROSS JOIN LATERAL (
            SELECT 0 AS exact, own.id, own.display_order
            FROM property_options own
            WHERE own.id = requested.built_in
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
            UNION ALL
            SELECT 0, own.id, own.display_order
            FROM property_options own
            WHERE own.source_option_id = requested.built_in
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
            UNION ALL
            (SELECT 1, own.id, own.display_order
            FROM property_options own
            WHERE own.property_definition_id = requested.property_definition_id
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
                AND own.option_group = requested.option_group
            ORDER BY own.display_order, own.id
            LIMIT 1)
        ) pick
        ORDER BY catalog.rank, pick.exact, pick.display_order, pick.id
        LIMIT 1
    ), option_id)
$$;

-- A filter on a system Status option also matches every catalog copy of it
-- (source_option_id); any other option matches itself. Reads the selected
-- options by primary key, so it costs one lookup per selected option.
CREATE FUNCTION task_status_value_matches(status_value JSONB, option_ids UUID[])
RETURNS BOOLEAN LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT EXISTS (
        SELECT 1
        FROM jsonb_array_elements_text(
            CASE WHEN jsonb_typeof(status_value->'value') = 'array'
                THEN status_value->'value' ELSE '[]'::jsonb END
        ) selected(option_id)
        JOIN property_options option ON option.id = CASE
            WHEN selected.option_id
                ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN selected.option_id::uuid
        END
        WHERE option.id = ANY(option_ids) OR option.source_option_id = ANY(option_ids)
    )
$$;

-- The system options the selected Status options were copied from, indexed for
-- search next to the option ids so a system-option filter finds the copies.
CREATE FUNCTION task_status_source_option_ids(status_value JSONB) RETURNS UUID[]
LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT ARRAY(
        SELECT option.source_option_id
        FROM jsonb_array_elements_text(
            CASE WHEN jsonb_typeof(status_value->'value') = 'array'
                THEN status_value->'value' ELSE '[]'::jsonb END
        ) selected(option_id)
        JOIN property_options option ON option.id = CASE
            WHEN selected.option_id
                ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN selected.option_id::uuid
        END
        WHERE option.source_option_id IS NOT NULL
    )
$$;
