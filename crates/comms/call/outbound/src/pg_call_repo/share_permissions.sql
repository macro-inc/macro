SELECT
    sp.id,
    sp."linkShare" AS "link_share?: LinkShare",
    sp."linkShareAccessLevel" AS "link_share_access_level?: AccessLevel",
    sp.team_share_access_level AS "team_share_access_level?: AccessLevel",
    c.user_id AS owner,
    COALESCE((
        SELECT json_agg(json_build_object(
            'channel_id', csp.channel_id,
            'access_level', csp.access_level
        ))
        FROM "ChannelSharePermission" csp
        WHERE csp.share_permission_id = sp.id
    ), '[]') AS "grants!: Json<Vec<ChannelSharePermission>>"
FROM call_entities c
JOIN "SharePermission" sp ON sp.id = c.share_permission_id
WHERE c.id = $1
