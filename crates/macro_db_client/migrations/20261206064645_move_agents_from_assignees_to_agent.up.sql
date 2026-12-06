-- Agents leave Assignees for the Agent field (00000001-...-0017): every
-- `bot|` reference in the Assignees (00000001-...-0001) of a task, project
-- (INITIATIVE) or plain document moves to that entity's Agent. People and
-- hosted agent teammates (`macro|` ids) stay in Assignees, in their order.
--
-- One agent stays per entity. A task keeps the agent whose session on it
-- started most recently (a session linked to the task, or rooted in its
-- discussion, the way an assignment roots one), else the agent added last
-- (the last in the Assignees list: writers append); projects and documents
-- keep the one added last. An entity that already has an Agent keeps it.
-- Every moved entity gets a row in agent_field_migration_log: what it kept,
-- the agents it dropped, and its Assignees before the move.
--
-- Silent by construction: plain SQL publishes no property event, so no agent
-- trigger, routine, notification or search update runs. Nothing in the
-- database reacts either: entity_properties has no trigger but the
-- DATABASE_ROW cell check. An Assignees list left with only agents ends empty
-- ('null'), the way clearing Assignees in the app stores it; no creator is
-- backfilled. Plain documents take an Agent value too, though the field can't
-- be set on them: it reads like any value, and the trigger only acts on tasks.
--
-- Search indexes property values from those events, so after the deploy run
-- the search properties backfill (POST /internal/backfill/properties) for
-- TASK, INITIATIVE and DOCUMENT with updated_after just before this migration
-- ran: it reindexes, and starts nothing. An agent the previous release adds
-- to Assignees after this commits stays there; running this SQL again by hand
-- moves it the same way.
--
-- Production had about 900 such entities (2026-12-06). Candidates are found
-- through the Assignees definition's index; the writes touch only their rows.

SET LOCAL lock_timeout = '10s';

CREATE TABLE IF NOT EXISTS agent_field_migration_log (
    entity_id TEXT NOT NULL,
    entity_type property_entity_type NOT NULL,
    -- The agent the entity's Agent holds after the move.
    kept_agent_id TEXT NOT NULL,
    -- Agents the entity's Assignees held that its Agent doesn't.
    dropped_agent_ids TEXT [] NOT NULL,
    -- Whether the move wrote the Agent value (false: the entity already had one).
    wrote_agent BOOLEAN NOT NULL,
    -- The Assignees value before the move, to restore it on rollback.
    previous_assignees JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (entity_id, entity_type)
);

COMMENT ON TABLE agent_field_migration_log IS
    'One-off record of agents moved from Assignees to the Agent field (20261206064645).';

-- The Assignees rows holding an agent, locked until the migration commits so
-- no write lands between reading and rewriting them.
CREATE TEMP TABLE agent_field_candidates ON COMMIT DROP AS
SELECT
    assignees.id,
    assignees.entity_id,
    assignees.entity_type,
    assignees.values
FROM entity_properties AS assignees
WHERE assignees.property_definition_id = '00000001-0000-0000-0000-000000000001'
  AND assignees.entity_type IN ('TASK', 'INITIATIVE', 'DOCUMENT')
  AND EXISTS (
      SELECT 1
      FROM jsonb_array_elements(
          CASE
              WHEN jsonb_typeof(assignees.values -> 'value') = 'array'
                  THEN assignees.values -> 'value'
              ELSE '[]'::jsonb
          END
      ) AS reference
      WHERE reference ->> 'entity_id' LIKE 'bot|%'
  )
FOR UPDATE;

-- Each agent once, at its last position in the list.
CREATE TEMP TABLE agent_field_agents ON COMMIT DROP AS
SELECT
    candidate.entity_id,
    candidate.entity_type,
    reference.value ->> 'entity_id' AS agent_id,
    max(reference.position) AS position,
    count(*) OVER (PARTITION BY candidate.entity_id, candidate.entity_type) AS agents_on_entity
FROM agent_field_candidates AS candidate
CROSS JOIN LATERAL jsonb_array_elements(candidate.values -> 'value')
    WITH ORDINALITY AS reference (value, position)
WHERE reference.value ->> 'entity_id' LIKE 'bot|%'
GROUP BY candidate.entity_id, candidate.entity_type, reference.value ->> 'entity_id';

-- The agent each entity keeps.
CREATE TEMP TABLE agent_field_moves ON COMMIT DROP AS
WITH existing AS (
    -- An Agent value already there (written by the new release) wins.
    SELECT
        candidate.entity_id,
        candidate.entity_type,
        (
            SELECT reference ->> 'entity_id'
            FROM jsonb_array_elements(agent.values -> 'value') AS reference
            WHERE reference ->> 'entity_id' LIKE 'bot|%'
            LIMIT 1
        ) AS agent_id
    FROM agent_field_candidates AS candidate
    JOIN entity_properties AS agent
      ON agent.entity_id = candidate.entity_id
     AND agent.entity_type = candidate.entity_type
     AND agent.property_definition_id = '00000001-0000-0000-0000-000000000017'
    WHERE jsonb_typeof(agent.values -> 'value') = 'array'
),
ranked AS (
    SELECT
        agents.entity_id,
        agents.entity_type,
        agents.agent_id,
        row_number() OVER (
            PARTITION BY agents.entity_id, agents.entity_type
            ORDER BY last_session.started_at DESC NULLS LAST, agents.position DESC
        ) AS rank
    FROM agent_field_agents AS agents
    -- Only a task with several agents needs its sessions read.
    LEFT JOIN LATERAL (
        SELECT max(session.created_at) AS started_at
        FROM (
            SELECT linked.bot_id, linked.created_at
            FROM agent_session AS linked
            WHERE linked.task_id = agents.entity_id
            UNION ALL
            SELECT rooted.bot_id, rooted.created_at
            FROM comms_messages AS discussion
            JOIN agent_session AS rooted ON rooted.thread_id = discussion.id
            WHERE discussion.parent_entity_type = 'document'
              AND discussion.parent_entity_id = agents.entity_id
              AND discussion.thread_id IS NULL
        ) AS session
        WHERE agents.entity_type = 'TASK'
          AND agents.agents_on_entity > 1
          AND 'bot|' || session.bot_id::text = lower(agents.agent_id)
    ) AS last_session ON true
)
SELECT
    candidate.id AS assignees_id,
    candidate.entity_id,
    candidate.entity_type,
    candidate.values AS previous_assignees,
    coalesce(existing.agent_id, ranked.agent_id) AS kept_agent_id,
    existing.agent_id IS NULL AS wrote_agent
FROM agent_field_candidates AS candidate
JOIN ranked
  ON ranked.entity_id = candidate.entity_id
 AND ranked.entity_type = candidate.entity_type
 AND ranked.rank = 1
LEFT JOIN existing
  ON existing.entity_id = candidate.entity_id
 AND existing.entity_type = candidate.entity_type
 AND existing.agent_id IS NOT NULL;

INSERT INTO agent_field_migration_log (
    entity_id,
    entity_type,
    kept_agent_id,
    dropped_agent_ids,
    wrote_agent,
    previous_assignees
)
SELECT
    moves.entity_id,
    moves.entity_type,
    moves.kept_agent_id,
    coalesce(
        (
            SELECT array_agg(agents.agent_id ORDER BY agents.position)
            FROM agent_field_agents AS agents
            WHERE agents.entity_id = moves.entity_id
              AND agents.entity_type = moves.entity_type
              AND agents.agent_id <> moves.kept_agent_id
        ),
        ARRAY[]::TEXT []
    ),
    moves.wrote_agent,
    moves.previous_assignees
FROM agent_field_moves AS moves
ON CONFLICT (entity_id, entity_type) DO NOTHING;

-- The Agent value, where the entity has none. A row attached without a
-- value (or without an agent in it) takes the agent in place.
INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
SELECT
    uuidv7(),
    moves.entity_id,
    moves.entity_type,
    '00000001-0000-0000-0000-000000000017',
    jsonb_build_object(
        'type', 'EntityReference',
        'value', jsonb_build_array(
            jsonb_build_object('entity_id', moves.kept_agent_id, 'entity_type', 'USER')
        )
    )
FROM agent_field_moves AS moves
WHERE moves.wrote_agent
ON CONFLICT (entity_id, entity_type, property_definition_id) DO UPDATE
SET values = EXCLUDED.values,
    updated_at = now()
WHERE NOT EXISTS (
    SELECT 1
    FROM jsonb_array_elements(
        CASE
            WHEN jsonb_typeof(entity_properties.values -> 'value') = 'array'
                THEN entity_properties.values -> 'value'
            ELSE '[]'::jsonb
        END
    ) AS reference
    WHERE reference ->> 'entity_id' LIKE 'bot|%'
);

-- Assignees without the agents, in their order; empty reads 'null', as the
-- app stores cleared Assignees.
UPDATE entity_properties AS assignees
SET values = CASE
        WHEN remaining.refs IS NULL THEN 'null'::jsonb
        ELSE jsonb_set(moves.previous_assignees, '{value}', remaining.refs)
    END,
    updated_at = now()
FROM agent_field_moves AS moves
CROSS JOIN LATERAL (
    SELECT jsonb_agg(reference.value ORDER BY reference.position) AS refs
    FROM jsonb_array_elements(moves.previous_assignees -> 'value')
        WITH ORDINALITY AS reference (value, position)
    WHERE coalesce(reference.value ->> 'entity_id', '') NOT LIKE 'bot|%'
) AS remaining
WHERE assignees.id = moves.assignees_id;
