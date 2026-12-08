-- Task scope is about effective sharing, not task numbering or membership alone.
-- This function only reads facts. Callers own task authorization and any write locks.
-- Document.owner matches document creation and direct owner-grant repair; entity stores separate property ownership.
CREATE FUNCTION public.resolve_task_access_scope(task_id uuid)
RETURNS TABLE (
    owner_user_id text,
    owner_team_id uuid,
    has_team_level_access boolean
)
LANGUAGE sql STABLE PARALLEL SAFE
AS $$
    SELECT
        CASE
            WHEN document.owner LIKE 'bot|%'
              OR document.owner ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
            THEN NULL::text
            ELSE document.owner
        END,
        owner_team.team_id,
        EXISTS (
            SELECT 1
            FROM public.entity_access grant_row
            WHERE grant_row.entity_id = task_id
              AND grant_row.entity_type = 'document'
              AND grant_row.source_type = 'team'
        )
        OR EXISTS (
            SELECT 1
            FROM (
                SELECT source_id
                FROM public.entity_access
                WHERE entity_id = task_id
                  AND entity_type = 'document'
                  AND source_type = 'channel'
                OFFSET 0
            ) grant_row
            CROSS JOIN LATERAL (
                SELECT 1
                FROM public.comms_channels channel
                WHERE channel.id = CASE
                    WHEN grant_row.source_id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                    THEN grant_row.source_id::uuid
                END
                  AND channel.channel_type = 'team'
                  AND channel.team_id IS NOT NULL
                OFFSET 0
            ) team_channel
        )
        OR (
            owner_team.team_id IS NOT NULL
            AND EXISTS (
                SELECT 1
                FROM public."DocumentPermission" document_permission
                JOIN public."SharePermission" share_permission
                  ON share_permission.id = document_permission."sharePermissionId"
                WHERE document_permission."documentId" = document.id
                  AND share_permission."linkShare" = 'TEAM'
                  AND share_permission."linkShareAccessLevel" IS NOT NULL
            )
        )
    FROM public."Document" document
    LEFT JOIN LATERAL public.owner_team(document.owner) owner_team ON TRUE
    WHERE document.id = task_id::text
$$;

COMMENT ON FUNCTION public.resolve_task_access_scope(uuid) IS
    'Read-only task owner and effective team-wide sharing facts; callers authorize and stabilize writes.';
