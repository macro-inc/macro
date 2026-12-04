
        SELECT
            'initiative' as "item_type",
            i.id::text as "id",
            NULL::text as "document_version_id",
            i.owner_user_id as "user_id",
            i.name as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            i.appearance as "appearance",
            i.created_at::timestamptz as "created_at",
            i.updated_at::timestamptz as "updated_at",
            p."parentId" as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            uh."updatedAt"::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            NULL::boolean as "is_completed",
            NULL::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            CASE
                WHEN p.id IS NOT NULL THEN jsonb_build_object('folderId', p.id)
                ELSE NULL
            END as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        -- Keep the indexed UUID column bare. Other Soup kinds can have legacy text ids.
        INNER JOIN initiative i ON i.id = (CASE WHEN gi.item_type = 'initiative' THEN gi.id END)::uuid
        LEFT JOIN "Project" p ON p.initiative_id = i.id AND p."deletedAt" IS NULL
        LEFT JOIN "UserHistory" uh
            ON uh."itemId" = i.id::text
            AND uh."itemType" = 'initiative'
            AND uh."userId" = $1
        WHERE gi.item_type = 'initiative'
