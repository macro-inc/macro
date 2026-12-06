use entity_access_db_utils::{
    AccessLevel, EntityAccessSourceType, delete_user_entity_access_rows,
    get_nested_project_entities, inheritance::backing_project_id_for_initiative,
    upsert_user_entity_access_bulk,
};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{PgPool, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::{AdapterError, GrantTargets, map_sqlx};
use project_core::models::{InitiativeError, InitiativeId};

pub(super) async fn grant_assignees(
    pool: &PgPool,
    id: InitiativeId,
    user_ids: &[MacroUserIdStr<'static>],
) -> Result<(), InitiativeError> {
    if user_ids.is_empty() {
        return Ok(());
    }
    let mut tx = pool
        .begin()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    let row = sqlx::query!(
        "SELECT owner_user_id FROM initiative WHERE id = $1 FOR UPDATE",
        id.as_uuid(),
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
    .ok_or(InitiativeError::NotFound)?;
    let collaborators = user_ids
        .iter()
        .filter(|user_id| user_id.as_ref() != row.owner_user_id)
        .cloned()
        .collect::<Vec<_>>();
    let backing_folder = backing_project_id_for_initiative(tx.as_mut(), &id.as_uuid())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    // Assignment grants remain after the property is cleared, just like task sharing.
    // Record those grants as collaborators so the owner can explicitly revoke them.
    apply_member_diff(
        &mut tx,
        &GrantTargets::with_folder(id, backing_folder),
        &collaborators,
        &[],
    )
    .await?;
    tx.commit()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    Ok(())
}

pub(super) async fn insert_members(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    member_ids: &[MacroUserIdStr<'static>],
) -> Result<(), InitiativeError> {
    if member_ids.is_empty() {
        return Ok(());
    }
    let member_ids: Vec<String> = member_ids.iter().map(|id| id.to_string()).collect();
    sqlx::query!(
        r#"
        INSERT INTO initiative_member (initiative_id, user_id)
        SELECT $1, UNNEST($2::text[])
        "#,
        id,
        &member_ids,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;
    Ok(())
}

pub(super) async fn grant_members_edit(
    tx: &mut Transaction<'_, Postgres>,
    targets: &GrantTargets,
    member_ids: &[MacroUserIdStr<'static>],
) -> Result<(), InitiativeError> {
    if member_ids.is_empty() {
        return Ok(());
    }
    for (entity_id, entity_type) in targets.each() {
        upsert_user_entity_access_bulk(
            tx.as_mut(),
            member_ids,
            &entity_id,
            entity_type,
            AccessLevel::Edit,
        )
        .await
        .map_err(|error| InitiativeError::Internal(rootcause::report!("{error}")))?;
    }
    if let Some(folder_id) = targets.backing_folder_id() {
        propagate_member_edit_grants(tx, targets.initiative_id(), folder_id, member_ids).await?;
    }
    Ok(())
}

const PROPAGATED_GRANT_CHUNK_SIZE: usize = 8_192;

async fn propagate_member_edit_grants(
    tx: &mut Transaction<'_, Postgres>,
    initiative_id: Uuid,
    folder_id: Uuid,
    member_ids: &[MacroUserIdStr<'static>],
) -> Result<(), InitiativeError> {
    let nested = get_nested_project_entities(tx, &folder_id)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    let folder_id_str = folder_id.to_string();
    let initiative_id_str = initiative_id.to_string();
    let child_entities: Vec<(Uuid, String)> = nested
        .into_iter()
        .filter(|item| item.entity_id != folder_id_str && item.entity_id != initiative_id_str)
        .filter_map(|item| {
            let uuid = Uuid::parse_str(&item.entity_id).ok()?;
            Some((uuid, item.entity_type))
        })
        .collect();
    if child_entities.is_empty() {
        return Ok(());
    }

    let rows: Vec<_> = child_entities
        .iter()
        .flat_map(|(entity_id, entity_type)| {
            member_ids
                .iter()
                .map(move |member_id| (*entity_id, entity_type.as_str(), member_id.as_ref()))
        })
        .collect();

    for chunk in rows.chunks(PROPAGATED_GRANT_CHUNK_SIZE) {
        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id) ",
        );
        qb.push_values(chunk, |mut b, (entity_id, entity_type, member_id)| {
            b.push_bind(*entity_id)
                .push_bind(*entity_type)
                .push_bind(*member_id)
                .push_bind(EntityAccessSourceType::User)
                .push_bind(super::sql_types::AccessLevel::Edit)
                .push_bind(&folder_id_str);
        });
        qb.push(
            " ON CONFLICT (entity_id, entity_type, source_id, source_type, granted_from_project_id) \
             WHERE granted_from_project_id IS NOT NULL \
             DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = NOW()",
        );
        qb.build()
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
    }

    Ok(())
}

pub(super) async fn apply_member_diff(
    tx: &mut Transaction<'_, Postgres>,
    targets: &GrantTargets,
    added: &[MacroUserIdStr<'static>],
    removed: &[MacroUserIdStr<'static>],
) -> Result<(), InitiativeError> {
    let initiative_id = targets.initiative_id();
    if !removed.is_empty() {
        let removed_ids: Vec<String> = removed.iter().map(|id| id.to_string()).collect();
        sqlx::query!(
            r#"
            DELETE FROM initiative_member
            WHERE initiative_id = $1 AND user_id = ANY($2)
            "#,
            initiative_id,
            &removed_ids,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
        for (entity_id, entity_type) in targets.each() {
            delete_user_entity_access_rows(tx, &entity_id, entity_type, removed)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
        }
        if let Some(folder_id) = targets.backing_folder_id() {
            let folder_id_str = folder_id.to_string();
            sqlx::query!(
                r#"
                DELETE FROM entity_access
                WHERE granted_from_project_id = $1
                  AND source_type = 'user'
                  AND source_id = ANY($2)
                "#,
                folder_id_str,
                &removed_ids,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }
    }

    if !added.is_empty() {
        let added_ids: Vec<String> = added.iter().map(|id| id.to_string()).collect();
        sqlx::query!(
            r#"
            INSERT INTO initiative_member (initiative_id, user_id)
            SELECT $1, UNNEST($2::text[])
            ON CONFLICT DO NOTHING
            "#,
            initiative_id,
            &added_ids,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
        grant_members_edit(tx, targets, added).await?;
    }

    Ok(())
}
