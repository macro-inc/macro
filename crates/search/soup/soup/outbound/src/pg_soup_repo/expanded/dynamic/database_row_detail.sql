
        SELECT
            'database_row' as "item_type",
            r.id::text as "id",
            NULL as "document_version_id",
            row_database.user_id as "user_id",
            NULL::text as "name",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            row_database.appearance as "appearance",
            r.created_at as "created_at",
            r.updated_at as "updated_at",
            NULL::text as "project_id",
            NULL as "is_persistent",
            NULL::text as "model",
            NULL as "sha",
            NULL as "sub_type",
            false as "is_email_attachment",
            true as "is_important",
            ARRAY[]::uuid[] as "status_option_ids",
            NULL::timestamptz as "viewed_at",
            t.sort_ts as "sort_ts",
            t.sort_key as "sort_key",
            NULL as "is_completed",
            NULL::timestamptz as "deleted_at",
            NULL::jsonb as "calendar_event",
            jsonb_build_object(
                'tableId', r.table_id,
                'databaseId', row_table.database_id,
                'title', NULLIF(BTRIM(
                    CASE title_cell.values ->> 'type'
                        WHEN 'String' THEN title_cell.values ->> 'value'
                        WHEN 'Number' THEN title_cell.values ->> 'value'
                        WHEN 'SelectOption' THEN COALESCE(title_option.string_value, title_option.number_value::text)
                        ELSE NULL
                    END
                ), ''),
                'tableName', row_table.name,
                'databaseName', row_database.name,
                'position', r.position,
                'createdBy', r.created_by
            ) as "database_row",
            NULL::jsonb as "drive_fields"
        FROM TopItems t
        -- Keep the indexed UUID column bare. Other Soup kinds can have legacy text ids.
        INNER JOIN database_rows r ON r.id = (CASE WHEN t.item_type = 'database_row' THEN t.id END)::uuid
        INNER JOIN database_tables row_table ON row_table.id = r.table_id
        INNER JOIN database_entities row_database ON row_database.database_id = row_table.database_id
        LEFT JOIN LATERAL (
            SELECT tc.property_definition_id
            FROM database_columns tc
            WHERE tc.table_id = r.table_id
            ORDER BY tc.position, tc.id
            LIMIT 1
        ) AS title_column ON TRUE
        LEFT JOIN entity_properties title_cell
          ON title_cell.entity_id = r.id::text
         AND title_cell.entity_type = 'DATABASE_ROW'
         AND title_cell.property_definition_id = title_column.property_definition_id
        LEFT JOIN property_options title_option
          ON title_cell.values ->> 'type' = 'SelectOption'
         AND title_option.property_definition_id = title_column.property_definition_id
         AND title_option.id = (CASE
             WHEN (title_cell.values -> 'value' ->> 0) ~ '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
             THEN title_cell.values -> 'value' ->> 0
         END)::uuid
        WHERE t.item_type = 'database_row'
