SET LOCAL lock_timeout = '2s';

-- One server definition shared by dependency readers and completion admission.
CREATE FUNCTION task_status_is_closed(status_value JSONB) RETURNS BOOLEAN
LANGUAGE SQL IMMUTABLE PARALLEL SAFE AS $$
    SELECT COALESCE(status_value->'value' ?| ARRAY[
        '00000001-0000-0000-0002-000000000004',
        '00000001-0000-0000-0002-000000000005'], FALSE)
$$;
-- Drive every lookup from the requested tasks and the dependency primary key.
-- Deleted blockers no longer block. Missing Status values count as unfinished.
CREATE FUNCTION task_open_blockers(task_ids UUID[])
RETURNS TABLE(task_id UUID, blocker_id UUID)
LANGUAGE SQL STABLE AS $$
    SELECT edge.dependent_task_id, edge.blocker_task_id
    FROM unnest(task_ids) requested(task_id)
    JOIN task_dependency_edges edge ON edge.dependent_task_id = requested.task_id
    JOIN "Document" blocker ON blocker.id = edge.blocker_task_id::text
        AND blocker."deletedAt" IS NULL
    LEFT JOIN entity_properties status ON status.entity_id = blocker.id
        AND status.entity_type = 'TASK'
        AND status.property_definition_id = '00000001-0000-0000-0000-000000000002'
    WHERE NOT task_status_is_closed(status.values)
$$;

-- The storage guard covers legacy status writers as well as the properties
-- service. The task endpoint lock serializes dependency edits and admission.
CREATE FUNCTION guard_blocked_task_completion() RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    policy_enabled BOOLEAN;
    blocker_ids UUID[];
BEGIN
    -- Every status change, including reopen, joins endpoint serialization.
    IF NEW.entity_id !~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' THEN
        RETURN NEW;
    END IF;
    IF NOT COALESCE(NEW.values->'value' @>
        '["00000001-0000-0000-0002-000000000004"]'::jsonb, FALSE)
        OR (TG_OP = 'UPDATE' AND COALESCE(OLD.values->'value' @>
            '["00000001-0000-0000-0002-000000000004"]'::jsonb, FALSE)) THEN
        PERFORM lock_task_dependency_endpoints(ARRAY[NEW.entity_id::uuid], TRUE);
        RETURN NEW;
    END IF;

    SELECT team.prevent_completing_blocked_tasks INTO policy_enabled
    FROM team WHERE team.id = COALESCE(
        (SELECT owner_id::uuid FROM entity
            WHERE id = NEW.entity_id::uuid AND owner_type = 'team'),
        (SELECT team_id FROM team_task WHERE document_id = NEW.entity_id));
    IF NOT COALESCE(policy_enabled, FALSE) THEN
        PERFORM lock_task_dependency_endpoints(ARRAY[NEW.entity_id::uuid], TRUE);
        RETURN NEW;
    END IF;

    IF TG_OP = 'INSERT' THEN
        -- BEFORE INSERT also runs before UPSERT conflict resolution. Lock any
        -- conflicting assignment so deletion cannot turn the bypass into a new
        -- completion; the conflict UPDATE checks its actual OLD and NEW values.
        PERFORM 1 FROM entity_properties existing
        WHERE existing.entity_id = NEW.entity_id
            AND existing.entity_type = NEW.entity_type
            AND existing.property_definition_id = NEW.property_definition_id
        FOR UPDATE;
        IF FOUND THEN
            RETURN NEW;
        END IF;
    END IF;
    SELECT COALESCE(array_agg(blocker_task_id), '{}'::uuid[]) INTO blocker_ids
    FROM task_dependency_edges WHERE dependent_task_id = NEW.entity_id::uuid;
    PERFORM lock_task_dependency_endpoints(ARRAY[NEW.entity_id::uuid] || blocker_ids, TRUE);
    -- Discovery preceded locking. Refuse a newly added endpoint we did not lock.
    IF EXISTS (SELECT 1 FROM task_dependency_edges
        WHERE dependent_task_id = NEW.entity_id::uuid
          AND NOT (blocker_task_id = ANY(blocker_ids))) THEN
        RAISE EXCEPTION USING ERRCODE = '40001', MESSAGE = 'Task dependencies changed; retry';
    END IF;
    IF EXISTS (SELECT 1 FROM task_open_blockers(ARRAY[NEW.entity_id::uuid])) THEN
        RAISE EXCEPTION USING ERRCODE = '23514',
            CONSTRAINT = 'task_completion_blocked', MESSAGE = 'Task is blocked';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER task_completion_guard
BEFORE INSERT OR UPDATE OF values ON entity_properties
FOR EACH ROW WHEN (NEW.entity_type = 'TASK' AND
    NEW.property_definition_id = '00000001-0000-0000-0000-000000000002')
EXECUTE FUNCTION guard_blocked_task_completion();
