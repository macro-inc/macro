-- Keep decoding separate from option metadata so callers can deduplicate IDs
-- before looking up their categories. Invalid or multi-valued payloads stay unknown.
CREATE FUNCTION task_status_option_id(property_value JSONB)
RETURNS UUID
LANGUAGE SQL IMMUTABLE STRICT PARALLEL SAFE
AS $$
    SELECT CASE
        WHEN property_value->>'type' = 'SelectOption'
            AND jsonb_typeof(property_value->'value') = 'array'
        THEN CASE
            WHEN jsonb_array_length(property_value->'value') = 1
                AND jsonb_typeof(property_value->'value'->0) = 'string'
                AND (property_value->'value'->>0) ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN (property_value->'value'->>0)::uuid
        END
    END
$$;
