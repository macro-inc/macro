-- Nullable metadata preserves existing property-option writers during rollout.
SET LOCAL lock_timeout = '5s';

ALTER TABLE property_options
    ADD COLUMN task_status_category TEXT,
    ADD CONSTRAINT property_options_task_status_category_check CHECK (
        task_status_category IS NULL OR (
            property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
            AND task_status_category IN (
                'backlog', 'unstarted', 'started', 'in_review', 'completed', 'canceled'
            )
        )
    ) NOT VALID;

-- The option primary key bounds every lookup; missing metadata stays unknown.
CREATE FUNCTION task_status_category(option_id UUID)
RETURNS TEXT
LANGUAGE SQL STABLE STRICT PARALLEL SAFE
AS $$
    SELECT options.task_status_category
    FROM property_options AS options
    WHERE options.id = option_id
      AND options.property_definition_id = '00000001-0000-0000-0000-000000000002'::uuid
$$;

-- Decode old payloads without allowing malformed or multi-select data to look done.
CREATE FUNCTION task_status_category_from_value(property_value JSONB)
RETURNS TEXT
LANGUAGE SQL STABLE STRICT PARALLEL SAFE
AS $$
    SELECT CASE
        WHEN property_value->>'type' = 'SelectOption'
            AND jsonb_typeof(property_value->'value') = 'array'
        THEN CASE
            WHEN jsonb_array_length(property_value->'value') = 1
                AND (property_value->'value'->>0) ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN task_status_category((property_value->'value'->>0)::uuid)
        END
    END
$$;
