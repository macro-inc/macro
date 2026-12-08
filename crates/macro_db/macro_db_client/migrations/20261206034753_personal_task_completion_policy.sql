SET LOCAL lock_timeout = '2s';

ALTER TABLE "User" ADD COLUMN prevent_completing_blocked_tasks BOOLEAN NOT NULL DEFAULT FALSE;

-- Select the owner's team policy only for tasks with effective team-level access.
-- Neither recipient teams nor task numbering determine the owner's policy.
CREATE FUNCTION resolve_task_completion_policy(task_id UUID)
RETURNS TABLE(scope TEXT, team_id UUID, enabled BOOLEAN)
LANGUAGE SQL STABLE AS $$
    SELECT CASE WHEN access.owner_team_id IS NOT NULL AND access.has_team_level_access
                THEN 'team' ELSE 'personal' END,
           CASE WHEN access.has_team_level_access THEN access.owner_team_id END,
           CASE WHEN access.owner_team_id IS NOT NULL AND access.has_team_level_access
                THEN COALESCE(team.prevent_completing_blocked_tasks, FALSE)
                ELSE COALESCE(owner.prevent_completing_blocked_tasks, FALSE) END
    FROM resolve_task_access_scope(task_id) access
    LEFT JOIN team ON team.id = access.owner_team_id
    LEFT JOIN "User" owner ON owner.id = access.owner_user_id
$$;

-- Preserve the existing trigger, endpoint locks, terminal behavior, and typed rejection.
CREATE OR REPLACE FUNCTION guard_blocked_task_completion() RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    policy_enabled BOOLEAN;
    blocker_ids UUID[];
BEGIN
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

    SELECT enabled INTO policy_enabled FROM resolve_task_completion_policy(NEW.entity_id::uuid);
    IF NOT COALESCE(policy_enabled, FALSE) THEN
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
        RAISE EXCEPTION USING ERRCODE = '23514',
            CONSTRAINT = 'task_completion_blocked', MESSAGE = 'Task is blocked';
    END IF;
    RETURN NEW;
END;
$$;
