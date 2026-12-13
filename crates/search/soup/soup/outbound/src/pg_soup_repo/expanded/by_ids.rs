use crate::{map_soup_projection_hydration, pg_soup_repo::type_err};
use document_sub_type::DocumentSubType;
use entity_kind::{Entity, EntityType};
use macro_user_id::user_id::MacroUserIdStr;
use soup_core::models::SoupProjectionHydration;
#[cfg(test)]
use soup_types::item::SoupItem;
use sqlx::PgPool;
use std::str::FromStr;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

/// Returns objects that a user has EXPLICIT and IMPLICIT access to by their IDs, excluding project items.
///
/// This function returns all requested items the user can access, including those with inherited
/// permissions through project hierarchy. If a user has access to a project that contains
/// the requested items, those items WILL be included in the results even if the user doesn't
/// have explicit permissions on them. Project items themselves are excluded from results -
/// only documents and chats are returned. Result order is unspecified.
#[tracing::instrument(err, skip(db, entities))]
async fn expanded_soup_by_ids_hydrated<'a>(
    db: &PgPool,
    user_id: MacroUserIdStr<'_>,
    entities: impl IntoIterator<Item = &'a Entity<'a>>,
) -> Result<Vec<SoupProjectionHydration>, sqlx::Error> {
    let mut document_ids = Vec::new();
    let mut chat_ids = Vec::new();

    entities.into_iter().for_each(|e| match e.entity_type {
        EntityType::Chat => chat_ids.push(e.entity_id.to_string()),
        EntityType::Document => document_ids.push(e.entity_id.to_string()),
        EntityType::Project => {} // Projects are excluded from expanded soup
        _ => {}
    });

    if document_ids.is_empty() && chat_ids.is_empty() {
        return Ok(Vec::new());
    }

    let status_property_id = SystemPropertyKey::STATUS_UUID;
    let assignees_property_id = SystemPropertyKey::ASSIGNEES_UUID;

    let items: Vec<SoupProjectionHydration> = sqlx::query!(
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
                EXISTS (
                    SELECT 1
                    FROM document_email de
                    WHERE de.document_id = d.id
                ) as "is_email_attachment!",
                (
                    dt.sub_type IS DISTINCT FROM 'task'
                    OR EXISTS (
                        SELECT 1
                        FROM entity_properties ep_assignees
                        WHERE ep_assignees.entity_id = d.id
                            AND ep_assignees.entity_type = 'TASK'
                            AND ep_assignees.property_definition_id = $5
                            AND ep_assignees.values->'value' @> jsonb_build_array(
                                jsonb_build_object('entity_id', $1)
                            )
                    )
                ) as "is_important!",
                ARRAY(
                    SELECT status_option_id::uuid
                    FROM jsonb_array_elements_text(
                        CASE
                            WHEN jsonb_typeof(ep_status.values->'value') = 'array'
                            THEN ep_status.values->'value'
                            ELSE '[]'::jsonb
                        END
                    ) AS status_option_id
                ) || ARRAY_REMOVE(ARRAY[ep_status.status_source_option_id], NULL) || ARRAY(
                -- Until its catalog's repoint, a built-in reads as the catalog's copy:
                -- one probe of the per-owner source index (LIMIT 1 keeps it a probe).
                SELECT copy.id
                FROM task_catalog_bindings binding
                CROSS JOIN LATERAL (
                    SELECT own.id FROM property_options own
                    WHERE own.source_option_id = (ep_status.values->'value'->>0)::uuid
                        AND COALESCE(own.owner_user_id, '') = CASE WHEN binding.scope_kind = 'personal'
                            THEN COALESCE(binding.user_id, '') ELSE '' END
                        AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            = CASE WHEN binding.scope_kind = 'team'
                            THEN COALESCE(binding.team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                            ELSE '00000000-0000-0000-0000-000000000000'::uuid END
                    LIMIT 1
                ) copy
                WHERE binding.document_id = d.id
                    AND ep_status.status_source_option_id IS NULL
            ) as "status_option_ids!: Vec<Uuid>",
                uh."updatedAt"::timestamptz as "viewed_at",
                CASE
                    WHEN dt.sub_type = 'task'
                        AND ep_status.status_option_group = 'completed'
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
                AND ep_status.property_definition_id = $4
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
                false as "is_email_attachment!",
                true as "is_important!",
                ARRAY[]::uuid[] as "status_option_ids!: Vec<Uuid>",
                uh."updatedAt"::timestamptz as "viewed_at",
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
        )
        SELECT * 
        FROM Combined
        "#,
        user_id.as_ref(),        // $1
        document_ids.as_slice(), // $2
        chat_ids.as_slice(),     // $3
        status_property_id,      // $4
        assignees_property_id,   // $5
    )
    .try_map(map_soup_projection_hydration!())
    .fetch_all(db)
    .await?;

    Ok(items)
}

/// Returns expanded authorized items by ID with optional document server facts.
#[tracing::instrument(err, skip(db, entities))]
pub async fn expanded_soup_by_ids_with_projection<'a>(
    db: &PgPool,
    user_id: MacroUserIdStr<'_>,
    entities: impl IntoIterator<Item = &'a Entity<'a>>,
) -> Result<Vec<SoupProjectionHydration>, sqlx::Error> {
    expanded_soup_by_ids_hydrated(db, user_id, entities).await
}

/// Returns expanded authorized items by ID without projection metadata.
#[cfg(test)]
#[tracing::instrument(err, skip(db, entities))]
pub async fn expanded_soup_by_ids<'a>(
    db: &PgPool,
    user_id: MacroUserIdStr<'_>,
    entities: impl IntoIterator<Item = &'a Entity<'a>>,
) -> Result<Vec<SoupItem<()>>, sqlx::Error> {
    Ok(expanded_soup_by_ids_hydrated(db, user_id, entities)
        .await?
        .into_iter()
        .map(|hydration| hydration.item)
        .collect())
}
