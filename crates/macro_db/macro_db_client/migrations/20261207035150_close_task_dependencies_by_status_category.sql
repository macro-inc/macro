SET LOCAL lock_timeout = '2s';
SET LOCAL statement_timeout = '15s';

-- Dependency closure follows Status metadata, including Duplicate's canceled
-- category, without changing completion admission or task-policy locking.
CREATE OR REPLACE FUNCTION task_status_is_closed(status_value JSONB)
RETURNS BOOLEAN
LANGUAGE SQL STABLE PARALLEL SAFE AS $$
    SELECT COALESCE(status_category_from_value(
        status_value,
        '00000001-0000-0000-0000-000000000002'::uuid
    ) IN ('completed', 'canceled'), FALSE)
$$;
