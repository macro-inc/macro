use entity_access_db_utils::{
    AccessLevel, EntityAccessSourceType, EntityType, delete_entity_access_rows, entity_users,
    get_nested_project_entities,
    inheritance::{delete_inheritance_override, is_inheritance_disabled},
    insert_entity_access_row,
    project_grants::{inherit_project_grants, project_grant_sources, refuse_filing_in},
    walk_up_all_project_ancestors, walk_up_project_tree,
};
use entity_kind::Entity;
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::SharePermissionV2;
use permissions_types::share_permission::team_share::{
    AuthorizedTeamShareCommand, TeamShareCreation,
};
use share_permission_db_utils::team_share;
use sqlx::{PgPool, Postgres, QueryBuilder, Transaction};
use uuid::Uuid;

use super::{AdapterError, GrantTargets, map_sqlx, parse_optional_uuid, require_detail};
use project_core::models::{
    CreateInitiativeRepoArgs, InitiativeDetail, InitiativeError, InitiativeId,
    UpdateInitiativeRepoArgs,
};

const INHERITED_GRANT_CHUNK_SIZE: usize = 8_192;

pub(super) async fn create(
    pool: &PgPool,
    args: CreateInitiativeRepoArgs,
    share_permission: SharePermissionV2,
    team_share: TeamShareCreation,
) -> Result<InitiativeDetail, InitiativeError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    let id = args.id.as_uuid();

    team_share::acquire_guard(&mut tx)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    if let Some(parent_id) = args.parent_folder_id {
        ensure_live_parent_folder(&mut tx, parent_id).await?;
    }

    let share_permission_id =
        super::share::insert_share_permission(&mut tx, &share_permission).await?;

    sqlx::query!(
        r#"
        INSERT INTO initiative (
            id,
            name,
            owner_user_id,
            share_permission_id
        )
        VALUES ($1, $2, $3, $4)
        "#,
        id,
        args.name,
        args.owner_id.as_ref(),
        share_permission_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    super::members::insert_members(&mut tx, id, &args.member_ids).await?;

    let folder_id = Uuid::now_v7();
    let folder_id_str = folder_id.to_string();
    let parent_id_str = args.parent_folder_id.map(|parent| parent.to_string());

    sqlx::query!(
        r#"
        INSERT INTO "Project" (id, name, "userId", "parentId", initiative_id, "createdAt", "updatedAt")
        VALUES ($1, $2, $3, $4, $5, NOW(), NOW())
        "#,
        folder_id_str,
        args.name,
        args.owner_id.as_ref(),
        parent_id_str,
        id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    let backing_share_permission_id =
        super::share::insert_share_permission(&mut tx, &share_permission).await?;
    sqlx::query!(
        r#"
        INSERT INTO "ProjectPermission" ("projectId", "sharePermissionId")
        VALUES ($1, $2)
        "#,
        folder_id_str,
        backing_share_permission_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    sqlx::query!(
        r#"
        INSERT INTO entity (id, entity_type, owner_type, owner_id, created_at, updated_at)
        VALUES ($1, 'project', 'user'::entity_owner_type, $2, now(), now())
        ON CONFLICT (id) DO NOTHING
        "#,
        folder_id,
        args.owner_id.as_ref(),
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    insert_entity_access_row(
        &mut tx,
        &id,
        EntityType::Initiative,
        args.owner_id.as_ref(),
        EntityAccessSourceType::User,
        AccessLevel::Owner,
    )
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    insert_entity_access_row(
        &mut tx,
        &folder_id,
        EntityType::Project,
        args.owner_id.as_ref(),
        EntityAccessSourceType::User,
        AccessLevel::Owner,
    )
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    let targets = GrantTargets::with_folder(args.id, Some(folder_id));
    super::members::grant_members_edit(&mut tx, &targets, &args.member_ids).await?;

    team_share::initialize(&mut tx, &targets.initiative_entity(), team_share)
        .await
        .map_err(AdapterError::TeamShareCreate)
        .map_err(map_sqlx)?;

    if let Some(parent_id) = args.parent_folder_id {
        refuse_filing_in(
            &mut tx,
            &folder_id,
            EntityType::Project,
            parent_id_str.as_deref(),
        )
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        inherit_project_grants(&mut tx, &folder_id, EntityType::Project, &parent_id)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        inherit_project_grants(&mut tx, &id, EntityType::Initiative, &parent_id)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;

        if let Some(parent_str) = parent_id_str.as_deref() {
            sqlx::query!(
                r#"UPDATE "Project" SET "updatedAt" = NOW() WHERE id = $1"#,
                parent_str,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }
    }

    tx.commit()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    require_detail(pool, args.id).await
}

pub(super) async fn ensure_folder(
    pool: &PgPool,
    id: InitiativeId,
) -> Result<Uuid, InitiativeError> {
    if let Some(existing) = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM "Project"
        WHERE initiative_id = $1 AND "deletedAt" IS NULL
        "#,
        id.as_uuid(),
    )
    .fetch_optional(pool)
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
        && let Ok(uuid) = Uuid::parse_str(&existing)
    {
        return Ok(uuid);
    }

    let mut tx = pool
        .begin()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    team_share::acquire_guard(&mut tx)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    let (folder_id, _) = ensure_backing_folder_in_tx(&mut tx, id).await?;

    tx.commit()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    Ok(folder_id)
}

async fn ensure_backing_folder_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    id: InitiativeId,
) -> Result<(Uuid, Option<Uuid>), InitiativeError> {
    let initiative_uuid = id.as_uuid();
    let initiative = sqlx::query!(
        r#"
        SELECT id, name, owner_user_id, share_permission_id
        FROM initiative
        WHERE id = $1
        FOR UPDATE
        "#,
        initiative_uuid,
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
    .ok_or(InitiativeError::NotFound)?;

    if let Some(existing) = sqlx::query!(
        r#"
        SELECT id, "parentId" AS parent_id
        FROM "Project"
        WHERE initiative_id = $1 AND "deletedAt" IS NULL
        FOR UPDATE
        "#,
        initiative_uuid,
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
    {
        let folder_id = Uuid::parse_str(&existing.id)
            .map_err(|error| map_sqlx(AdapterError::Sqlx(sqlx::Error::Decode(Box::new(error)))))?;
        return Ok((folder_id, parse_optional_uuid(existing.parent_id)));
    }

    let folder_id = Uuid::now_v7();
    let folder_id_str = folder_id.to_string();

    sqlx::query!(
        r#"
        INSERT INTO "Project" (id, name, "userId", "parentId", initiative_id, "createdAt", "updatedAt")
        VALUES ($1, $2, $3, NULL, $4, NOW(), NOW())
        "#,
        folder_id_str,
        initiative.name,
        initiative.owner_user_id,
        initiative_uuid,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    let backing_sp_id = sqlx::query_scalar!(
        r#"
        INSERT INTO "SharePermission" (
            "linkShare",
            "linkShareAccessLevel",
            team_share_access_level,
            team_share_team_id,
            team_share_revision,
            "createdAt",
            "updatedAt"
        )
        SELECT
            "linkShare",
            "linkShareAccessLevel",
            team_share_access_level,
            team_share_team_id,
            team_share_revision,
            NOW(),
            NOW()
        FROM "SharePermission"
        WHERE id = $1
        RETURNING id
        "#,
        initiative.share_permission_id,
    )
    .fetch_one(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    sqlx::query!(
        r#"
        INSERT INTO "ProjectPermission" ("projectId", "sharePermissionId")
        VALUES ($1, $2)
        "#,
        folder_id_str,
        backing_sp_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    sqlx::query!(
        r#"
        INSERT INTO "ChannelSharePermission" (share_permission_id, channel_id, access_level)
        SELECT $1, channel_id, access_level
        FROM "ChannelSharePermission"
        WHERE share_permission_id = $2
        ON CONFLICT DO NOTHING
        "#,
        backing_sp_id,
        initiative.share_permission_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    sqlx::query!(
        r#"
        INSERT INTO entity (id, entity_type, owner_type, owner_id, created_at, updated_at)
        VALUES ($1, 'project', 'user'::entity_owner_type, $2, now(), now())
        ON CONFLICT (id) DO NOTHING
        "#,
        folder_id,
        initiative.owner_user_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    sqlx::query!(
        r#"
        INSERT INTO entity_access (
            entity_id,
            entity_type,
            source_id,
            source_type,
            access_level,
            granted_from_project_id
        )
        SELECT
            $1,
            'project',
            source_id,
            source_type,
            access_level,
            NULL
        FROM entity_access
        WHERE entity_id = $2
          AND entity_type = 'initiative'
          AND granted_from_project_id IS NULL
        ON CONFLICT DO NOTHING
        "#,
        folder_id,
        initiative_uuid,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    if is_inheritance_disabled(tx.as_mut(), &initiative_uuid, EntityType::Initiative)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?
    {
        sqlx::query!(
            r#"
            INSERT INTO entity_access_inheritance_override (entity_id, entity_type)
            VALUES ($1, 'project')
            ON CONFLICT (entity_id, entity_type) DO NOTHING
            "#,
            folder_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    }

    Ok((folder_id, None))
}

pub(super) async fn update(
    pool: &PgPool,
    args: UpdateInitiativeRepoArgs,
) -> Result<InitiativeDetail, InitiativeError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    if args.team_share.is_some() || args.parent_folder_id.is_some() {
        team_share::acquire_guard(&mut tx)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
    }

    let share_permission_id = patch_initiative_row(&mut tx, &args).await?;

    if let Some(name) = args.name.as_deref() {
        sqlx::query!(
            r#"
            UPDATE "Project"
            SET name = $2, "updatedAt" = NOW()
            WHERE initiative_id = $1 AND "deletedAt" IS NULL
            "#,
            args.id.as_uuid(),
            name,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    }

    if let Some(target_parent_opt) = args.parent_folder_id {
        let (folder_id, current_parent_id) = ensure_backing_folder_in_tx(&mut tx, args.id).await?;
        if target_parent_opt != current_parent_id {
            move_backing_folder_in_tx(&mut tx, folder_id, current_parent_id, target_parent_opt)
                .await?;
        }
    }

    let backing = sqlx::query!(
        r#"
        SELECT p.id, pp."sharePermissionId" AS "share_permission_id?"
        FROM "Project" p
        LEFT JOIN "ProjectPermission" pp ON pp."projectId" = p.id
        WHERE p.initiative_id = $1 AND p."deletedAt" IS NULL
        "#,
        args.id.as_uuid(),
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    let backing_folder_id = backing
        .as_ref()
        .and_then(|row| Uuid::parse_str(&row.id).ok());
    let backing_share_permission_id = backing.and_then(|row| row.share_permission_id);
    let targets = GrantTargets::with_folder(args.id, backing_folder_id);

    super::members::apply_member_diff(
        &mut tx,
        &targets,
        &args.member_ids_added,
        &args.member_ids_removed,
    )
    .await?;

    if let Some(update) = &args.share_permission {
        super::share::apply_share_patch(
            &mut tx,
            super::share::ShareTarget::initiative(&targets, &share_permission_id),
            update,
        )
        .await?;
        if let Some(backing_sp_id) = backing_share_permission_id.as_deref() {
            super::share::mirror_share_patch_to_backing_folder(&mut tx, backing_sp_id, update)
                .await?;
        }
    }

    if let Some(command) = &args.team_share {
        let requested = args
            .share_permission
            .as_ref()
            .and_then(|permission| permission.team_share_access_level);
        let matches_edit = |command: &AuthorizedTeamShareCommand, entity: Entity<'static>| {
            command.expected().entity == entity
                && requested == Some(command.target().map(|grant| grant.level.into()))
        };
        if !matches_edit(command, targets.initiative_entity()) {
            return Err(InitiativeError::BadRequest(
                "team-share command does not match edit".to_string(),
            ));
        }
        team_share::apply(&mut tx, command)
            .await
            .map_err(AdapterError::TeamShare)
            .map_err(map_sqlx)?;
    }

    tx.commit()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    require_detail(pool, args.id).await
}

async fn move_backing_folder_in_tx(
    tx: &mut Transaction<'_, Postgres>,
    folder_id: Uuid,
    old_parent_id: Option<Uuid>,
    new_parent_id: Option<Uuid>,
) -> Result<(), InitiativeError> {
    let folder_id_str = folder_id.to_string();
    let new_parent_str = new_parent_id.map(|id| id.to_string());

    if let Some(target_id) = new_parent_id {
        if target_id == folder_id {
            return Err(InitiativeError::BadRequest(
                "project cannot be moved into itself".to_string(),
            ));
        }
        ensure_live_parent_folder(tx, target_id).await?;
        let target_str = target_id.to_string();
        let creates_cycle = sqlx::query_scalar!(
            r#"
            WITH RECURSIVE descendants AS (
                SELECT id FROM "Project" WHERE "parentId" = $1 AND "deletedAt" IS NULL
                UNION ALL
                SELECT child.id
                FROM "Project" child
                JOIN descendants parent ON child."parentId" = parent.id
                WHERE child."deletedAt" IS NULL
            )
            SELECT EXISTS(SELECT 1 FROM descendants WHERE id = $2) AS "exists!"
            "#,
            folder_id_str,
            target_str,
        )
        .fetch_one(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
        if creates_cycle {
            return Err(InitiativeError::BadRequest(
                "project cannot be moved into its own subfolder".to_string(),
            ));
        }
    }

    sqlx::query!(
        r#"
        UPDATE "Project"
        SET "parentId" = $2, "updatedAt" = NOW()
        WHERE id = $1
        "#,
        folder_id_str,
        new_parent_str,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    refuse_filing_in(
        tx,
        &folder_id,
        EntityType::Project,
        new_parent_str.as_deref(),
    )
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    let subtree = get_nested_project_entities(tx, &folder_id)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    if let Some(old_parent) = old_parent_id {
        let old_ancestors: Vec<String> = walk_up_all_project_ancestors(tx, &old_parent)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?
            .into_iter()
            .map(|id| id.to_string())
            .collect();
        let entity_ids: Vec<Uuid> = subtree
            .iter()
            .filter_map(|item| Uuid::parse_str(&item.entity_id).ok())
            .collect();
        if !old_ancestors.is_empty() && !entity_ids.is_empty() {
            sqlx::query!(
                r#"
                DELETE FROM entity_access
                WHERE entity_id = ANY($1)
                  AND granted_from_project_id = ANY($2)
                "#,
                &entity_ids,
                &old_ancestors,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }
        let old_parent_str = old_parent.to_string();
        sqlx::query!(
            r#"UPDATE "Project" SET "updatedAt" = NOW() WHERE id = $1"#,
            old_parent_str,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    }

    if let Some(new_parent) = new_parent_id {
        let inheritance_disabled =
            is_inheritance_disabled(tx.as_mut(), &folder_id, EntityType::Project)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
        if !inheritance_disabled {
            let new_ancestors = walk_up_project_tree(tx, &new_parent)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
            let sources = project_grant_sources(tx, &new_ancestors)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
            if !sources.is_empty() {
                let rows: Vec<_> = subtree
                    .iter()
                    .filter_map(|item| {
                        Uuid::parse_str(&item.entity_id)
                            .ok()
                            .map(|id| (id, item.entity_type.as_str()))
                    })
                    .flat_map(|(entity_id, entity_type)| {
                        sources
                            .iter()
                            .map(move |source| (entity_id, entity_type, source))
                    })
                    .collect();
                for chunk in rows.chunks(INHERITED_GRANT_CHUNK_SIZE) {
                    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
                        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id) ",
                    );
                    qb.push_values(chunk, |mut b, (entity_id, entity_type, source)| {
                        b.push_bind(*entity_id)
                            .push_bind(*entity_type)
                            .push_bind(&source.source_id)
                            .push_bind(source.source_type)
                            .push_bind(super::sql_types::AccessLevel::from(source.access_level))
                            .push_bind(source.project_id.to_string());
                    });
                    qb.push(" ON CONFLICT DO NOTHING");
                    qb.build()
                        .execute(tx.as_mut())
                        .await
                        .map_err(AdapterError::Sqlx)
                        .map_err(map_sqlx)?;
                }
            }
        }
        if let Some(new_parent_str) = new_parent_str.as_deref() {
            sqlx::query!(
                r#"UPDATE "Project" SET "updatedAt" = NOW() WHERE id = $1"#,
                new_parent_str,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }
    }

    Ok(())
}

async fn ensure_live_parent_folder(
    tx: &mut Transaction<'_, Postgres>,
    parent_id: Uuid,
) -> Result<(), InitiativeError> {
    let parent_str = parent_id.to_string();
    let exists = sqlx::query_scalar!(
        r#"
        SELECT EXISTS(
            SELECT 1
            FROM "Project"
            WHERE id = $1 AND "deletedAt" IS NULL
        ) AS "exists!"
        "#,
        parent_str,
    )
    .fetch_one(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;
    if !exists {
        return Err(InitiativeError::BadRequest(
            "parent folder not found".to_string(),
        ));
    }
    Ok(())
}

pub(super) async fn delete(
    pool: &PgPool,
    id: InitiativeId,
) -> Result<Vec<MacroUserIdStr<'static>>, InitiativeError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;
    let uuid = id.as_uuid();

    team_share::acquire_guard(&mut tx)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    // Snapshot the audience before its access rows go: the purge event is the
    // initiative's only delete signal and must still reach these users.
    let audience = entity_users(tx.as_mut(), &uuid, EntityType::Initiative)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    let backing = sqlx::query!(
        r#"
        SELECT p.id, p."parentId" AS parent_id, pp."sharePermissionId" AS "share_permission_id?"
        FROM "Project" p
        LEFT JOIN "ProjectPermission" pp ON pp."projectId" = p.id
        WHERE p.initiative_id = $1
        FOR UPDATE OF p
        "#,
        uuid,
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    if let Some(backing) = backing {
        // CRITICAL: `"Project_parentId_fkey"` has `ON DELETE CASCADE`, and
        // `database_entities`/`forms`/`email_threads` have `ON DELETE SET NULL`.
        // Reparent every direct child up to the initiative's parent folder (or root)
        // BEFORE deleting the backing `"Project"` so deleting a project never
        // destroys or orphans its files and subfolders.
        sqlx::query!(
            r#"UPDATE "Project" SET "parentId" = $2, "updatedAt" = NOW() WHERE "parentId" = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(
            r#"UPDATE "Document" SET "projectId" = $2, "updatedAt" = NOW() WHERE "projectId" = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(
            r#"UPDATE "Chat" SET "projectId" = $2, "updatedAt" = NOW() WHERE "projectId" = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(
            r#"UPDATE database_entities SET project_id = $2, updated_at = NOW() WHERE project_id = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(
            r#"UPDATE forms SET project_id = $2, updated_at = NOW() WHERE project_id = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(
            r#"UPDATE email_threads SET project_id = $2, updated_at = NOW() WHERE project_id = $1"#,
            backing.id,
            backing.parent_id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        // Drop grants that came specifically from the deleted project's backing folder;
        // ancestor grants from `backing.parent_id` and above remain valid on the reparented items.
        sqlx::query!(
            r#"DELETE FROM entity_access WHERE granted_from_project_id = $1"#,
            backing.id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        sqlx::query!(r#"DELETE FROM "Pin" WHERE "pinnedItemId" = $1"#, backing.id,)
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;

        sqlx::query!(
            r#"DELETE FROM "UserHistory" WHERE "itemId" = $1"#,
            backing.id,
        )
        .execute(tx.as_mut())
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

        if let Ok(backing_uuid) = Uuid::parse_str(&backing.id) {
            delete_entity_access_rows(&mut tx, &backing_uuid, EntityType::Project)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
            delete_inheritance_override(&mut tx, &backing_uuid, EntityType::Project)
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
            sqlx::query!(r#"DELETE FROM entity WHERE id = $1"#, backing_uuid)
                .execute(tx.as_mut())
                .await
                .map_err(AdapterError::Sqlx)
                .map_err(map_sqlx)?;
        }

        sqlx::query!(r#"DELETE FROM "Project" WHERE id = $1"#, backing.id)
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;

        if let Some(backing_sp_id) = backing.share_permission_id {
            sqlx::query!(
                r#"DELETE FROM "SharePermission" WHERE id = $1"#,
                backing_sp_id,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }

        if let Some(parent_id) = backing.parent_id {
            sqlx::query!(
                r#"UPDATE "Project" SET "updatedAt" = NOW() WHERE id = $1"#,
                parent_id,
            )
            .execute(tx.as_mut())
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?;
        }
    }

    delete_entity_access_rows(&mut tx, &uuid, EntityType::Initiative)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    delete_inheritance_override(&mut tx, &uuid, EntityType::Initiative)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    let deleted = sqlx::query!(
        r#"
        DELETE FROM initiative
        WHERE id = $1
        RETURNING share_permission_id
        "#,
        uuid,
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
    .ok_or(InitiativeError::NotFound)?;

    sqlx::query!(
        r#"
        DELETE FROM "SharePermission"
        WHERE id = $1
        "#,
        deleted.share_permission_id,
    )
    .execute(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?;

    tx.commit()
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?;

    Ok(audience)
}

/// Returns the initiative's share permission id.
async fn patch_initiative_row(
    tx: &mut Transaction<'_, Postgres>,
    args: &UpdateInitiativeRepoArgs,
) -> Result<String, InitiativeError> {
    let row = sqlx::query!(
        r#"
        UPDATE initiative
        SET
            name = CASE WHEN $2 THEN $3 ELSE name END,
            updated_at = now()
        WHERE id = $1
        RETURNING share_permission_id
        "#,
        args.id.as_uuid(),
        args.name.is_some(),
        args.name.as_deref(),
    )
    .fetch_optional(tx.as_mut())
    .await
    .map_err(AdapterError::Sqlx)
    .map_err(map_sqlx)?
    .ok_or(InitiativeError::NotFound)?;
    Ok(row.share_permission_id)
}
