    ),
    -- The name the viewer knows each candidate by, the rule the channel list
    -- service applies after a timestamp page: an agent DM (a private channel
    -- with one persona) by its persona, a
    -- channel by its stored name, an unnamed public or team channel by its id,
    -- an unnamed private channel by its other members' names in byte order,
    -- and a DM by the other person. A person is their first and last name
    -- without "N/A" parts, or else the local part of their address.
    --
    -- Every candidate is named before the page is cut, since the name is the
    -- sort key: the work is the viewer's candidates, as a timestamp page's
    -- sort is, plus a probe by key for each DM or unnamed private channel.
    named_channels AS (
        SELECT uc.*, names.sort_name
        FROM user_channels uc
        LEFT JOIN LATERAL (
            SELECT agent.bot_id
            FROM comms_channel_agents agent
            WHERE uc.channel_type = 'private'
              AND agent.channel_id = uc.id
              AND agent.kind = 'direct'
              AND agent.user_id = $1
            OFFSET 0
        ) agent ON TRUE
        LEFT JOIN LATERAL (
            SELECT
                string_agg(person.name, ', ' ORDER BY person.name COLLATE "C") AS joined,
                (array_agg(person.name ORDER BY person.joined_at, person.user_id))[1] AS first
            FROM (
                -- Fenced so each person is named once, not once per aggregate.
                SELECT
                    other.user_id,
                    other.joined_at,
                    COALESCE(
                        (
                            SELECT CASE
                                WHEN BTRIM(full_name.name) <> '' THEN full_name.name
                            END
                            FROM "User" u
                            JOIN macro_user_info mui ON mui.macro_user_id = u.macro_user_id
                            CROSS JOIN LATERAL (
                                SELECT concat_ws(
                                    ' ',
                                    NULLIF(mui.first_name, 'N/A'),
                                    NULLIF(mui.last_name, 'N/A')
                                ) AS name
                            ) full_name
                            WHERE u.id = lower(other.user_id)
                            LIMIT 1
                        ),
                        split_part(split_part(lower(other.user_id), '|', 2), '@', 1)
                    ) AS name
                FROM comms_channel_participants other
                WHERE uc.channel_type IN ('direct_message', 'private')
                  AND (uc.name IS NULL OR uc.name = '')
                  AND agent.bot_id IS NULL
                  AND other.channel_id = uc.id
                  AND other.left_at IS NULL
                  AND other.user_id <> $1
                  AND other.user_id LIKE 'macro|%@%'
                OFFSET 0
            ) person
        ) people ON TRUE
        CROSS JOIN LATERAL (
            SELECT CASE
                WHEN agent.bot_id IS NOT NULL THEN COALESCE(
                    (
                        SELECT system_bot.name
                        FROM unnest($6::uuid[], $7::text[]) AS system_bot(id, name)
                        WHERE system_bot.id = agent.bot_id
                        LIMIT 1
                    ),
                    (SELECT bot.name FROM bots bot WHERE bot.id = agent.bot_id),
                    'Unavailable agent'
                )
                WHEN uc.name <> '' THEN uc.name
                WHEN uc.channel_type IN ('public', 'team') THEN '#' || left(uc.id::text, 8)
                WHEN uc.channel_type = 'private' THEN COALESCE(people.joined, 'Private channel')
                ELSE COALESCE(people.first, 'Direct message')
            END AS sort_name
        ) names
        -- Fenced so each name is built once, not again for the sort key.
        OFFSET 0
    ),
    paged_channels AS (
        SELECT nc.*, lower(nc.sort_name) COLLATE "und-x-icu" AS sort_key
        FROM named_channels nc
        WHERE $4::timestamptz IS NULL
            OR lower(nc.sort_name) COLLATE "und-x-icu" {comparison} lower($3::text) COLLATE "und-x-icu"
            OR (
                lower(nc.sort_name) COLLATE "und-x-icu" = lower($3::text) COLLATE "und-x-icu"
                AND (nc.updated_at, nc.id) < ($4::timestamptz, $5::uuid)
            )
        ORDER BY sort_key {direction}, nc.updated_at DESC, nc.id DESC
        LIMIT $2
    )
    SELECT
        pc.id as "id",
        pc.name as "name",
        pc.sort_name as "sort_name",
        pc.channel_type as "channel_type",
        pc.org_id as "org_id",
        pc.team_id as "team_id",
        pc.auto_join_team as "auto_join_team",
        pc.created_at as "created_at",
        pc.updated_at as "updated_at",
        pc.owner_id as "owner_id",
        cpj.participants as "participants_json",
        EXISTS (
            SELECT 1
            FROM comms_channel_participants cp_active
            WHERE cp_active.channel_id = pc.id
              AND cp_active.user_id = $1
              AND cp_active.left_at IS NULL
        ) as "is_participant"
    FROM paged_channels pc
    LEFT JOIN LATERAL (
        SELECT ARRAY_AGG(
            json_build_object(
                'channel_id', cp.channel_id,
                'user_id', cp.user_id,
                'role', cp.role,
                'joined_at', cp.joined_at,
                'left_at', cp.left_at
            )
        ) as participants
        FROM comms_channel_participants cp
        WHERE cp.channel_id = pc.id
          AND cp.left_at IS NULL
    ) cpj ON TRUE
    ORDER BY pc.sort_key {direction}, pc.updated_at DESC, pc.id DESC
