-- People outside the viewer's team who can open one entity: those it is
-- shared with by name, and the active members of each channel it is shared
-- into that the viewer is an active member of too, so no other channel's
-- roster is read. Agents, deactivated accounts and the viewer are left out.
--
-- Named grants come first, the newest first, then channel members by their
-- channel's newest grant; ties by id.
--
-- The entity's grants are read once by its index. The newest $5 named
-- grants, the $6 channels shared most recently and the first $7 members of
-- each by id are kept, so the candidates are bounded however widely the
-- entity is shared; each costs a hash probe against the viewer's team and
-- one primary key probe into "User".
WITH grants AS MATERIALIZED (
    SELECT ea.id, ea.source_type, ea.source_id, ea.updated_at
    FROM entity_access ea
    WHERE ea.entity_id = $1
        AND ea.entity_type = $2
        AND ea.source_type IN ('user', 'channel')
),
named AS MATERIALIZED (
    SELECT g.source_id AS user_id, g.updated_at
    FROM grants g
    WHERE g.source_type = 'user'
        AND g.source_id <> $3
    ORDER BY g.updated_at DESC, g.id
    LIMIT $5
),
-- The CASE casts a source id only when it looks like a uuid.
shared_channels AS MATERIALIZED (
    SELECT viewer.channel_id, max(g.updated_at) AS shared_at
    FROM grants g
    JOIN comms_channel_participants viewer
        ON viewer.channel_id = CASE
            WHEN g.source_id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
            THEN g.source_id::uuid
        END
        AND viewer.user_id = $3
        AND viewer.left_at IS NULL
    WHERE g.source_type = 'channel'
    GROUP BY viewer.channel_id
    ORDER BY shared_at DESC, viewer.channel_id
    LIMIT $6
),
candidates AS MATERIALIZED (
    SELECT DISTINCT ON (c.user_id) c.user_id, c.via, c.reached_at
    FROM (
        SELECT n.user_id, 0 AS via, n.updated_at AS reached_at
        FROM named n
        UNION ALL
        SELECT member.user_id, 1, sc.shared_at
        FROM shared_channels sc
        CROSS JOIN LATERAL (
            SELECT cp.user_id
            FROM comms_channel_participants cp
            WHERE cp.channel_id = sc.channel_id
                AND cp.left_at IS NULL
                AND cp.user_id <> $3
            ORDER BY cp.user_id
            LIMIT $7
        ) member
    ) c
    ORDER BY c.user_id, c.via, c.reached_at DESC
),
viewer_team AS MATERIALIZED (
    SELECT tu.team_id FROM team_user tu WHERE tu.user_id = $3
)
SELECT c.user_id AS "user_id!"
FROM candidates c
JOIN "User" account ON account.id = c.user_id
WHERE NOT account."isAgent"
    AND account."deactivatedAt" IS NULL
    AND NOT EXISTS (
        SELECT 1
        FROM team_user member_team
        JOIN viewer_team vt ON vt.team_id = member_team.team_id
        WHERE member_team.user_id = c.user_id
    )
ORDER BY c.via, c.reached_at DESC, c.user_id
LIMIT $4
