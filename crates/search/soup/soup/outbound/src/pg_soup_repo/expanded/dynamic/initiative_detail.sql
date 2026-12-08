
        SELECT
            'initiative' as "item_type",
            i.id::text as "id",
            NULL as "document_version_id",
            i.owner_user_id as "user_id",
            i.name as "name",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            i.appearance as "appearance",
            i.created_at::timestamptz as "created_at",
            i.updated_at::timestamptz as "updated_at",
            p."parentId" as "project_id",
            NULL as "is_persistent",
            NULL::text as "model",
            NULL as "sha",
            NULL as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            t.sort_ts as "sort_ts",
            t.sort_key as "sort_key",
            NULL as "is_completed",
            NULL::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            CASE
                WHEN p.id IS NOT NULL THEN jsonb_build_object('folderId', p.id)
                ELSE NULL
            END as "drive_fields"
        FROM TopItems t
        -- Keep the indexed UUID column bare. Other Soup kinds can have legacy text ids.
        INNER JOIN initiative i ON i.id = (CASE WHEN t.item_type = 'initiative' THEN t.id END)::uuid
        LEFT JOIN "Project" p ON p.initiative_id = i.id AND p."deletedAt" IS NULL
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = i.id::text
            AND uh."itemType" = 'initiative'
            AND uh."userId" = $1
        WHERE t.item_type = 'initiative'
