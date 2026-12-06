-- Put the moved agents back in Assignees, and take away the Agent values the
-- move wrote, unless someone has changed them since. Undoing the Agent
-- property's own migration removes every Agent value anyway.
--
-- Assignees still holding exactly what the move wrote get their earlier
-- value back. Assignees changed since (a person added or removed, cleared)
-- keep the change: the moved agents they lack are added back at the end,
-- and nothing else is touched. An entity whose Assignees row is gone stays
-- without one.
SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '5min';

CREATE TEMP TABLE agent_field_restores ON COMMIT DROP AS
SELECT
    assignees.id AS assignees_id,
    assignees.values AS current_assignees,
    assignees.values IS NOT DISTINCT FROM log.written_assignees AS unchanged,
    log.previous_assignees,
    -- Every agent the move took out of Assignees, in their order there.
    coalesce(
        (
            SELECT jsonb_agg(reference.value ORDER BY reference.position)
            FROM jsonb_array_elements(log.previous_assignees -> 'value')
                WITH ORDINALITY AS reference (value, position)
            WHERE reference.value ->> 'entity_id' LIKE 'bot|%'
        ),
        '[]'::jsonb
    ) AS moved_agents
FROM agent_field_migration_log AS log
JOIN entity_properties AS assignees
  ON assignees.entity_id = log.entity_id
 AND assignees.entity_type = log.entity_type
 AND assignees.property_definition_id = '00000001-0000-0000-0000-000000000001'
FOR UPDATE OF assignees;

UPDATE entity_properties AS assignees
SET values = CASE
        WHEN restore.unchanged THEN restore.previous_assignees
        ELSE jsonb_build_object(
            'type', 'EntityReference',
            'value', restore.current_refs || coalesce(
                (
                    SELECT jsonb_agg(moved.value ORDER BY moved.position)
                    FROM jsonb_array_elements(restore.moved_agents)
                        WITH ORDINALITY AS moved (value, position)
                    WHERE NOT EXISTS (
                        SELECT 1
                        FROM jsonb_array_elements(restore.current_refs) AS present
                        WHERE present ->> 'entity_id' = moved.value ->> 'entity_id'
                    )
                ),
                '[]'::jsonb
            )
        )
    END,
    updated_at = now()
FROM (
    SELECT
        restores.*,
        CASE
            WHEN jsonb_typeof(restores.current_assignees -> 'value') = 'array'
                THEN restores.current_assignees -> 'value'
            ELSE '[]'::jsonb
        END AS current_refs
    FROM agent_field_restores AS restores
) AS restore
WHERE assignees.id = restore.assignees_id
  AND (
      restore.unchanged
      -- A changed list is written only when it lacks a moved agent.
      OR EXISTS (
          SELECT 1
          FROM jsonb_array_elements(restore.moved_agents) AS moved
          WHERE NOT EXISTS (
              SELECT 1
              FROM jsonb_array_elements(restore.current_refs) AS present
              WHERE present ->> 'entity_id' = moved ->> 'entity_id'
          )
      )
  );

DELETE FROM entity_properties AS agent
USING agent_field_migration_log AS log
WHERE agent.property_definition_id = '00000001-0000-0000-0000-000000000017'
  AND agent.entity_id = log.entity_id
  AND agent.entity_type = log.entity_type
  AND log.wrote_agent
  AND agent.values = jsonb_build_object(
      'type', 'EntityReference',
      'value', jsonb_build_array(
          jsonb_build_object('entity_id', log.kept_agent_id, 'entity_type', 'USER')
      )
  );

DROP TABLE agent_field_migration_log;
