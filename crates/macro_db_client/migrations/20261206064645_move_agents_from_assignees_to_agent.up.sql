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
-- the agents it dropped, its Assignees before the move and what the move
-- wrote there (the down migration restores only an unchanged list).
--
-- Silent by construction: plain SQL publishes no property event, so no agent
-- trigger, routine, notification or search update runs. Nothing in the
-- database reacts either: entity_properties has no trigger but the
-- DATABASE_ROW cell check. An Assignees list left with only agents ends empty
-- ('null'), the way clearing Assignees in the app stores it; no creator is
-- backfilled. Plain documents take an Agent value too, though the field can't
-- be set on them: it reads like any value, and the trigger only acts on tasks.
-- The move keeps agents whatever their eligibility today: a deleted agent, or
-- one its task's people may no longer use, still lands in Agent (the app then
-- shows it by a generic name, and replacing or clearing it works as usual).
-- Checking eligibility here would mean dropping agents silently instead.
--
-- Search indexes property values from those events, so after the deploy run
-- the search properties backfill (POST /internal/backfill/properties) for
-- TASK, INITIATIVE and DOCUMENT with updated_after just before this migration
-- ran: it reindexes, and starts nothing.
--
-- After the deploy, check for agents the previous release's pods added to
-- Assignees after this committed (they keep writing until they are
-- replaced). It reads every Assignees row, like the scan below:
--
--   SELECT count(*) FROM entity_properties
--   WHERE property_definition_id = '00000001-0000-0000-0000-000000000001'
--     AND entity_type IN ('TASK', 'INITIATIVE', 'DOCUMENT')
--     AND (values -> 'value')::text LIKE '%"bot|%';
--
-- Not zero: run this file again by hand, in one transaction
-- (`psql "$DATABASE_URL" -1 -v ON_ERROR_STOP=1 -f <this file>`), after the
-- new release is fully out, then the search backfill again from just before
-- that run. It moves them the same way, and starts nothing.
-- It is safe to run any number of times: it only touches Assignees that
-- still hold an agent, an Agent already there wins, and an entity moved
-- before keeps one log row that gains the new run's dropped agents (its
-- previous Assignees gain the earlier run's agents, first, so a rollback
-- puts every moved agent back).
--
-- Cost: production had about 900 such entities (2026-12-06) among the
-- Assignees rows of a 10-100 million row table. No index finds a `bot|`
-- prefix inside the list: idx_ep_assignee_value_gin (jsonb_path_ops) serves
-- only equality, and for a `like_regex` or `starts with` jsonpath it returns
-- every Assignees row to recheck. So the scan reads every Assignees row,
-- through idx_entity_properties_property_definition_id (or a sequential
-- scan), with a cheap text match as its filter and no locks, so it can run
-- in parallel. Assignees rows sit in most heap pages, so it reads about the
-- whole table once. Measured on 20 million rows (2 million Assignees, 900
-- with an agent; PostgreSQL 18, warm OS cache): 1.0-1.5 s, against 3.5 s for
-- a locking scan with the per-element test. Only the rows it finds are then
-- locked (by primary key, 50 ms) and re-read, so a write that landed in
-- between is respected; the writes touch only those rows. The statement
-- timeout is far above that scaled to production and read from disk; it is
-- there to stop a runaway plan, not to bound the expected one. The lock
-- timeout also bounds the wait for a candidate row's lock: a writer holding
-- one for over 10 s (or a deadlock with one) fails the file, which rolls back
-- whole and can simply be run again.

SET LOCAL lock_timeout = '10s';
SET LOCAL statement_timeout = '30min';

-- Migration-local UUIDv7 for the Agent rows (uuidv7() needs PostgreSQL 18;
-- production runs 14); dropped at the end.
CREATE FUNCTION pg_temp.agent_field_uuid() RETURNS UUID LANGUAGE SQL VOLATILE AS $$
    SELECT encode(set_byte(set_byte(bytes, 6, (get_byte(bytes, 6) & 15) | 112),
        8, (get_byte(bytes, 8) & 63) | 128), 'hex')::uuid
    FROM (SELECT overlay(gen_random_bytes(16) placing
        decode(lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint), 12, '0'), 'hex')
        FROM 1 FOR 6) AS bytes) random;
$$;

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
    -- The Assignees value the move wrote: a rollback restores
    -- previous_assignees only while the entity still holds exactly this.
    written_assignees JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (entity_id, entity_type)
);

COMMENT ON TABLE agent_field_migration_log IS
    'One-off record of agents moved from Assignees to the Agent field (20261206064645).';

-- The Assignees rows holding an agent, found without taking any lock. The
-- text match is a cheap first pass over every Assignees row; the exact test
-- (an element whose entity_id starts with `bot|`) runs on the few it keeps.
CREATE TEMP TABLE agent_field_candidate_ids ON COMMIT DROP AS
SELECT found.id
FROM (
    SELECT assignees.id, assignees.values
    FROM entity_properties AS assignees
    WHERE assignees.property_definition_id = '00000001-0000-0000-0000-000000000001'
      AND assignees.entity_type IN ('TASK', 'INITIATIVE', 'DOCUMENT')
      AND (assignees.values -> 'value')::text LIKE '%"bot|%'
    OFFSET 0
) AS found
WHERE EXISTS (
    SELECT 1
    FROM jsonb_array_elements(
        CASE
            WHEN jsonb_typeof(found.values -> 'value') = 'array' THEN found.values -> 'value'
            ELSE '[]'::jsonb
        END
    ) AS reference
    WHERE reference ->> 'entity_id' LIKE 'bot|%'
);

-- Those rows, locked until the migration commits so no write lands between
-- reading and rewriting them, and read again under the lock: a row changed
-- since the scan is read as it is now, and left out if it no longer holds
-- an agent.
CREATE TEMP TABLE agent_field_candidates ON COMMIT DROP AS
SELECT
    assignees.id,
    assignees.entity_id,
    assignees.entity_type,
    assignees.values
FROM entity_properties AS assignees
WHERE assignees.id = ANY (ARRAY(SELECT candidate.id FROM agent_field_candidate_ids AS candidate))
  AND assignees.property_definition_id = '00000001-0000-0000-0000-000000000001'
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

-- The agent each entity keeps, and its Assignees without the agents.
CREATE TEMP TABLE agent_field_moves ON COMMIT DROP AS
WITH existing AS (
    -- An Agent value already there (written by the new release, or by an
    -- earlier run of this file) wins.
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
    -- Empty reads 'null', as the app stores cleared Assignees.
    CASE
        WHEN remaining.refs IS NULL THEN 'null'::jsonb
        ELSE jsonb_set(candidate.values, '{value}', remaining.refs)
    END AS written_assignees,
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
 AND existing.agent_id IS NOT NULL
CROSS JOIN LATERAL (
    SELECT jsonb_agg(reference.value ORDER BY reference.position) AS refs
    FROM jsonb_array_elements(candidate.values -> 'value')
        WITH ORDINALITY AS reference (value, position)
    WHERE coalesce(reference.value ->> 'entity_id', '') NOT LIKE 'bot|%'
) AS remaining;

-- An entity moved by an earlier run keeps its row, merged: the Agent this
-- run wrote if it wrote one, every agent either run dropped, the earlier
-- run's agents put back first in what this run found, and what this run
-- wrote.
INSERT INTO agent_field_migration_log AS log (
    entity_id,
    entity_type,
    kept_agent_id,
    dropped_agent_ids,
    wrote_agent,
    previous_assignees,
    written_assignees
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
    moves.previous_assignees,
    moves.written_assignees
FROM agent_field_moves AS moves
ON CONFLICT (entity_id, entity_type) DO UPDATE
SET kept_agent_id = CASE
        WHEN EXCLUDED.wrote_agent THEN EXCLUDED.kept_agent_id
        ELSE log.kept_agent_id
    END,
    wrote_agent = log.wrote_agent OR EXCLUDED.wrote_agent,
    dropped_agent_ids = ARRAY(
        SELECT dropped.agent_id
        FROM unnest(log.dropped_agent_ids || EXCLUDED.dropped_agent_ids)
            WITH ORDINALITY AS dropped (agent_id, position)
        WHERE dropped.agent_id <> CASE
                WHEN EXCLUDED.wrote_agent THEN EXCLUDED.kept_agent_id
                ELSE log.kept_agent_id
            END
        GROUP BY dropped.agent_id
        ORDER BY min(dropped.position)
    ),
    previous_assignees = jsonb_set(
        EXCLUDED.previous_assignees,
        '{value}',
        coalesce(
            (
                SELECT jsonb_agg(earlier.value ORDER BY earlier.position)
                FROM jsonb_array_elements(log.previous_assignees -> 'value')
                    WITH ORDINALITY AS earlier (value, position)
                WHERE earlier.value ->> 'entity_id' LIKE 'bot|%'
                  AND NOT EXISTS (
                      SELECT 1
                      FROM jsonb_array_elements(EXCLUDED.previous_assignees -> 'value') AS later
                      WHERE later ->> 'entity_id' = earlier.value ->> 'entity_id'
                  )
            ),
            '[]'::jsonb
        ) || (EXCLUDED.previous_assignees -> 'value')
    ),
    written_assignees = EXCLUDED.written_assignees;

-- The Agent value, where the entity has none. A row attached without a
-- value (or without an agent in it) takes the agent in place.
INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
SELECT
    pg_temp.agent_field_uuid(),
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

-- Assignees without the agents, in their order.
UPDATE entity_properties AS assignees
SET values = moves.written_assignees,
    updated_at = now()
FROM agent_field_moves AS moves
WHERE assignees.id = moves.assignees_id;

DROP FUNCTION pg_temp.agent_field_uuid();
