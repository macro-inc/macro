-- For each requested entity, the most direct of the viewer's grants on it,
-- with the channel or team it came through.
--
-- Rank: the viewer's own user grant, then a direct message, a channel, a
-- team; within a kind, a named source before an unnamed one, then by name
-- (byte order), then the lowest id.
--
-- Each requested entity's grants are probed by its index; the hashed subplan
-- drops other users' grants cheaply (as `= ANY($3)`, a generic plan compares
-- each grant with every source in turn), and the fenced lateral keeps stale
-- statistics from reading every grant the viewer holds and hashing them
-- against the batch.
WITH grants AS MATERIALIZED (
    SELECT req.entity_id, req.entity_type, ea.source_type, ea.source_id
    FROM unnest($1::uuid[], $2::text[]) AS req(entity_id, entity_type)
    CROSS JOIN LATERAL (
        SELECT ea.source_type, ea.source_id
        FROM entity_access ea
        WHERE ea.entity_id = req.entity_id
            AND ea.entity_type = req.entity_type
            AND (ea.source_id IN (SELECT unnest($3::text[]))) IS TRUE
        OFFSET 0
    ) ea
),
-- Only the sources some grant in the batch came through are looked up and
-- ranked, once each: not the viewer's every channel, and not once per grant.
matched AS MATERIALIZED (
    SELECT DISTINCT g.source_type, g.source_id FROM grants g
),
-- The CASE arms cast a source id only when it looks like a uuid.
viewer_sources AS MATERIALIZED (
    SELECT row_number() OVER (
            ORDER BY s.rank, s.name IS NULL, s.name COLLATE "C", s.ref_id
        )::int AS ord,
        s.*
    FROM (
        SELECT m.source_id,
            m.source_type,
            0 AS rank,
            NULL::text AS name,
            NULL::uuid AS ref_id,
            NULL::uuid AS channel_id,
            NULL::boolean AS channel_is_dm,
            NULL::text AS channel_name,
            NULL::uuid AS team_id,
            NULL::text AS team_name
        FROM matched m
        WHERE m.source_type = 'user' AND m.source_id = $4
        UNION ALL
        SELECT m.source_id,
            m.source_type,
            CASE WHEN c.channel_type = 'direct_message' THEN 1 ELSE 2 END,
            -- A direct message's name is its participants, not a label.
            CASE WHEN c.channel_type = 'direct_message' THEN NULL ELSE c.name END,
            c.id,
            c.id,
            c.channel_type = 'direct_message',
            c.name,
            NULL,
            NULL
        FROM matched m
        JOIN comms_channels c
            ON c.id = CASE
                WHEN m.source_id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                THEN m.source_id::uuid
            END
        WHERE m.source_type = 'channel'
        UNION ALL
        SELECT m.source_id, m.source_type, 3, t.name, t.id, NULL, NULL, NULL, t.id, t.name
        FROM matched m
        JOIN team t
            ON t.id = CASE
                WHEN m.source_id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                THEN m.source_id::uuid
            END
        WHERE m.source_type = 'team'
    ) s
),
-- Two lookups the per-grant step reads in constant time: each typed source's
-- rank, and each rank's source.
ranks AS (
    SELECT jsonb_object_agg(vs.source_type::text || ':' || vs.source_id, vs.ord) AS ord_by_key,
        jsonb_object_agg(vs.ord::text, jsonb_build_object(
            'source_id', vs.source_id,
            'source_type', vs.source_type,
            'channel_id', vs.channel_id,
            'channel_is_dm', vs.channel_is_dm,
            'channel_name', vs.channel_name,
            'team_id', vs.team_id,
            'team_name', vs.team_name
        )) AS source_by_ord
    FROM viewer_sources vs
),
-- Each entity's best-ranked grant. A grant whose source ranks nowhere (a user
-- grant to someone else, a deleted channel) reads as null and loses.
winners AS (
    SELECT g.entity_id,
        g.entity_type,
        (SELECT source_by_ord FROM ranks)
            -> min(((SELECT ord_by_key FROM ranks) ->> (g.source_type::text || ':' || g.source_id))::int)::text
            AS source
    FROM grants g
    GROUP BY g.entity_id, g.entity_type
)
SELECT w.entity_id AS "entity_id!",
    w.entity_type AS "entity_type!",
    w.source ->> 'source_id' AS "source_id!",
    (w.source ->> 'source_type')::entity_access_source_type AS "source_type!: EntityAccessSourceType",
    (w.source ->> 'channel_id')::uuid AS "channel_id?",
    (w.source ->> 'channel_is_dm')::boolean AS "channel_is_dm?",
    w.source ->> 'channel_name' AS "channel_name?",
    (w.source ->> 'team_id')::uuid AS "team_id?",
    w.source ->> 'team_name' AS "team_name?"
FROM winners w
WHERE w.source IS NOT NULL
