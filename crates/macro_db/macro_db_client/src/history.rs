use sqlx::{Pool, Postgres};
mod delete_history;
mod upsert_history;
pub use delete_history::delete_user_history;
use document_sub_type::DocumentSubType;
use shared_types::item::{
    Item,
    map_item::{map_chat_item, map_document_item, map_project_item},
};
use system_properties_core::model::SystemPropertyKey;
pub use upsert_history::{
    add_user_history_for_project_tree, upsert_item_last_accessed,
    upsert_item_last_accessed_timestamp, upsert_user_history, upsert_user_history_timestamp,
};

/// Gets a users recently opened history.
#[tracing::instrument(skip(db))]
pub async fn get_user_history(db: &Pool<Postgres>, user_id: &str) -> anyhow::Result<Vec<Item>> {
    let status_property_id = SystemPropertyKey::STATUS_UUID;

    // Read each listed item's task facts once; lateral fences prevent stale estimates
    // from turning these keyed lookups into global subtype/property scans.
    let result: Vec<Item> = sqlx::query!(
        r#"
    WITH UserHistories AS (
        SELECT
            h."itemId" as item_id,
            h."itemType" as item_type,
            status_value.values AS status_value,
            dt_snapshot.sub_type AS sub_type
        FROM "UserHistory" h
        LEFT JOIN LATERAL (
            SELECT sub_type FROM document_sub_type
            WHERE document_id = CASE WHEN h."itemType" = 'document' THEN h."itemId" END
            OFFSET 0
        ) dt_snapshot ON true
        LEFT JOIN LATERAL (
            SELECT values FROM entity_properties
            WHERE entity_id = CASE WHEN dt_snapshot.sub_type = 'task' THEN h."itemId" END
                AND entity_type = 'TASK' AND property_definition_id = $2
            OFFSET 0
        ) status_value ON true
        WHERE h."userId" = $1
    ), DistinctStatusValues AS MATERIALIZED (
        SELECT DISTINCT status_value FROM UserHistories WHERE status_value IS NOT NULL
    ), StatusOptionIds AS MATERIALIZED (
        SELECT DISTINCT status_option_id(status_value) AS option_id FROM DistinctStatusValues
    ), StatusMetadata AS MATERIALIZED (
        SELECT option_id, status_category(option_id, $2) AS category
        FROM StatusOptionIds WHERE option_id IS NOT NULL
    ), StatusCategories AS MATERIALIZED (
        SELECT jsonb_object_agg(value.status_value::text, metadata.category) AS categories
        FROM DistinctStatusValues value
        LEFT JOIN StatusMetadata metadata
            ON metadata.option_id = status_option_id(value.status_value)
    ), Combined AS (
        SELECT
            'document' as "item_type!",
            d.id as "id!",
            CAST(COALESCE(di.id, db.id) as TEXT) as "document_version_id",
            d.owner as "user_id!",
            d.name as "name!",
            d."branchedFromId" as "branched_from_id",
            d."branchedFromVersionId" as "branched_from_version_id",
            d."documentFamilyId" as "document_family_id",
            d."fileType" as "file_type",
            d."createdAt"::timestamptz as "created_at",
            d."updatedAt"::timestamptz as "updated_at",
            d."projectId" as "project_id",
            d."deletedAt"::timestamptz as "deleted_at",
            NULL as "is_persistent",
            di.sha as "sha",
            uh.sub_type as "sub_type?: DocumentSubType",
            CASE 
                WHEN uh.sub_type = 'task'
                    AND status_categories.categories->>(uh.status_value::text) = 'completed'
                THEN true 
                WHEN uh.sub_type = 'task'
                THEN false
                ELSE NULL 
            END as "is_completed"
        FROM "Document" d
        INNER JOIN UserHistories uh ON uh.item_id = d.id AND uh.item_type = 'document'
        CROSS JOIN StatusCategories status_categories
        LEFT JOIN LATERAL (
            SELECT
                b.id
            FROM
                "DocumentBom" b
            WHERE
                b."documentId" = d.id
            ORDER BY
                b."createdAt" DESC
            LIMIT 1
        ) db ON true
        LEFT JOIN LATERAL (
            SELECT
                i.id,
                i."documentId",
                i."sha",
                i."createdAt",
                i."updatedAt"
            FROM
                "DocumentInstance" i
            WHERE
                i."documentId" = d.id
            ORDER BY
                i."updatedAt" DESC
            LIMIT 1
        ) di ON true
        UNION ALL
        SELECT
            'chat' as "item_type!",
            c.id as "id!",
            NULL as "document_version_id",
            c."userId" as "user_id!",
            c.name as "name!",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            c."createdAt"::timestamptz as "created_at",
            c."updatedAt"::timestamptz as "updated_at",
            c."projectId" as "project_id",
            c."deletedAt"::timestamptz as "deleted_at",
            c."isPersistent" as "is_persistent",
            NULL as "sha",
            NULL as "sub_type",
            NULL as "is_completed"
        FROM "Chat" c
        INNER JOIN UserHistories uh ON uh.item_id = c.id AND uh.item_type = 'chat'
        UNION ALL
        SELECT
            'project' as "item_type!",
            p.id as "id!",
            NULL as "document_version_id",
            p."userId" as "user_id!",
            p.name as "name!",
            NULL as "branched_from_id",
            NULL as "branched_from_version_id",
            NULL as "document_family_id",
            NULL as "file_type",
            p."createdAt"::timestamptz as "created_at",
            p."updatedAt"::timestamptz as "updated_at",
            p."parentId" as "project_id",
            p."deletedAt"::timestamptz as "deleted_at",
            NULL as "is_persistent",
            NULL as "sha",
            NULL as "sub_type",
            NULL as "is_completed"
        FROM "Project" p
        INNER JOIN UserHistories uh ON uh.item_id = p.id AND uh.item_type = 'project'
    )
    SELECT * FROM Combined
    ORDER BY updated_at DESC
    "#,
        user_id,
        status_property_id,
    )
    .try_map(|r| match r.item_type.as_ref() {
        "document" => {
            let document = map_document_item(
                r.id,
                r.user_id,
                r.document_version_id,
                r.name,
                r.created_at,
                r.updated_at,
                r.deleted_at,
                r.sha,
                r.file_type,
                r.document_family_id,
                r.branched_from_id,
                r.branched_from_version_id,
                r.project_id,
                r.sub_type,
                r.is_completed,
            )
            .map_err(|e| sqlx::Error::TypeNotFound {
                type_name: e.to_string(),
            })?;
            Ok(Item::Document(document))
        }
        "chat" => {
            let chat = map_chat_item(
                r.id,
                r.user_id,
                r.name,
                r.created_at,
                r.updated_at,
                r.deleted_at,
                r.project_id,
                r.is_persistent,
            )
            .map_err(|e| sqlx::Error::TypeNotFound {
                type_name: e.to_string(),
            })?;
            Ok(Item::Chat(chat))
        }
        "project" => {
            let project = map_project_item(
                r.id,
                r.user_id,
                r.name,
                r.created_at,
                r.updated_at,
                r.deleted_at,
                r.project_id,
            )
            .map_err(|e| sqlx::Error::TypeNotFound {
                type_name: e.to_string(),
            })?;
            Ok(Item::Project(project))
        }
        _ => Err(sqlx::Error::TypeNotFound {
            type_name: r.item_type,
        }),
    })
    .fetch_all(db)
    .await?;

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{Pool, Postgres};

    #[sqlx::test(fixtures(path = "../fixtures", scripts("simple_history")))]
    async fn test_get_user_history_simple(pool: Pool<Postgres>) -> anyhow::Result<()> {
        let recent = get_user_history(&pool, "macro|user@user.com").await?;
        assert_eq!(recent.len(), 3);

        let recent = recent
            .iter()
            .map(|i| match i {
                Item::Chat(c) => c.id.clone(),
                Item::Document(d) => d.document_id.clone(),
                Item::Project(p) => p.id.clone(),
            })
            .collect::<Vec<String>>();

        assert_eq!(
            recent,
            vec!["document-one", "document-two", "document-three"]
        );

        Ok(())
    }
}
