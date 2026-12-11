//! PostgreSQL implementation of the [`ProjectRepo`] port.

mod content;
mod create;
mod delete;
mod edit;
mod revert_delete;
mod share;
mod sql_types;
mod team_share;
mod tree;
mod upload_folder;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use self::sql_types::LinkShare;
use entity_registry_core::BotFacts;
use entity_registry_db_utils::{NewEntityRecord, OwnedEntityRegistrar, RegisteredEntityType};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use permissions_types::share_permission::TeamLinkShareDefault;
use shared_types::project::{
    BasicProject, Project, ProjectPreviewData, ProjectPreviewV2, ProjectWithUploadRequest,
    WithProjectId,
};
use sqlx::{PgPool, Postgres, Transaction};

use folder_core::models::{
    CreateProjectArgs, EditProjectArgs, MAX_FOLDER_DEPTH, MarkedUploadedTree, ProjectError,
    ProjectTree, PurgedProjectTree, RevertDeleteResult, SoftDeleteResult, UploadFolderRepoArgs,
};
use folder_core::ports::ProjectRepo;

/// PostgreSQL-backed project repository.
#[derive(Clone)]
pub struct PgProjectRepo<B> {
    pool: PgPool,
    registrar: OwnedEntityRegistrar<B>,
}

impl<B: BotFacts> PgProjectRepo<B> {
    /// Create a repository backed by `pool` that registers the owners of
    /// created projects and uploaded folder trees through `registrar`.
    pub fn new(pool: PgPool, registrar: OwnedEntityRegistrar<B>) -> Self {
        Self { pool, registrar }
    }
}

/// The constraint `project_check_nesting` names when a write would put a
/// folder deeper than [`MAX_FOLDER_DEPTH`].
const NESTING_DEPTH_CONSTRAINT: &str = "project_nesting_depth";
/// The constraint `project_check_nesting` names when a move would put a
/// folder inside its own subtree.
const PARENT_CYCLE_CONSTRAINT: &str = "project_parent_cycle";

/// Map an error from a transaction writing `"parentId"`, telling the nesting
/// refusals apart from failures.
fn map_tree_write_error(error: sqlx::Error) -> ProjectError {
    match error.as_database_error().and_then(|db| db.constraint()) {
        Some(NESTING_DEPTH_CONSTRAINT) => ProjectError::NestingTooDeep {
            max: MAX_FOLDER_DEPTH,
        },
        Some(PARENT_CYCLE_CONSTRAINT) => ProjectError::RecursiveNesting,
        _ => ProjectError::Internal(error.into()),
    }
}

fn decode_owner(value: &str) -> Result<Owner, sqlx::Error> {
    Owner::from_principal_str(value).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

async fn register_owned<B: BotFacts>(
    transaction: &mut Transaction<'_, Postgres>,
    registrar: &OwnedEntityRegistrar<B>,
    id: &str,
    entity_type: RegisteredEntityType,
    owner: Owner,
) -> Result<(), sqlx::Error> {
    let id = id
        .parse()
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    registrar
        .register_owned_entity(transaction, NewEntityRecord::new(id, entity_type, owner))
        .await
        .map_err(|error| sqlx::Error::Protocol(error.to_string()))?;
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "maps all columns of a Project row"
)]
fn map_project(
    id: String,
    name: String,
    user_id: String,
    parent_id: Option<String>,
    created_at: Option<chrono::DateTime<chrono::Utc>>,
    updated_at: Option<chrono::DateTime<chrono::Utc>>,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
    initiative_id: Option<uuid::Uuid>,
) -> Result<Project, sqlx::Error> {
    Ok(Project {
        id,
        name,
        user_id: decode_owner(&user_id)?,
        parent_id,
        created_at,
        updated_at,
        deleted_at,
        initiative_id,
    })
}

impl<B: BotFacts + 'static> ProjectRepo for PgProjectRepo<B> {
    type Err = sqlx::Error;

    #[tracing::instrument(err, skip(self))]
    async fn get_team_default_link_share(
        &self,
        owner: &Owner,
    ) -> Result<Option<TeamLinkShareDefault>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT t.default_link_share AS "default_link_share?: LinkShare"
            FROM owner_team($1) ot
            JOIN team t ON t.id = ot.team_id
            LIMIT 1
            "#,
            owner.principal_id(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|row| TeamLinkShareDefault(row.default_link_share.map(Into::into))))
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_basic_project(&self, project_id: &str) -> Result<Option<BasicProject>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT
                p.id,
                p."userId" AS "user_id",
                p.name,
                p."parentId" AS "parent_id",
                p."deletedAt"::timestamptz AS "deleted_at",
                p.initiative_id
            FROM "Project" p
            WHERE p.id = $1
            "#,
            project_id,
        )
        .try_map(|row| {
            Ok(BasicProject {
                id: row.id,
                user_id: decode_owner(&row.user_id)?,
                parent_id: row.parent_id,
                name: row.name,
                deleted_at: row.deleted_at,
                initiative_id: row.initiative_id,
            })
        })
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_project_by_id(&self, project_id: &str) -> Result<Option<Project>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT
                p.id,
                p.name,
                p."userId" AS "user_id",
                p."parentId" AS "parent_id",
                p."createdAt"::timestamptz AS "created_at",
                p."updatedAt"::timestamptz AS "updated_at",
                p."deletedAt"::timestamptz AS "deleted_at",
                p.initiative_id
            FROM "Project" p
            WHERE p.id = $1 AND p."deletedAt" IS NULL
            "#,
            project_id,
        )
        .try_map(|row| {
            map_project(
                row.id,
                row.name,
                row.user_id,
                row.parent_id,
                row.created_at,
                row.updated_at,
                row.deleted_at,
                row.initiative_id,
            )
        })
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_projects_for_user(&self, user_id: &str) -> Result<Vec<Project>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT
                p.id,
                p.name,
                p."userId" AS "user_id",
                p."parentId" AS "parent_id",
                p."createdAt"::timestamptz AS "created_at",
                p."updatedAt"::timestamptz AS "updated_at",
                p."deletedAt"::timestamptz AS "deleted_at",
                p.initiative_id
            FROM "UserHistory" history
            INNER JOIN "Project" p
                ON history."itemId" = p.id AND history."itemType" = 'project'
            WHERE history."userId" = $1
                AND p."deletedAt" IS NULL
                AND p."uploadPending" = false
            ORDER BY p."updatedAt" DESC
            "#,
            user_id,
        )
        .try_map(|row| {
            map_project(
                row.id,
                row.name,
                row.user_id,
                row.parent_id,
                row.created_at,
                row.updated_at,
                row.deleted_at,
                row.initiative_id,
            )
        })
        .fetch_all(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_accessible_projects_for_user(
        &self,
        user_id: &str,
    ) -> Result<Vec<Project>, Self::Err> {
        sqlx::query!(
            r#"
            WITH user_source_ids AS (
                SELECT cp.channel_id::text AS source_id
                FROM comms_channel_participants cp
                WHERE cp.user_id = $1 AND cp.left_at IS NULL
                UNION ALL
                SELECT t.team_id::text
                FROM team_user t
                WHERE t.user_id = $1
                UNION ALL
                SELECT $1
            )
            SELECT
                p.id,
                p.name,
                p."userId" AS "user_id",
                p."parentId" AS "parent_id",
                p."createdAt"::timestamptz AS "created_at",
                p."updatedAt"::timestamptz AS "updated_at",
                p."deletedAt"::timestamptz AS "deleted_at",
                p.initiative_id
            FROM "Project" p
            WHERE p."deletedAt" IS NULL
                AND p.id IN (
                    SELECT ea.entity_id::text
                    FROM entity_access ea
                    JOIN user_source_ids us ON us.source_id = ea.source_id
                    WHERE ea.entity_type = 'project'
                )
            ORDER BY p."updatedAt" DESC
            "#,
            user_id,
        )
        .try_map(|row| {
            map_project(
                row.id,
                row.name,
                row.user_id,
                row.parent_id,
                row.created_at,
                row.updated_at,
                row.deleted_at,
                row.initiative_id,
            )
        })
        .fetch_all(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_pending_root_projects(
        &self,
        user_id: &str,
    ) -> Result<Vec<ProjectWithUploadRequest>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT
                p.id,
                p.name,
                p."userId" AS "user_id",
                p."parentId" AS "parent_id",
                p."createdAt"::timestamptz AS "created_at",
                p."updatedAt"::timestamptz AS "updated_at",
                p."uploadRequestId" AS "upload_request_id",
                p.initiative_id
            FROM "Project" p
            WHERE p."userId" = $1
                AND p."deletedAt" IS NULL
                AND p."uploadPending" = true
                AND p."parentId" IS NULL
            ORDER BY p."updatedAt" DESC
            "#,
            user_id,
        )
        .try_map(|row| {
            Ok(ProjectWithUploadRequest {
                project: map_project(
                    row.id,
                    row.name,
                    row.user_id,
                    row.parent_id,
                    row.created_at,
                    row.updated_at,
                    None,
                    row.initiative_id,
                )?,
                upload_request_id: row.upload_request_id,
            })
        })
        .fetch_all(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_project_children(
        &self,
        project_id: &str,
    ) -> Result<Vec<shared_types::item::Item>, Self::Err> {
        content::get_project_children(&self.pool, project_id).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_project_tree(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<ProjectTree, Self::Err> {
        tree::get_project_tree(&self.pool, project_id, limit).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_project_share_permission(
        &self,
        project_id: &str,
    ) -> Result<permissions_types::share_permission::SharePermissionV2, Self::Err> {
        share::get_project_share_permission(&self.pool, project_id).await
    }

    #[tracing::instrument(skip_all, fields(folder_id = %project_id), err)]
    async fn folder_has_explicit_grant(
        &self,
        project_id: uuid::Uuid,
        owner: &Owner,
    ) -> Result<bool, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let ancestors =
            entity_access_db_utils::walk_up_project_tree(&mut transaction, &project_id).await?;
        let grants = entity_access_db_utils::project_grants::project_grant_sources(
            &mut transaction,
            &ancestors,
        )
        .await?;
        Ok(grants
            .iter()
            .any(|grant| match (owner.as_user(), grant.source_type) {
                (Some(user), entity_access_db_utils::EntityAccessSourceType::User) => {
                    grant.source_id != user.as_ref()
                }
                _ => true,
            }))
    }

    #[tracing::instrument(skip_all, fields(folder_id = %project_id), err)]
    async fn folder_reached_by_link(&self, project_id: uuid::Uuid) -> Result<bool, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let ancestors =
            entity_access_db_utils::walk_up_project_tree(&mut transaction, &project_id).await?;
        entity_access_db_utils::project_grants::link_shared(&mut transaction, &ancestors).await
    }

    #[tracing::instrument(skip_all, fields(folder_id = %project_id), err)]
    async fn folder_has_team_edit_grant(
        &self,
        project_id: uuid::Uuid,
        team_id: uuid::Uuid,
    ) -> Result<bool, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let level = entity_access_db_utils::team_share::direct_level(
            transaction.as_mut(),
            &project_id,
            entity_kind::EntityType::Project,
            team_id,
        )
        .await?;
        Ok(level == Some(permissions_types::share_permission::access_level::AccessLevel::Edit))
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_share_facts(
        &self,
        project_id: &str,
    ) -> Result<permissions_types::share_permission::team_share::TeamShareFacts, ProjectError> {
        team_share::get_team_share_facts(&self.pool, project_id).await
    }

    #[tracing::instrument(err, skip(self, project_ids, viewer_id), fields(project_count = project_ids.len()))]
    async fn batch_get_project_preview(
        &self,
        project_ids: &[String],
        viewer_id: Option<MacroUserIdStr<'static>>,
    ) -> Result<Vec<ProjectPreviewV2>, Self::Err> {
        let found = sqlx::query!(
            r#"
            WITH RECURSIVE project_path AS (
                SELECT
                    p.id,
                    p.name,
                    p."userId",
                    p."parentId",
                    p."updatedAt",
                    ARRAY[p.name] AS path
                FROM "Project" p
                WHERE p.id = ANY($1)
                    AND (p."deletedAt" IS NULL OR p."userId" = $2)

                UNION ALL

                SELECT
                    child.id,
                    child.name,
                    child."userId",
                    parent."parentId",
                    child."updatedAt",
                    ARRAY[parent.name] || child.path AS path
                FROM project_path child
                JOIN "Project" parent ON child."parentId" = parent.id
            )
            SELECT DISTINCT ON (id)
                id AS "id!",
                name AS "name!",
                "userId" AS "owner!",
                path AS "path!",
                "updatedAt"::timestamptz AS "updated_at"
            FROM project_path
            WHERE "parentId" IS NULL
            ORDER BY id
            "#,
            project_ids,
            viewer_id.as_ref().map(|viewer| viewer.as_ref()),
        )
        .try_map(|row| {
            Ok(ProjectPreviewData {
                id: row.id,
                name: row.name,
                owner: decode_owner(&row.owner)?,
                path: row.path,
                updated_at: row.updated_at,
            })
        })
        .fetch_all(&self.pool)
        .await?;

        let found_by_id: HashMap<&str, &ProjectPreviewData> = found
            .iter()
            .map(|project| (project.id.as_str(), project))
            .collect();
        Ok(project_ids
            .iter()
            .map(|id| match found_by_id.get(id.as_str()) {
                Some(project) => ProjectPreviewV2::Found((*project).clone()),
                None => ProjectPreviewV2::DoesNotExist(WithProjectId { id: id.clone() }),
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self, args))]
    async fn create_project(&self, args: CreateProjectArgs) -> Result<Project, ProjectError> {
        let mut transaction = self.pool.begin().await.map_err(map_tree_write_error)?;
        let project = create::create_project(&mut transaction, &self.registrar, &args)
            .await
            .map_err(map_tree_write_error)?;
        transaction.commit().await.map_err(map_tree_write_error)?;
        Ok(project)
    }

    #[tracing::instrument(err, skip(self, args))]
    async fn edit_project(&self, args: EditProjectArgs) -> Result<Project, ProjectError> {
        let mut transaction = self
            .pool
            .begin()
            .await
            .map_err(team_share::map_sqlx_error)?;
        if args.update_parent {
            // A move changes the tree: hold the guard before the write, so
            // concurrent moves (folder or project) run one at a time and
            // `project_check_nesting` sees each earlier move committed. The
            // trigger refuses a cycle or a too-deep tree with walks capped at
            // the depth limit, so a cycle stored before it can't hang the move
            // while the guard is held.
            share_permission_db_utils::team_share::acquire_guard(&mut transaction)
                .await
                .map_err(team_share::map_sqlx_error)?;
        }
        // Canonical team sharing first: it takes the shared guard before any
        // `SharePermission` row lock and refuses an unauthorized team level.
        team_share::apply_team_share(
            &mut transaction,
            &args.project_id,
            args.share_permission.as_ref(),
            args.team_share.as_ref(),
        )
        .await?;
        let project = edit::edit_project(&mut transaction, &args)
            .await
            .map_err(map_tree_write_error)?;
        transaction
            .commit()
            .await
            .map_err(team_share::map_sqlx_error)?;
        Ok(project)
    }

    #[tracing::instrument(err, skip(self))]
    async fn soft_delete_project(&self, project_id: &str) -> Result<SoftDeleteResult, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let result = delete::soft_delete_project(&mut transaction, project_id).await?;
        transaction.commit().await?;
        Ok(result)
    }

    #[tracing::instrument(err, skip(self))]
    async fn purge_deleted_project_tree(
        &self,
        project_id: &str,
    ) -> Result<PurgedProjectTree, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let result = delete::purge_deleted_project_tree(&mut transaction, project_id).await?;
        transaction.commit().await?;
        Ok(result)
    }

    #[tracing::instrument(err, skip(self))]
    async fn revert_delete_project(
        &self,
        project_id: &str,
        previous_parent_id: Option<String>,
    ) -> Result<RevertDeleteResult, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let result = revert_delete::revert_delete_project(
            &mut transaction,
            project_id,
            previous_parent_id.as_deref(),
        )
        .await?;
        transaction.commit().await?;
        Ok(result)
    }

    #[tracing::instrument(err, skip(self, args))]
    async fn upload_folder(
        &self,
        args: UploadFolderRepoArgs,
    ) -> Result<shared_types::folder::UploadFolderWithIdsResponse, ProjectError> {
        let mut transaction = self.pool.begin().await.map_err(map_tree_write_error)?;
        let result = upload_folder::upload_folder(&mut transaction, &self.registrar, args)
            .await
            .map_err(map_tree_write_error)?;
        transaction.commit().await.map_err(map_tree_write_error)?;
        Ok(result)
    }

    #[tracing::instrument(err, skip(self, project_ids, document_ids))]
    async fn delete_uploaded_tree(
        &self,
        project_ids: &[String],
        document_ids: &[String],
    ) -> Result<(), Self::Err> {
        let mut transaction = self.pool.begin().await?;
        delete::delete_uploaded_tree(&mut transaction, project_ids, document_ids).await?;
        transaction.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn mark_projects_uploaded(
        &self,
        root_project_id: &str,
    ) -> Result<MarkedUploadedTree, Self::Err> {
        let mut transaction = self.pool.begin().await?;
        let uploaded_tree =
            upload_folder::mark_projects_uploaded(&mut transaction, root_project_id).await?;
        transaction.commit().await?;
        Ok(uploaded_tree)
    }

    #[tracing::instrument(err, skip(self))]
    async fn update_project_modified(&self, project_id: &str) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"UPDATE "Project" SET "updatedAt" = NOW() WHERE id = $1"#,
            project_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

impl<B: BotFacts + 'static> folder_core::ports::ProjectLifecycleReads for PgProjectRepo<B> {
    #[tracing::instrument(skip(self), err)]
    async fn project_is_live(&self, id: uuid::Uuid) -> anyhow::Result<bool> {
        let project = self.get_basic_project(&id.to_string()).await?;
        Ok(project.is_some_and(|project| project.deleted_at.is_none()))
    }
}
