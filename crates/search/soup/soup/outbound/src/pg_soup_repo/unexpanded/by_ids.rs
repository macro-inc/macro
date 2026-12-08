use crate::{map_soup_type, pg_soup_repo::type_err};
use document_sub_type::DocumentSubType;
use entity_kind::{Entity, EntityType};
use macro_user_id::user_id::MacroUserIdStr;
use soup_types::item::SoupItem;
use sqlx::PgPool;
use std::str::FromStr;
use uuid::Uuid;
use {
    system_properties_core::model::StatusOption, system_properties_core::model::SystemPropertyKey,
};

/// Returns objects that a user has EXPLICIT access to by their IDs, including project items.
///
/// This function only returns items that the user has been directly granted permissions for.
/// If a user has access to a project that contains other items, those "child" items will NOT
/// be included in the results unless the user has been explicitly granted permissions on them.
/// This ensures that only directly authorized items are returned, not those with implicit
/// (inherited) access. Result order is unspecified.
#[tracing::instrument(err, skip(db, entities))]
pub async fn unexpanded_soup_by_ids<'a>(
    db: &PgPool,
    user_id: MacroUserIdStr<'_>,
    entities: impl IntoIterator<Item = &'a Entity<'a>>,
) -> Result<Vec<SoupItem<()>>, sqlx::Error> {
    let mut document_ids = Vec::new();
    let mut chat_ids = Vec::new();
    let mut project_ids = Vec::new();

    entities.into_iter().for_each(|e| match e.entity_type {
        EntityType::Chat => chat_ids.push(e.entity_id.to_string()),
        EntityType::Document => document_ids.push(e.entity_id.to_string()),
        EntityType::Project => project_ids.push(e.entity_id.to_string()),
        _ => {}
    });

    if document_ids.is_empty() && chat_ids.is_empty() && project_ids.is_empty() {
        return Ok(Vec::new());
    }

    let status_property_id = SystemPropertyKey::STATUS_UUID;
    let completed_option_id = StatusOption::COMPLETED_UUID.to_string();

    let items: Vec<SoupItem<()>> = sqlx::query!(
        r#"
        WITH user_source_ids AS (
            SELECT cp.channel_id::text as source_id FROM comms_channel_participants cp
                WHERE cp.user_id = $1 AND cp.left_at IS NULL
            UNION ALL
            SELECT t.team_id::text FROM team_user t
                WHERE t.user_id = $1
            UNION ALL
            SELECT $1
        ),
        Combined AS (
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
                d.appearance as "appearance",
                d."createdAt"::timestamptz as "created_at!",
                d."updatedAt"::timestamptz as "updated_at!",
                d."projectId" as "project_id",
                NULL as "is_persistent",
                NULL::text as "model",
                di.sha as "sha",
                dt.sub_type as "sub_type?: DocumentSubType",
                uh."updatedAt"::timestamptz as "viewed_at",
                d."updatedAt"::timestamptz as "sort_ts!",
                CASE
                    WHEN dt.sub_type = 'task'
                        AND ep_status.values->'value' ? $5
                    THEN true
                    WHEN dt.sub_type = 'task'
                    THEN false
                    ELSE NULL
                END as "is_completed",
                d."deletedAt"::timestamptz as "deleted_at",
                NULL::uuid as "initiative_id"
            FROM "Document" d
            LEFT JOIN document_sub_type dt ON dt.document_id = d.id
            LEFT JOIN entity_properties ep_status
                ON dt.sub_type = 'task'
                AND ep_status.entity_id = d.id
                AND ep_status.entity_type = 'TASK'
                AND ep_status.property_definition_id = $6
            LEFT JOIN "UserHistory" uh
                ON uh."itemId" = d.id
                AND uh."itemType" = 'document'
                AND uh."userId" = $1
            LEFT JOIN LATERAL (
                SELECT b.id
                FROM "DocumentBom" b
                WHERE b."documentId" = d.id
                ORDER BY b."createdAt" DESC
                LIMIT 1
            ) db ON true
            LEFT JOIN LATERAL (
                SELECT i.id, i.sha
                FROM "DocumentInstance" i
                WHERE i."documentId" = d.id
                ORDER BY i."updatedAt" DESC
                LIMIT 1
            ) di ON true
            WHERE d."deletedAt" IS NULL
            AND d.id = ANY($2::text[])
            AND EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id::text = d.id
                    AND ea.entity_type = 'document'
                    AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
            )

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
                NULL::jsonb as "appearance",
                c."createdAt"::timestamptz as "created_at!",
                c."updatedAt"::timestamptz as "updated_at!",
                c."projectId" as "project_id",
                c."isPersistent" as "is_persistent",
                c.model as "model",
                NULL as "sha",
                NULL as "sub_type",
                uh."updatedAt"::timestamptz as "viewed_at",
                c."updatedAt"::timestamptz as "sort_ts!",
                NULL as "is_completed",
                c."deletedAt"::timestamptz as "deleted_at",
                NULL::uuid as "initiative_id"
            FROM "Chat" c
            LEFT JOIN "UserHistory" uh
                ON uh."itemId" = c.id
                AND uh."itemType" = 'chat'
                AND uh."userId" = $1
            WHERE c."deletedAt" IS NULL
            AND c.id = ANY($3::text[])
            AND EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id::text = c.id
                    AND ea.entity_type = 'chat'
                    AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
            )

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
                i.appearance as "appearance",
                p."createdAt"::timestamptz as "created_at!",
                p."updatedAt"::timestamptz as "updated_at!",
                p."parentId" as "project_id",
                NULL as "is_persistent",
                NULL::text as "model",
                NULL as "sha",
                NULL as "sub_type",
                uh."updatedAt"::timestamptz as "viewed_at",
                p."updatedAt"::timestamptz as "sort_ts!",
                NULL as "is_completed",
                p."deletedAt"::timestamptz as "deleted_at",
                p.initiative_id as "initiative_id"
            FROM "Project" p
            LEFT JOIN initiative i ON i.id = p.initiative_id
            LEFT JOIN "UserHistory" uh
                ON uh."itemId" = p.id
                AND uh."itemType" = 'project'
                AND uh."userId" = $1
            WHERE p."deletedAt" IS NULL
            AND p.id = ANY($4::text[])
            AND EXISTS (
                SELECT 1 FROM entity_access ea
                WHERE ea.entity_id::text = p.id
                    AND ea.entity_type = 'project'
                    AND ea.source_id = ANY(ARRAY(SELECT source_id FROM user_source_ids))
            )
        )
        SELECT * 
        FROM Combined
        "#,
        user_id.as_ref(),        // $1
        document_ids.as_slice(), // $2
        chat_ids.as_slice(),     // $3
        project_ids.as_slice(),  // $4
        completed_option_id,     // $5
        status_property_id,      // $6
    )
    .try_map(map_soup_type!())
    .fetch_all(db)
    .await?;

    Ok(items)
}
