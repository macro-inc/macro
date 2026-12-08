SET LOCAL lock_timeout = '5s';

-- Never activate completion admission before every existing task has a binding.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM task_catalog_binding_backfill
        WHERE singleton AND completed_at IS NOT NULL
    ) THEN
        RAISE EXCEPTION 'task catalog binding backfill must finish before completion policy activation';
    END IF;
END;
$$;

-- Controller IDs are pinned at creation. Deleted controllers leave the policy off,
-- not switched to another scope. Lock the controller separately in the admission
-- trigger so a concurrent toggle cannot race a completion decision.
CREATE OR REPLACE FUNCTION resolve_task_completion_policy(task_id UUID)
RETURNS TABLE(scope TEXT, team_id UUID, enabled BOOLEAN)
LANGUAGE SQL STABLE AS $$
    SELECT binding.scope_kind, binding.scope_team_id,
        CASE binding.scope_kind
            WHEN 'personal' THEN COALESCE(owner.prevent_completing_blocked_tasks, FALSE)
            WHEN 'team' THEN COALESCE(team.prevent_completing_blocked_tasks, FALSE)
            ELSE FALSE
        END
    FROM resolve_task_policy_scope(task_id) binding
    LEFT JOIN "User" owner ON binding.scope_kind = 'personal' AND owner.id = binding.scope_user_id
    LEFT JOIN team ON binding.scope_kind = 'team' AND team.id = binding.scope_team_id
$$;

-- Category metadata can extend this predicate without replacing policy admission.
CREATE FUNCTION task_status_is_completed(status_value JSONB) RETURNS BOOLEAN
LANGUAGE SQL IMMUTABLE PARALLEL SAFE AS $$
    SELECT COALESCE(status_value->'value' @>
        '["00000001-0000-0000-0002-000000000004"]'::jsonb, FALSE)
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
    IF NOT task_status_is_completed(NEW.values)
        OR (TG_OP = 'UPDATE' AND task_status_is_completed(OLD.values)) THEN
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
