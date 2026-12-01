
        SELECT
            'database' as "item_type",
            de.database_id::text as "id",
            NULL::text as "document_version_id",
            de.user_id as "user_id",
            de.name as "name",
            NULL::text as "branched_from_id",
            NULL::bigint as "branched_from_version_id",
            NULL::bigint as "document_family_id",
            NULL::text as "file_type",
            de.appearance as "appearance",
            de.created_at as "created_at",
            de.updated_at as "updated_at",
            de.project_id as "project_id",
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
            de.trashed_at as "deleted_at",
            NULL::jsonb as "calendar_event",
            NULL::jsonb as "database_row",
            jsonb_build_object(
                'isHiddenInDrive', EXISTS (
                    SELECT 1 FROM forms hidden_form
                    WHERE hidden_form.database_id = de.database_id
                        AND hidden_form.is_hidden_in_drive
                )
            ) as "drive_fields",
            gi.group_key as "group_key",
            gi.group_order as "group_order",
            gi.group_total_count as "group_total_count",
            gi.row_in_group as "row_in_group"
        FROM GroupedItems gi
        -- Keep the indexed UUID column bare. Other Soup kinds can have legacy text ids.
        INNER JOIN database_entities de ON de.database_id = (CASE WHEN gi.item_type = 'database' THEN gi.id END)::uuid
        WHERE gi.item_type = 'database'
