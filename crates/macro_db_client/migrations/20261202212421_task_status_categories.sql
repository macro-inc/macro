-- Status is a semantic role on existing single-select string definitions.
-- Keep the wire data type readable by binaries deployed before this migration.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

ALTER TABLE property_definitions
    ADD COLUMN is_status BOOLEAN NOT NULL DEFAULT false,
    ADD CONSTRAINT property_definitions_status_type_check CHECK (
        NOT is_status OR (data_type = 'SELECT_STRING' AND NOT is_multi_select)
    ) NOT VALID;

ALTER TABLE property_options
    ADD COLUMN status_category TEXT,
    ADD COLUMN status_lifecycle TEXT,
    ADD CONSTRAINT property_options_status_category_check CHECK (
        (status_category IS NULL AND status_lifecycle IS NULL) OR (
            status_category IN (
                'backlog', 'unstarted', 'started', 'in_review', 'completed', 'canceled'
            ) AND status_category IS NOT NULL
            AND status_lifecycle IN ('active', 'retiring', 'retired')
            AND status_lifecycle IS NOT NULL
        )
    ) NOT VALID;

-- The definition primary key bounds validation independently of the option count.
CREATE FUNCTION validate_status_option_metadata()
RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    status_definition BOOLEAN;
BEGIN
    SELECT is_status INTO status_definition FROM property_definitions
    WHERE id = NEW.property_definition_id FOR KEY SHARE;
    IF NEW.status_category IS NOT NULL AND NOT COALESCE(status_definition, false) THEN
        RAISE EXCEPTION 'status metadata requires a status definition' USING ERRCODE = '23514';
    END IF;
    IF NEW.status_category IS NOT NULL AND NEW.status_lifecycle IS NULL THEN
        NEW.status_lifecycle := 'active';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER validate_status_option_metadata
BEFORE INSERT OR UPDATE OF property_definition_id, status_category, status_lifecycle
ON property_options FOR EACH ROW EXECUTE FUNCTION validate_status_option_metadata();

CREATE FUNCTION preserve_status_definition_role()
RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF OLD.is_status AND NOT NEW.is_status THEN
        RAISE EXCEPTION 'status definition role is immutable' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
CREATE TRIGGER preserve_status_definition_role
BEFORE UPDATE OF is_status ON property_definitions
FOR EACH ROW EXECUTE FUNCTION preserve_status_definition_role();

-- The option primary key bounds every lookup; missing metadata stays unknown.
CREATE FUNCTION status_category(option_id UUID, expected_definition_id UUID)
RETURNS TEXT
LANGUAGE SQL STABLE STRICT PARALLEL SAFE
AS $$
    SELECT options.status_category FROM property_options AS options
    WHERE options.id = option_id
      AND options.property_definition_id = expected_definition_id
$$;

-- Decode old payloads without allowing malformed or multi-select data to look done.
CREATE FUNCTION status_category_from_value(property_value JSONB, expected_definition_id UUID)
RETURNS TEXT
LANGUAGE SQL STABLE STRICT PARALLEL SAFE
AS $$
    SELECT CASE
        WHEN property_value->>'type' = 'SelectOption'
            AND jsonb_typeof(property_value->'value') = 'array'
        THEN CASE
            WHEN jsonb_array_length(property_value->'value') = 1
                AND (property_value->'value'->>0) ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
            THEN status_category((property_value->'value'->>0)::uuid, expected_definition_id)
        END
    END
$$;
