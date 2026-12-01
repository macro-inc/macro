
        SELECT
            'form' as "item_type",
            fm.id::text as "id",
            NULL::text as "document_version_id",
            fm.owner_id as "user_id",
            -- A form that created its database goes by that database's name.
            COALESCE(CASE WHEN fm.name_follows_database THEN (SELECT fde.name FROM database_entities fde WHERE fde.database_id = fm.database_id) END, fm.name) as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            fm.appearance as "appearance",
            fm.created_at as "created_at",
            fm.updated_at as "updated_at",
            fm.project_id as "project_id",
            NULL::boolean as "is_persistent",
            NULL::text as "model",
            NULL::text as "sha",
            NULL::document_sub_type_value as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            NULL::timestamptz as "viewed_at",
            gi.sort_ts as "sort_ts",
            gi.sort_key as "sort_key",
            NULL::boolean as "is_completed",
            fm.trashed_at as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            jsonb_build_object(
                'description', fm.description,
                'databaseId', fm.database_id,
                'tableId', fm.table_id,
                'status', fm.status,
                'audience', fm.audience,
                'isHiddenInDrive', fm.is_hidden_in_drive
            ) as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        -- Keep the indexed UUID column bare. Other Soup kinds can have legacy text ids.
        INNER JOIN forms fm ON fm.id = (CASE WHEN gi.item_type = 'form' THEN gi.id END)::uuid
        WHERE gi.item_type = 'form'
