-- Start from the viewer's own memberships and look everything else up by key,
-- so the work is bounded by the channels the viewer is in. The OFFSET 0 fences
-- keep that shape under a generic plan, which estimates every viewer at the
-- table's average of a few memberships: the previous statement joined its
-- matched terms back to the viewer's channels in a nested loop there, channels
-- times matches, seconds for a viewer in a few thousand channels.
--
-- Channels are sorted before their names are resolved, so the LIMIT stops the
-- participant lookups once a page has matched.
--
-- A term that can name an address ($12, $13 beside $6, $11) also matches any
-- other active member's, in every kind of channel: one probe of the channel's
-- active members by key, made only for such a term.
--
-- With $17, every term also matches a named channel's outside members, as
-- channels_core's `outside_members` lists them for the device's search: at most 20 active
-- members other than the viewer who are neither agents, nor on the viewer's
-- team, nor on the viewer's work domain ($14). Their address's local part,
-- their name, and their domain unless it is a generic one ($15) match, though
-- a word never starts in the domain's last label (`com`). The probe runs per term only where the name did not match, stops at the first
-- member that does, and reads a name by key only after the cheap address
-- tests. Ids compare as stored (lowercase in practice): lowercasing every
-- member's address cost a quarter of the statement.
--
-- For a viewer in $16 or more channels that probe would read members in every
-- one of them, so a term first finds the people it can name (outsider_hit):
-- by their address's local part or domain through the trigram index on
-- "User", or by their profile name through the one on macro_user_info, each
-- spelled as its index is, then lists their memberships by key. Only the
-- channels among those memberships probe their outside members for that term,
-- with the same rule. A term without three letters or digits in a row, which
-- a trigram cannot narrow, and one naming more than 5,000 memberships still
-- probe every channel, after the other terms have rejected what they can. The
-- cap is a literal so a generic plan estimates the candidates small enough to
-- hash. A member without a "User" row, an account since deleted, names no
-- candidate: for such a viewer it no longer finds a channel by its address.
-- The candidates cover what the probe matches for unanchored terms, the
-- `%word%` and `(^|\W)word($|\W)` that name_search builds; an anchored term
-- can match a probe's domain head or name and not its candidate's.
WITH team AS MATERIALIZED (
    -- The viewer's team, read once.
    SELECT ARRAY(
        SELECT teammate.user_id
        FROM team_user viewer
        JOIN team_user teammate ON teammate.team_id = viewer.team_id
        WHERE viewer.user_id = $1
    ) AS ids
),
outsider_scope AS MATERIALIZED (
    SELECT (
        SELECT count(*)
        FROM (
            SELECT 1
            FROM comms_channel_participants mine
            WHERE mine.user_id = $1
                AND mine.left_at IS NULL
            LIMIT $16::bigint
        ) mine
    ) >= $16::bigint AS indexed
),
outsider_hit AS MATERIALIZED (
    SELECT term.pattern, candidate.channel_id
    FROM (
        SELECT DISTINCT term.pattern
        FROM unnest($6::text[] || $11::text[]) AS term(pattern)
        WHERE $17::bool
            AND term.pattern ~ '[[:alnum:]]{3}'
    ) term
    CROSS JOIN LATERAL (
        SELECT membership.channel_id
        FROM (
            SELECT u.id
            FROM "User" u
            WHERE NOT $7::bool
                AND split_part(split_part(u.id, '|', 2), '@', 1) ILIKE term.pattern
            UNION ALL
            -- A word without a dot stays inside the domain's head; one with
            -- a dot may run into its last label.
            SELECT u.id
            FROM "User" u
            WHERE NOT $7::bool
                AND strpos(term.pattern, '.') = 0
                AND left(
                    split_part(u.id, '@', 2),
                    length(split_part(u.id, '@', 2)) - strpos(reverse(split_part(u.id, '@', 2)), '.')
                ) ILIKE term.pattern
                AND lower(split_part(u.id, '@', 2)) <> ALL($15::text[])
            UNION ALL
            SELECT u.id
            FROM "User" u
            WHERE NOT $7::bool
                AND strpos(term.pattern, '.') > 0
                AND split_part(u.id, '@', 2) ILIKE term.pattern
                AND lower(split_part(u.id, '@', 2)) <> ALL($15::text[])
            UNION ALL
            SELECT u.id
            FROM macro_user_info mui
            JOIN "User" u ON u.macro_user_id = mui.macro_user_id
            WHERE NOT $7::bool
                AND (COALESCE(mui.first_name, '') || ' ' || COALESCE(mui.last_name, '')) ILIKE term.pattern
                AND concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ILIKE term.pattern
            UNION ALL
            SELECT u.id
            FROM "User" u
            WHERE $7::bool
                AND split_part(split_part(u.id, '|', 2), '@', 1) ~* term.pattern
            UNION ALL
            SELECT u.id
            FROM "User" u
            WHERE $7::bool
                AND strpos(term.pattern, '.') = 0
                AND left(
                    split_part(u.id, '@', 2),
                    length(split_part(u.id, '@', 2)) - strpos(reverse(split_part(u.id, '@', 2)), '.')
                ) ~* term.pattern
                AND lower(split_part(u.id, '@', 2)) <> ALL($15::text[])
            UNION ALL
            SELECT u.id
            FROM "User" u
            WHERE $7::bool
                AND strpos(term.pattern, '.') > 0
                AND split_part(u.id, '@', 2) ~* term.pattern
                AND lower(split_part(u.id, '@', 2)) <> ALL($15::text[])
            UNION ALL
            SELECT u.id
            FROM macro_user_info mui
            JOIN "User" u ON u.macro_user_id = mui.macro_user_id
            WHERE $7::bool
                AND (COALESCE(mui.first_name, '') || ' ' || COALESCE(mui.last_name, '')) ~* term.pattern
                AND concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ~* term.pattern
        ) person
        CROSS JOIN LATERAL (
            SELECT membership.channel_id
            FROM comms_channel_participants membership
            WHERE membership.user_id = person.id
                AND membership.left_at IS NULL
            OFFSET 0
        ) membership
        WHERE person.id <> $1
            AND person.id LIKE 'macro|%'
            AND person.id NOT LIKE '%.invalid'
            AND ($14::text IS NULL OR split_part(person.id, '@', 2) <> $14)
            AND person.id <> ALL((SELECT team.ids FROM team)::text[])
        LIMIT 5001
    ) candidate
)
SELECT c.id AS "id!", c.updated_at AS "updated_at!"
FROM (
    SELECT c.id, c.name, c.channel_type, c.updated_at
    FROM (
        SELECT me.channel_id
        FROM comms_channel_participants me
        WHERE me.user_id = $1
            AND me.left_at IS NULL
        OFFSET 0
    ) mine
    CROSS JOIN LATERAL (
        SELECT c.id, c.name, c.channel_type, c.updated_at
        FROM comms_channels c
        WHERE c.id = mine.channel_id
            AND (cardinality($2::uuid[]) = 0 OR c.id = ANY($2::uuid[]))
            AND (cardinality($3::text[]) = 0 OR c.channel_type::text = ANY($3::text[]))
            AND (
                $4::timestamptz IS NULL
                OR (c.updated_at, c.id) < ($4::timestamptz, $5::uuid)
            )
        OFFSET 0
    ) c
    ORDER BY c.updated_at DESC, c.id DESC
    OFFSET 0
) c
CROSS JOIN team
CROSS JOIN LATERAL (
    -- The other active participants' names, only for the channels named after
    -- them: each person by id, each bot from the registry or by primary key.
    SELECT array_agg(
        CASE
            WHEN other.user_id LIKE 'bot|%' THEN COALESCE(
                (
                    SELECT system_bot.name
                    FROM unnest($8::uuid[], $9::text[]) AS system_bot(id, name)
                    WHERE other.user_id = 'bot|' || system_bot.id::text
                    LIMIT 1
                ),
                (
                    -- Only a canonical id can equal 'bot|' || bots.id::text.
                    SELECT bot.name
                    FROM bots bot
                    WHERE bot.id = CASE
                            WHEN substr(other.user_id, 5)
                                ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                            THEN substr(other.user_id, 5)::uuid
                        END
                        AND bot.deleted_at IS NULL
                ),
                'Bot'
            )
            ELSE COALESCE(
                (
                    SELECT NULLIF(
                        concat_ws(
                            ' ',
                            NULLIF(mui.first_name, 'N/A'),
                            NULLIF(mui.last_name, 'N/A')
                        ),
                        ''
                    )
                    FROM "User" u
                    JOIN macro_user_info mui ON mui.macro_user_id = u.macro_user_id
                    WHERE u.id = other.user_id
                ),
                split_part(split_part(other.user_id, '|', 2), '@', 1)
            )
        END
    ) AS names
    FROM comms_channel_participants other
    WHERE other.channel_id = c.id
        AND other.left_at IS NULL
        AND other.user_id <> $1
        AND (
            c.channel_type = 'direct_message'
            OR (c.channel_type = 'private' AND NULLIF(BTRIM(c.name), '') IS NULL)
        )
) people
WHERE cardinality($6::text[]) > 0
    AND NOT EXISTS (
        SELECT 1
        FROM (
            -- Terms the candidates cover come first, so one of them rejects
            -- a channel before a term that probes every channel runs.
            SELECT term.pattern, term.member_address
            FROM unnest($6::text[], $12::text[]) WITH ORDINALITY AS term(pattern, member_address, position)
            ORDER BY
                (SELECT NOT scope.indexed FROM outsider_scope scope)
                    OR term.pattern !~ '[[:alnum:]]{3}'
                    OR term.pattern = ANY(ARRAY(
                        SELECT hit.pattern
                        FROM outsider_hit hit
                        GROUP BY hit.pattern
                        HAVING count(*) > 5000
                    )),
                term.position
            OFFSET 0
        ) p
        WHERE NOT COALESCE(
            (
                NULLIF(BTRIM(c.name), '') IS NOT NULL
                AND CASE
                    WHEN $7::bool THEN c.name ~* p.pattern
                    ELSE c.name ILIKE p.pattern
                END
            )
            OR EXISTS (
                SELECT 1
                FROM unnest(people.names) AS person(name)
                WHERE CASE
                    WHEN $7::bool THEN person.name ~* p.pattern
                    ELSE person.name ILIKE p.pattern
                END
            )
            OR EXISTS (
                SELECT 1
                FROM comms_channel_participants member
                WHERE p.member_address IS NOT NULL
                    AND member.channel_id = c.id
                    AND member.left_at IS NULL
                    AND member.user_id <> $1
                    AND member.user_id LIKE 'macro|%'
                    AND CASE
                        WHEN $7::bool THEN split_part(member.user_id, '|', 2) ~* p.member_address
                        ELSE split_part(member.user_id, '|', 2) ILIKE p.member_address
                    END
            )
            OR (
                $17::bool
                AND c.channel_type <> 'direct_message'
                AND NULLIF(BTRIM(c.name), '') IS NOT NULL
                AND (
                    (SELECT NOT scope.indexed FROM outsider_scope scope)
                    OR p.pattern !~ '[[:alnum:]]{3}'
                    OR p.pattern = ANY(ARRAY(
                        SELECT hit.pattern
                        FROM outsider_hit hit
                        GROUP BY hit.pattern
                        HAVING count(*) > 5000
                    ))
                    OR (p.pattern, c.id) IN (SELECT hit.pattern, hit.channel_id FROM outsider_hit hit)
                )
                AND EXISTS (
                    SELECT 1
                    FROM (
                        SELECT outsider.user_id
                        FROM comms_channel_participants outsider
                        WHERE outsider.channel_id = c.id
                            AND outsider.left_at IS NULL
                            AND outsider.user_id <> $1
                            AND outsider.user_id LIKE 'macro|%'
                            AND outsider.user_id NOT LIKE '%.invalid'
                            AND ($14::text IS NULL OR split_part(outsider.user_id, '@', 2) <> $14)
                            AND outsider.user_id <> ALL(team.ids)
                        ORDER BY outsider.user_id
                        LIMIT 20
                    ) outsider
                    CROSS JOIN LATERAL (
                        -- The domain, and the domain without its last label.
                        SELECT
                            split_part(outsider.user_id, '@', 2) AS whole,
                            left(
                                split_part(outsider.user_id, '@', 2),
                                length(split_part(outsider.user_id, '@', 2))
                                    - strpos(reverse(split_part(outsider.user_id, '@', 2)), '.')
                            ) AS head
                    ) member_domain
                    WHERE CASE
                            WHEN $7::bool THEN split_part(split_part(outsider.user_id, '|', 2), '@', 1) ~* p.pattern
                            ELSE split_part(split_part(outsider.user_id, '|', 2), '@', 1) ILIKE p.pattern
                        END
                        OR (
                            -- A word never starts in the domain's last label,
                            -- as subsequence_match's TOP_LEVEL_MARK rules: a
                            -- word without a dot stays inside one label, so it
                            -- must match the domain without its last label; a
                            -- word with a dot can't fit inside that label, so
                            -- it may match the whole domain. A regex pattern
                            -- escapes a typed dot, so it still holds one.
                            lower(split_part(outsider.user_id, '@', 2)) <> ALL($15::text[])
                            AND (
                                CASE
                                    WHEN $7::bool THEN member_domain.head ~* p.pattern
                                    ELSE member_domain.head ILIKE p.pattern
                                END
                                OR (
                                    strpos(p.pattern, '.') > 0
                                    AND CASE
                                        WHEN $7::bool THEN member_domain.whole ~* p.pattern
                                        ELSE member_domain.whole ILIKE p.pattern
                                    END
                                )
                            )
                        )
                        OR EXISTS (
                            SELECT 1
                            FROM "User" u
                            JOIN macro_user_info mui ON mui.macro_user_id = u.macro_user_id
                            WHERE u.id = outsider.user_id
                                AND CASE
                                    WHEN $7::bool THEN concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ~* p.pattern
                                    ELSE concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ILIKE p.pattern
                                END
                        )
                )
            ),
            false
        )
    )
    AND NOT EXISTS (
        SELECT 1
        FROM unnest($11::text[], $13::text[]) AS e(pattern, member_address)
        WHERE COALESCE(
            (
                NULLIF(BTRIM(c.name), '') IS NOT NULL
                AND CASE
                    WHEN $7::bool THEN c.name ~* e.pattern
                    ELSE c.name ILIKE e.pattern
                END
            )
            OR EXISTS (
                SELECT 1
                FROM unnest(people.names) AS person(name)
                WHERE CASE
                    WHEN $7::bool THEN person.name ~* e.pattern
                    ELSE person.name ILIKE e.pattern
                END
            )
            OR EXISTS (
                SELECT 1
                FROM comms_channel_participants member
                WHERE e.member_address IS NOT NULL
                    AND member.channel_id = c.id
                    AND member.left_at IS NULL
                    AND member.user_id <> $1
                    AND member.user_id LIKE 'macro|%'
                    AND CASE
                        WHEN $7::bool THEN split_part(member.user_id, '|', 2) ~* e.member_address
                        ELSE split_part(member.user_id, '|', 2) ILIKE e.member_address
                    END
            )
            OR (
                $17::bool
                AND c.channel_type <> 'direct_message'
                AND NULLIF(BTRIM(c.name), '') IS NOT NULL
                AND (
                    (SELECT NOT scope.indexed FROM outsider_scope scope)
                    OR e.pattern !~ '[[:alnum:]]{3}'
                    OR e.pattern = ANY(ARRAY(
                        SELECT hit.pattern
                        FROM outsider_hit hit
                        GROUP BY hit.pattern
                        HAVING count(*) > 5000
                    ))
                    OR (e.pattern, c.id) IN (SELECT hit.pattern, hit.channel_id FROM outsider_hit hit)
                )
                AND EXISTS (
                    SELECT 1
                    FROM (
                        SELECT outsider.user_id
                        FROM comms_channel_participants outsider
                        WHERE outsider.channel_id = c.id
                            AND outsider.left_at IS NULL
                            AND outsider.user_id <> $1
                            AND outsider.user_id LIKE 'macro|%'
                            AND outsider.user_id NOT LIKE '%.invalid'
                            AND ($14::text IS NULL OR split_part(outsider.user_id, '@', 2) <> $14)
                            AND outsider.user_id <> ALL(team.ids)
                        ORDER BY outsider.user_id
                        LIMIT 20
                    ) outsider
                    CROSS JOIN LATERAL (
                        -- The domain, and the domain without its last label.
                        SELECT
                            split_part(outsider.user_id, '@', 2) AS whole,
                            left(
                                split_part(outsider.user_id, '@', 2),
                                length(split_part(outsider.user_id, '@', 2))
                                    - strpos(reverse(split_part(outsider.user_id, '@', 2)), '.')
                            ) AS head
                    ) member_domain
                    WHERE CASE
                            WHEN $7::bool THEN split_part(split_part(outsider.user_id, '|', 2), '@', 1) ~* e.pattern
                            ELSE split_part(split_part(outsider.user_id, '|', 2), '@', 1) ILIKE e.pattern
                        END
                        OR (
                            lower(split_part(outsider.user_id, '@', 2)) <> ALL($15::text[])
                            AND (
                                CASE
                                    WHEN $7::bool THEN member_domain.head ~* e.pattern
                                    ELSE member_domain.head ILIKE e.pattern
                                END
                                OR (
                                    strpos(e.pattern, '.') > 0
                                    AND CASE
                                        WHEN $7::bool THEN member_domain.whole ~* e.pattern
                                        ELSE member_domain.whole ILIKE e.pattern
                                    END
                                )
                            )
                        )
                        OR EXISTS (
                            SELECT 1
                            FROM "User" u
                            JOIN macro_user_info mui ON mui.macro_user_id = u.macro_user_id
                            WHERE u.id = outsider.user_id
                                AND CASE
                                    WHEN $7::bool THEN concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ~* e.pattern
                                    ELSE concat_ws(' ', NULLIF(mui.first_name, 'N/A'), NULLIF(mui.last_name, 'N/A')) ILIKE e.pattern
                                END
                        )
                )
            ),
            false
        )
    )
ORDER BY c.updated_at DESC, c.id DESC
LIMIT $10
