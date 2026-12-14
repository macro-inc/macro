-- Completion admission and open blockers read the stored Status group
-- (entity_properties.status_option_group) instead of reading the selected
-- option per row, and the per-row Status functions go. Every Rust writer sets
-- the group in the statement that writes the value, and the previous migration
-- re-stored the rows written before that. The guard fires on the same writes as
-- before (INSERT, UPDATE OF values), and the writer sets NEW's group in that
-- statement.
--
-- Nothing calls the dropped functions once the guard and task_open_blockers
-- are replaced: Rust reads the stored facts and maps Status writes to a
-- catalog's option itself (properties_outbound::status_facts).
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '15s';

CREATE OR REPLACE FUNCTION task_open_blockers(task_ids UUID[])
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
    -- A blocker without Status, or selecting no option, is open.
    WHERE status.status_option_group IS NULL
        OR status.status_option_group NOT IN ('completed', 'canceled')
$$;

CREATE OR REPLACE FUNCTION guard_blocked_task_completion() RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    policy_scope RECORD;
    policy_enabled BOOLEAN := FALSE;
    has_binding BOOLEAN;
    blocker_ids UUID[];
BEGIN
    IF NEW.entity_id !~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$' THEN
        RETURN NEW;
    END IF;
    IF NEW.status_option_group IS DISTINCT FROM 'completed'
        OR (TG_OP = 'UPDATE' AND OLD.status_option_group = 'completed') THEN
        PERFORM lock_task_dependency_endpoints(ARRAY[NEW.entity_id::uuid], TRUE);
        RETURN NEW;
    END IF;

    SELECT * INTO policy_scope FROM resolve_task_policy_scope(NEW.entity_id::uuid);
    has_binding := FOUND;
    IF has_binding THEN
        BEGIN
            IF policy_scope.scope_kind = 'personal' THEN
                PERFORM 1 FROM "User" WHERE id = policy_scope.scope_user_id FOR SHARE NOWAIT;
            ELSIF policy_scope.scope_kind = 'team' THEN
                PERFORM 1 FROM team WHERE id = policy_scope.scope_team_id FOR SHARE NOWAIT;
            END IF;
        EXCEPTION WHEN lock_not_available THEN
            RAISE EXCEPTION USING ERRCODE = '40001', MESSAGE = 'Task completion policy changed; retry';
        END;
        SELECT enabled INTO policy_enabled
        FROM resolve_task_completion_policy(NEW.entity_id::uuid);
    END IF;

    IF NOT COALESCE(policy_enabled, FALSE) AND has_binding THEN
        PERFORM lock_task_dependency_endpoints(ARRAY[NEW.entity_id::uuid], TRUE);
        RETURN NEW;
    END IF;

    IF TG_OP = 'INSERT' THEN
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
    IF EXISTS (SELECT 1 FROM task_dependency_edges
        WHERE dependent_task_id = NEW.entity_id::uuid
          AND NOT (blocker_task_id = ANY(blocker_ids))) THEN
        RAISE EXCEPTION USING ERRCODE = '40001', MESSAGE = 'Task dependencies changed; retry';
    END IF;
    IF EXISTS (SELECT 1 FROM task_open_blockers(ARRAY[NEW.entity_id::uuid])) THEN
        IF NOT has_binding THEN
            RAISE EXCEPTION USING ERRCODE = '23514',
                CONSTRAINT = 'task_catalog_binding_missing', MESSAGE = 'Task binding is missing';
        END IF;
        RAISE EXCEPTION USING ERRCODE = '23514',
            CONSTRAINT = 'task_completion_blocked', MESSAGE = 'Task is blocked';
    END IF;
    RETURN NEW;
END;
$$;

DROP FUNCTION task_status_is_completed(JSONB);
DROP FUNCTION task_status_is_closed(JSONB);
DROP FUNCTION task_status_categories(JSONB);
DROP FUNCTION task_status_value_matches(JSONB, UUID[]);
DROP FUNCTION task_status_source_option_ids(JSONB);
DROP FUNCTION task_catalog_status_option(TEXT, UUID);
