use chrono::{DateTime, Utc};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::domain::models::{DetachedInitiativeFolder, PurgedProjectTree, SoftDeleteResult};

pub(super) async fn purge_deleted_project_tree(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &str,
) -> Result<PurgedProjectTree, sqlx::Error> {
    let project_ids = sqlx::query_scalar!(
        r#"
        WITH RECURSIVE project_hierarchy AS (
            SELECT id
            FROM "Project"
            WHERE id = $1 AND "deletedAt" IS NOT NULL
            UNION ALL
            SELECT child.id
            FROM "Project" child
            JOIN project_hierarchy parent ON child."parentId" = parent.id
            WHERE child."deletedAt" IS NOT NULL
        )
        SELECT id AS "id!" FROM project_hierarchy
        "#,
        project_id,
    )
    .fetch_all(transaction.as_mut())
    .await?;

    let documents = sqlx::query!(
        r#"
        SELECT id, owner
        FROM "Document"
        WHERE "projectId" = ANY($1) AND "deletedAt" IS NOT NULL
        "#,
        &project_ids,
    )
    .map(|row| (row.id, row.owner))
    .fetch_all(transaction.as_mut())
    .await?;
    let document_ids = documents
        .iter()
        .map(|(id, _)| id.clone())
        .collect::<Vec<_>>();
    let chat_ids = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM "Chat"
        WHERE "projectId" = ANY($1) AND "deletedAt" IS NOT NULL
        "#,
        &project_ids,
    )
    .fetch_all(transaction.as_mut())
    .await?;
    let bom_shas = sqlx::query!(
        r#"
        SELECT part.sha, COUNT(*) AS "count!"
        FROM "BomPart" part
        JOIN "DocumentBom" bom ON bom.id = part."documentBomId"
        WHERE bom."documentId" = ANY($1)
        GROUP BY part.sha
        ORDER BY part.sha
        "#,
        &document_ids,
    )
    .map(|row| (row.sha, row.count))
    .fetch_all(transaction.as_mut())
    .await?;

    delete_items(transaction, &project_ids, &document_ids, &chat_ids).await?;

    Ok(PurgedProjectTree {
        project_ids,
        chat_ids,
        documents,
        bom_shas,
    })
}

pub(super) async fn delete_uploaded_tree(
    transaction: &mut Transaction<'_, Postgres>,
    project_ids: &[String],
    document_ids: &[String],
) -> Result<(), sqlx::Error> {
    delete_items(transaction, project_ids, document_ids, &[]).await
}

async fn delete_items(
    transaction: &mut Transaction<'_, Postgres>,
    project_ids: &[String],
    document_ids: &[String],
    chat_ids: &[String],
) -> Result<(), sqlx::Error> {
    let all_ids = project_ids
        .iter()
        .chain(document_ids)
        .chain(chat_ids)
        .cloned()
        .collect::<Vec<_>>();

    sqlx::query!(
        r#"DELETE FROM "Pin" WHERE "pinnedItemId" = ANY($1)"#,
        &all_ids
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"DELETE FROM "UserHistory" WHERE "itemId" = ANY($1)"#,
        &all_ids
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"
        DELETE FROM "SharePermission"
        WHERE id IN (
            SELECT "sharePermissionId" FROM "ProjectPermission" WHERE "projectId" = ANY($1)
            UNION
            SELECT "sharePermissionId" FROM "DocumentPermission" WHERE "documentId" = ANY($2)
            UNION
            SELECT "sharePermissionId" FROM "ChatPermission" WHERE "chatId" = ANY($3)
        )
        "#,
        project_ids,
        document_ids,
        chat_ids,
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"
        DELETE FROM entity_access
        WHERE entity_id::text = ANY($1)
           OR "granted_from_project_id" = ANY($2)
        "#,
        &all_ids,
        project_ids,
    )
    .execute(transaction.as_mut())
    .await?;
    delete_registered_entities(transaction, &all_ids).await?;
    sqlx::query!(r#"DELETE FROM "Document" WHERE id = ANY($1)"#, document_ids)
        .execute(transaction.as_mut())
        .await?;
    sqlx::query!(r#"DELETE FROM "Chat" WHERE id = ANY($1)"#, chat_ids)
        .execute(transaction.as_mut())
        .await?;
    sqlx::query!(r#"DELETE FROM "Project" WHERE id = ANY($1)"#, project_ids)
        .execute(transaction.as_mut())
        .await?;
    Ok(())
}

pub(super) async fn soft_delete_project(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &str,
) -> Result<SoftDeleteResult, sqlx::Error> {
    let project_ids = sqlx::query_scalar!(
        r#"
        WITH RECURSIVE project_hierarchy AS (
            SELECT id FROM "Project"
            WHERE id = $1 AND "deletedAt" IS NULL AND initiative_id IS NULL
            UNION ALL
            SELECT child.id
            FROM "Project" child
            JOIN project_hierarchy parent ON child."parentId" = parent.id
            WHERE child."deletedAt" IS NULL AND child.initiative_id IS NULL
        )
        SELECT id AS "id!" FROM project_hierarchy
        "#,
        project_id,
    )
    .fetch_all(transaction.as_mut())
    .await?;

    // Detach any project (initiative) backing folders nested inside the trashed
    // subtree up to the Drive root rather than soft-deleting the project with
    // the folder. Mirrors FiledItemsUnfiler for databases and forms.
    let detached_initiative_folders = sqlx::query!(
        r#"
        SELECT
            id,
            "parentId" AS "previous_parent_id!",
            initiative_id AS "initiative_id!"
        FROM "Project"
        WHERE "parentId" = ANY($1)
          AND "deletedAt" IS NULL
          AND initiative_id IS NOT NULL
        FOR UPDATE
        "#,
        &project_ids,
    )
    .fetch_all(transaction.as_mut())
    .await?
    .into_iter()
    .map(|row| DetachedInitiativeFolder {
        folder_id: row.id,
        previous_parent_id: row.previous_parent_id,
        initiative_id: row.initiative_id,
    })
    .collect::<Vec<_>>();

    if !detached_initiative_folders.is_empty() {
        let detached_ids: Vec<String> = detached_initiative_folders
            .iter()
            .map(|d| d.folder_id.clone())
            .collect();
        sqlx::query!(
            r#"
            UPDATE "Project"
            SET "parentId" = NULL, "updatedAt" = NOW()
            WHERE id = ANY($1)
            "#,
            &detached_ids,
        )
        .execute(transaction.as_mut())
        .await?;
    }

    let document_ids = sqlx::query_scalar!(
        r#"SELECT id FROM "Document" WHERE "projectId" = ANY($1)"#,
        &project_ids,
    )
    .fetch_all(transaction.as_mut())
    .await?;
    let chat_ids = sqlx::query_scalar!(
        r#"SELECT id FROM "Chat" WHERE "projectId" = ANY($1)"#,
        &project_ids,
    )
    .fetch_all(transaction.as_mut())
    .await?;

    let all_ids = project_ids
        .iter()
        .chain(&document_ids)
        .chain(&chat_ids)
        .cloned()
        .collect::<Vec<_>>();
    sqlx::query!(
        r#"DELETE FROM "Pin" WHERE "pinnedItemId" = ANY($1)"#,
        &all_ids
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"DELETE FROM "UserHistory" WHERE "itemId" = ANY($1)"#,
        &all_ids,
    )
    .execute(transaction.as_mut())
    .await?;

    let deleted_at = Utc::now();
    sqlx::query!(
        r#"UPDATE "Document" SET "deletedAt" = $2 WHERE id = ANY($1)"#,
        &document_ids,
        deleted_at.naive_utc(),
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"UPDATE "Chat" SET "deletedAt" = $2 WHERE id = ANY($1)"#,
        &chat_ids,
        deleted_at.naive_utc(),
    )
    .execute(transaction.as_mut())
    .await?;
    sqlx::query!(
        r#"UPDATE "Project" SET "deletedAt" = $2 WHERE id = ANY($1)"#,
        &project_ids,
        deleted_at.naive_utc(),
    )
    .execute(transaction.as_mut())
    .await?;
    mark_registered_entities_deleted(transaction, &all_ids, deleted_at).await?;

    Ok(SoftDeleteResult {
        project_ids,
        document_ids,
        chat_ids,
        detached_initiative_folders,
    })
}

fn parse_entity_id(id: &str) -> Result<Uuid, sqlx::Error> {
    id.parse()
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

fn registry_protocol_error(error: impl ToString) -> sqlx::Error {
    sqlx::Error::Protocol(error.to_string())
}

pub(super) fn parse_entity_ids(ids: &[String]) -> Result<Vec<Uuid>, sqlx::Error> {
    ids.iter().map(|id| parse_entity_id(id)).collect()
}

async fn mark_registered_entities_deleted(
    transaction: &mut Transaction<'_, Postgres>,
    ids: &[String],
    deleted_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    entity_registry_db_utils::mark_deleted_many(transaction, &parse_entity_ids(ids)?, deleted_at)
        .await
        .map_err(registry_protocol_error)?;
    Ok(())
}

async fn delete_registered_entities(
    transaction: &mut Transaction<'_, Postgres>,
    ids: &[String],
) -> Result<(), sqlx::Error> {
    entity_registry_db_utils::delete_entities(transaction, &parse_entity_ids(ids)?)
        .await
        .map_err(registry_protocol_error)?;
    Ok(())
}
