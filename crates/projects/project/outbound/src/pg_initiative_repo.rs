//! PostgreSQL implementation of [`InitiativeRepo`].

mod create;
mod list;
mod members;
mod share;
mod sql_types;

#[cfg(test)]
mod test;

use self::sql_types::AccessLevel;
use std::str::FromStr;

use entity_kind::{Entity, EntityType};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel as DomainAccessLevel;
use permissions_types::share_permission::channel_share_permission::ChannelSharePermission;
use permissions_types::share_permission::team_share::{TeamShareCreation, TeamShareFacts};
use permissions_types::share_permission::{LinkShare, SharePermissionV2, TeamLinkShareDefault};
use rootcause::prelude::*;
use share_permission_db_utils::team_share::TeamShareError;
use sqlx::postgres::PgDatabaseError;
use sqlx::{Executor, PgPool, Postgres};

use project_core::models::{
    CreateInitiativeRepoArgs, InitiativeBasic, InitiativeDetail, InitiativeError, InitiativeId,
    InitiativeList, UpdateInitiativeRepoArgs,
};
use project_core::ports::InitiativeRepo;

const DETAIL_ACCESS_WITHOUT_ACTOR: DomainAccessLevel = DomainAccessLevel::View;

/// PostgreSQL `InitiativeRepo`. One pool. One transaction per mutation.
#[derive(Clone)]
pub struct PgInitiativeRepo {
    pool: PgPool,
}

impl PgInitiativeRepo {
    /// Wire at the composition root. Not constructed from inbound or domain.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl InitiativeRepo for PgInitiativeRepo {
    type Err = InitiativeError;

    #[tracing::instrument(skip_all, fields(initiative_id = %id), err)]
    async fn set_appearance(
        &self,
        id: InitiativeId,
        update: &activity_core::AppearanceUpdate,
    ) -> Result<Option<entity_kind::EntityAppearance>, Self::Err> {
        let mut transaction = self.pool.begin().await.map_err(classify_sqlx)?;
        let row = sqlx::query!(
            "SELECT appearance FROM initiative WHERE id = $1 FOR UPDATE",
            id.as_uuid()
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(classify_sqlx)?
        .ok_or(InitiativeError::NotFound)?;
        let previous: entity_kind::EntityAppearance = row
            .appearance
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| classify_sqlx(sqlx::Error::Decode(Box::new(error))))?
            .unwrap_or_default();
        if previous == update.appearance {
            return Ok(None);
        }
        sqlx::query!(
            "UPDATE initiative SET appearance = $2 WHERE id = $1",
            id.as_uuid(),
            sqlx::types::Json(&update.appearance) as _
        )
        .execute(&mut *transaction)
        .await
        .map_err(classify_sqlx)?;
        if let Some(activity) = update.activity(
            entity_kind::EntityType::Initiative,
            id.to_string(),
            &previous,
        ) {
            activity_outbound::pg_activity_repo::insert_activities(&mut *transaction, &[activity])
                .await
                .map_err(classify_sqlx)?;
        }
        transaction.commit().await.map_err(classify_sqlx)?;
        Ok(Some(previous))
    }

    #[tracing::instrument(err, skip(self, args, share_permission))]
    async fn create(
        &self,
        args: CreateInitiativeRepoArgs,
        share_permission: SharePermissionV2,
        team_share: TeamShareCreation,
    ) -> Result<InitiativeDetail, Self::Err> {
        create::create(&self.pool, args, share_permission, team_share).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_basic(&self, id: InitiativeId) -> Result<Option<InitiativeBasic>, Self::Err> {
        load_record(&self.pool, id)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?
            .map(InitiativeRecord::into_basic)
            .transpose()
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_detail(&self, id: InitiativeId) -> Result<Option<InitiativeDetail>, Self::Err> {
        load_record(&self.pool, id)
            .await
            .map_err(AdapterError::Sqlx)
            .map_err(map_sqlx)?
            .map(InitiativeRecord::into_detail)
            .transpose()
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn list_accessible(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<InitiativeList, Self::Err> {
        list::list_accessible(&self.pool, user_id).await
    }

    #[tracing::instrument(err, skip(self, args))]
    async fn update(&self, args: UpdateInitiativeRepoArgs) -> Result<InitiativeDetail, Self::Err> {
        create::update(&self.pool, args).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_share_facts(&self, id: InitiativeId) -> Result<TeamShareFacts, Self::Err> {
        share::get_team_share_facts(&self.pool, id).await
    }

    #[tracing::instrument(err, skip(self, user_id))]
    async fn get_team_default_link_share(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<Option<TeamLinkShareDefault>, Self::Err> {
        share::get_team_default_link_share(&self.pool, user_id).await
    }

    #[tracing::instrument(err, skip_all)]
    async fn grant_assignees(
        &self,
        id: InitiativeId,
        user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Self::Err> {
        members::grant_assignees(&self.pool, id, &user_ids).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn ensure_folder(&self, id: InitiativeId) -> Result<uuid::Uuid, Self::Err> {
        create::ensure_folder(&self.pool, id).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete(&self, id: InitiativeId) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        create::delete(&self.pool, id).await
    }
}

/// The entities every grant write targets (the initiative and, when present, its
/// backing `"Project"` container).
#[derive(Debug, Clone, Copy)]
struct GrantTargets {
    initiative: uuid::Uuid,
    backing_folder: Option<uuid::Uuid>,
}

impl GrantTargets {
    fn new(initiative: InitiativeId) -> Self {
        Self {
            initiative: initiative.as_uuid(),
            backing_folder: None,
        }
    }

    fn with_folder(initiative: InitiativeId, backing_folder: Option<uuid::Uuid>) -> Self {
        Self {
            initiative: initiative.as_uuid(),
            backing_folder,
        }
    }

    fn initiative_id(&self) -> uuid::Uuid {
        self.initiative
    }

    fn backing_folder_id(&self) -> Option<uuid::Uuid> {
        self.backing_folder
    }

    fn initiative_entity(&self) -> Entity<'static> {
        EntityType::Initiative.with_entity_string(self.initiative.to_string())
    }

    fn each(&self) -> Vec<(uuid::Uuid, EntityType)> {
        let mut out = Vec::with_capacity(2);
        out.push((self.initiative, EntityType::Initiative));
        if let Some(folder_id) = self.backing_folder {
            out.push((folder_id, EntityType::Project));
        }
        out
    }
}

struct InitiativeRecord {
    appearance: Option<sqlx::types::Json<entity_kind::EntityAppearance>>,
    id: uuid::Uuid,
    name: String,
    owner_user_id: String,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
    share_permission_id: String,
    folder_id: Option<String>,
    parent_folder_id: Option<String>,
    member_ids: Vec<String>,
    link_share: Option<String>,
    link_share_access_level: Option<DomainAccessLevel>,
    team_share_access_level: Option<DomainAccessLevel>,
    channel_share_permissions: serde_json::Value,
}

impl InitiativeRecord {
    fn into_basic(self) -> Result<InitiativeBasic, InitiativeError> {
        Ok(InitiativeBasic {
            appearance: self.appearance.map(|value| value.0),
            id: InitiativeId::from_uuid(self.id),
            name: self.name,
            owner_id: parse_owner(&self.owner_user_id)?,
            folder_id: parse_optional_uuid(self.folder_id),
            parent_folder_id: parse_optional_uuid(self.parent_folder_id),
        })
    }

    fn into_detail(self) -> Result<InitiativeDetail, InitiativeError> {
        let share_permission = share_permission_from_record(&self)?;
        let owner_id = parse_owner(&self.owner_user_id)?;
        let folder_id = parse_optional_uuid(self.folder_id);
        let parent_folder_id = parse_optional_uuid(self.parent_folder_id);
        Ok(InitiativeDetail {
            appearance: self.appearance.map(|value| value.0),
            id: InitiativeId::from_uuid(self.id),
            name: self.name,
            owner_id,
            member_ids: parse_members(self.member_ids)?,
            task_ids: Vec::new(),
            share_permission,
            user_access_level: DETAIL_ACCESS_WITHOUT_ACTOR,
            created_at: self.created_at,
            updated_at: self.updated_at,
            folder_id,
            parent_folder_id,
        })
    }
}

fn parse_optional_uuid(raw: Option<String>) -> Option<uuid::Uuid> {
    raw.and_then(|value| uuid::Uuid::parse_str(&value).ok())
}

fn parse_owner(raw: &str) -> Result<MacroUserIdStr<'static>, InitiativeError> {
    MacroUserIdStr::parse_from_str(raw)
        .map(|id| id.into_owned())
        .map_err(|error| map_sqlx(AdapterError::Sqlx(sqlx::Error::Decode(Box::new(error)))))
}

fn parse_members(raw: Vec<String>) -> Result<Vec<MacroUserIdStr<'static>>, InitiativeError> {
    raw.into_iter()
        .filter(|id| !id.is_empty())
        .map(|id| parse_owner(&id))
        .collect()
}

fn share_permission_from_record(
    record: &InitiativeRecord,
) -> Result<SharePermissionV2, InitiativeError> {
    let channel_share_permissions = serde_json::from_value::<Vec<ChannelSharePermission>>(
        record.channel_share_permissions.clone(),
    )
    .map_err(|error| map_sqlx(AdapterError::Sqlx(sqlx::Error::Decode(Box::new(error)))))?;
    let channel_share_permissions =
        Some(channel_share_permissions).filter(|permissions| !permissions.is_empty());
    let link_share = record
        .link_share
        .as_deref()
        .map(|value| {
            LinkShare::from_str(value)
                .map_err(|error| map_sqlx(AdapterError::Sqlx(sqlx::Error::Decode(Box::new(error)))))
        })
        .transpose()?;
    Ok(SharePermissionV2 {
        id: record.share_permission_id.clone(),
        link_share,
        link_share_access_level: record.link_share_access_level,
        team_share_access_level: record.team_share_access_level,
        owner: record.owner_user_id.clone(),
        channel_share_permissions,
    })
}

enum AdapterError {
    Sqlx(sqlx::Error),
    TeamShareCreate(rootcause::Report<TeamShareError>),
    TeamShare(rootcause::Report<TeamShareError>),
}

fn map_sqlx(error: AdapterError) -> InitiativeError {
    match error {
        AdapterError::Sqlx(sqlx_error) => classify_sqlx(sqlx_error),
        AdapterError::TeamShareCreate(error) => match error.current_context() {
            TeamShareError::InvalidState => InitiativeError::BadRequest(
                "initiative owner does not belong to a team".to_string(),
            ),
            other => classify_team_share(*other, error),
        },
        AdapterError::TeamShare(error) => {
            let kind = *error.current_context();
            classify_team_share(kind, error)
        }
    }
}

fn classify_sqlx(error: sqlx::Error) -> InitiativeError {
    if let Some(db) = error.as_database_error() {
        if db.is_unique_violation() {
            return InitiativeError::Conflict("initiative already exists".to_string());
        }
        if is_initiative_member_fk(db) {
            return InitiativeError::BadRequest("unknown member".to_string());
        }
        // `project_check_nesting` refuses a backing folder that would nest
        // too deep or inside its own subtree; its message says which.
        if matches!(
            db.constraint(),
            Some(PROJECT_NESTING_DEPTH_CONSTRAINT | PROJECT_PARENT_CYCLE_CONSTRAINT)
        ) {
            return InitiativeError::BadRequest(db.message().to_string());
        }
    }
    InitiativeError::Internal(error.into())
}

/// The constraint `project_check_nesting` names when a folder would nest
/// too deep.
const PROJECT_NESTING_DEPTH_CONSTRAINT: &str = "project_nesting_depth";
/// The constraint `project_check_nesting` names when a folder would sit
/// inside its own subtree.
const PROJECT_PARENT_CYCLE_CONSTRAINT: &str = "project_parent_cycle";

fn is_initiative_member_fk(db: &dyn sqlx::error::DatabaseError) -> bool {
    if db.code().as_deref() != Some("23503") {
        return false;
    }
    db.try_downcast_ref::<PgDatabaseError>().is_some_and(|pg| {
        pg.table() == Some("initiative_member")
            || pg
                .constraint()
                .is_some_and(|constraint| constraint.contains("initiative_member"))
    })
}

fn classify_team_share(
    kind: TeamShareError,
    error: rootcause::Report<TeamShareError>,
) -> InitiativeError {
    match kind {
        TeamShareError::NotFound => InitiativeError::NotFound,
        TeamShareError::ChangedFacts | TeamShareError::UntrackedGrant => {
            InitiativeError::Conflict(error.to_string())
        }
        _ => InitiativeError::Internal(error.into()),
    }
}

async fn load_record(
    executor: impl Executor<'_, Database = Postgres>,
    id: InitiativeId,
) -> Result<Option<InitiativeRecord>, sqlx::Error> {
    let id = id.as_uuid();
    let row = sqlx::query!(
        r#"
        SELECT
            i.id,
            i.appearance AS "appearance: sqlx::types::Json<entity_kind::EntityAppearance>",
            i.name,
            i.owner_user_id,
            i.created_at,
            i.updated_at,
            i.share_permission_id,
            p.id AS "folder_id?",
            p."parentId" AS "parent_folder_id?",
            COALESCE(
                array_agg(DISTINCT m.user_id) FILTER (WHERE m.user_id IS NOT NULL),
                '{}'::text[]
            ) AS "member_ids!",
            sp."linkShare" AS "link_share?",
            sp."linkShareAccessLevel" AS "link_share_access_level?: AccessLevel",
            sp.team_share_access_level AS "team_share_access_level?: AccessLevel",
            COALESCE(
                (
                    SELECT json_agg(json_build_object(
                        'channel_id', channel."channel_id",
                        'access_level', channel."access_level"
                    ))
                    FROM "ChannelSharePermission" channel
                    WHERE channel."share_permission_id" = i.share_permission_id
                ),
                '[]'::json
            ) AS "channel_share_permissions!"
        FROM initiative i
        JOIN "SharePermission" sp ON sp.id = i.share_permission_id
        LEFT JOIN "Project" p ON p.initiative_id = i.id AND p."deletedAt" IS NULL
        LEFT JOIN initiative_member m ON m.initiative_id = i.id
        WHERE i.id = $1
        GROUP BY
            i.id,
            i.name,
            i.owner_user_id,
            i.created_at,
            i.updated_at,
            i.share_permission_id,
            p.id,
            p."parentId",
            sp."linkShare",
            sp."linkShareAccessLevel",
            sp.team_share_access_level
        "#,
        id,
    )
    .fetch_optional(executor)
    .await?;

    Ok(row.map(|row| InitiativeRecord {
        appearance: row.appearance,
        id: row.id,
        name: row.name,
        owner_user_id: row.owner_user_id,
        created_at: row.created_at,
        updated_at: row.updated_at,
        share_permission_id: row.share_permission_id,
        folder_id: row.folder_id,
        parent_folder_id: row.parent_folder_id,
        member_ids: row.member_ids,
        link_share: row.link_share,
        link_share_access_level: row.link_share_access_level.map(Into::into),
        team_share_access_level: row.team_share_access_level.map(Into::into),
        channel_share_permissions: row.channel_share_permissions,
    }))
}

async fn require_detail(
    executor: impl Executor<'_, Database = Postgres>,
    id: InitiativeId,
) -> Result<InitiativeDetail, InitiativeError> {
    load_record(executor, id)
        .await
        .map_err(AdapterError::Sqlx)
        .map_err(map_sqlx)?
        .ok_or_else(|| {
            InitiativeError::Internal(report!("initiative missing after successful write"))
        })?
        .into_detail()
}
