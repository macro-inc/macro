#![deny(missing_docs)]

//! entity_access_db_utils crate contains common db queries that are required when manipulating entity_access table.

#[cfg(test)]
mod test;

mod sql_types;

pub mod channel_share;
pub mod direct_share;
pub mod inheritance;
pub mod project_grants;
pub mod scoped_grants;
pub mod source_grants;
pub mod team_share;

pub use channel_share::get_direct_channel_grants;
pub use entity_access_management_types::EntityAccessSourceType;
pub use entity_kind::EntityType;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use model_owner::Owner;
pub use permissions_types::share_permission::access_level::AccessLevel;
use permissions_types::share_permission::channel_share_permission::{
    UpdateChannelSharePermission, UpdateOperation,
};
use scoped_grants::{Grant, refuse_added_access, refuse_grant};
pub use source_grants::delete_source_grants;
use sqlx::{Executor, PgConnection, Postgres, QueryBuilder, Transaction};

/// Inserts a row into the entity access table
/// *NOTE*: The transaction does not get committed automatically
///
/// A scope that may not share writes only a user's or bot's owner grant
/// (see [`scoped_grants`]).
/// The source id is never recorded: a user source's id is an email.
#[tracing::instrument(skip(transaction, source_id), err)]
pub async fn insert_entity_access_row(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    source_id: &str,
    source_type: EntityAccessSourceType,
    access_level: AccessLevel,
) -> Result<(), sqlx::Error> {
    // The row is new, so anything but its owner's grant adds access.
    let owner_grant = access_level == AccessLevel::Owner
        && matches!(
            source_type,
            EntityAccessSourceType::User | EntityAccessSourceType::Bot
        );
    refuse_grant(!owner_grant)?;
    sqlx::query!(
        r#"
            INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
            VALUES ($1, $2, $3, $4, $5)
        "#,
        entity_id,
        entity_type.as_ref(),
        source_id,
        source_type as _,
        sql_types::AccessLevel::from(access_level) as _,
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

struct OwnerGrantSource {
    source_type: EntityAccessSourceType,
    source_id: String,
}

impl OwnerGrantSource {
    fn from_owner(owner: &Owner) -> Self {
        let source_type = match owner {
            Owner::User(_) => EntityAccessSourceType::User,
            Owner::Bot(_) => EntityAccessSourceType::Bot,
            Owner::Team(_) => EntityAccessSourceType::Team,
        };
        Self {
            source_type,
            source_id: owner.principal_id(),
        }
    }
}

/// Inserts or raises `owner`'s direct grant on the entity to `Owner`.
///
/// Does not authorize and does not commit.
///
/// A no-op still holds the conflicting row lock until the caller commits.
/// The owner is never recorded: a user owner's id is an email.
#[tracing::instrument(skip(transaction, owner), err)]
pub async fn upsert_owner_grant(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    owner: &Owner,
) -> Result<(), sqlx::Error> {
    let source = OwnerGrantSource::from_owner(owner);
    // A team that owns an item shares it with every member.
    if source.source_type == EntityAccessSourceType::Team {
        let grant = Grant {
            source_id: &source.source_id,
            source_type: source.source_type,
            access_level: AccessLevel::Owner,
        };
        refuse_added_access(transaction.as_mut(), entity_id, entity_type, &[grant]).await?;
    }
    // Conflict WHERE only steers index inference onto the direct unique index.
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ($1, $2, $3, $4, 'owner')
        ON CONFLICT (entity_id, entity_type, source_id, source_type)
        WHERE granted_from_project_id IS NULL
        DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = NOW()
        WHERE entity_access.access_level != 'owner'
        "#,
        entity_id,
        entity_type.as_ref(),
        source.source_id,
        source.source_type as _,
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

/// Removes all user source level entity access rows for the provided entity aside from the owner
/// one.
/// This is used when an item goes from public to private.
/// A scope that may not share removes nothing (see [`scoped_grants`]).
#[tracing::instrument(skip(transaction), err)]
pub async fn remove_non_owner_user_entity_access(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    owner_id: &str,
) -> Result<(), sqlx::Error> {
    let removed = sqlx::query!(
        r#"
            DELETE FROM entity_access 
            WHERE entity_id = $1 
            AND entity_type = $2 
            AND source_type = $3
            AND source_id != $4
            AND granted_from_project_id IS NULL
        "#,
        entity_id,
        entity_type.as_ref(),
        EntityAccessSourceType::User as _,
        owner_id,
    )
    .execute(transaction.as_mut())
    .await?;
    refuse_grant(removed.rows_affected() > 0)
}

/// Deletes the direct user grants named by `user_ids` on the given entity.
///
/// Only the rows this entity granted those users directly are removed. An owner
/// row survives even when its user is named, and a grant inherited from a project
/// (`granted_from_project_id IS NOT NULL`) survives because the project still
/// grants it. Team, bot, and channel grants are out of scope. Use this to revoke
/// one membership. [`remove_non_owner_user_entity_access`] is the wider
/// public-to-private sweep.
/// A scope that may not share removes nothing (see [`scoped_grants`]).
///
/// *NOTE*: The transaction does not get committed automatically.
#[tracing::instrument(skip(transaction), err)]
pub async fn delete_user_entity_access_rows(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    user_ids: &[MacroUserIdStr<'_>],
) -> Result<(), sqlx::Error> {
    if user_ids.is_empty() {
        return Ok(());
    }

    let macro_ids: Vec<String> = user_ids.iter().map(|id| id.to_string()).collect();

    let removed = sqlx::query!(
        r#"
        DELETE FROM entity_access
        WHERE entity_id = $1
        AND entity_type = $2
        AND source_type = $3
        AND source_id = ANY($4)
        AND access_level != 'owner'
        AND granted_from_project_id IS NULL
        "#,
        entity_id,
        entity_type.as_ref(),
        EntityAccessSourceType::User as _,
        macro_ids.as_slice(),
    )
    .execute(transaction.as_mut())
    .await?;
    refuse_grant(removed.rows_affected() > 0)
}

/// Deletes all entity_access rows for a given (entity_id, entity_type).
/// *NOTE*: The transaction does not get committed automatically.
#[tracing::instrument(skip(transaction), err)]
pub async fn delete_entity_access_rows(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM entity_access
        WHERE entity_id = $1 AND entity_type = $2
        "#,
        entity_id,
        entity_type.as_ref(),
    )
    .execute(transaction.as_mut())
    .await?;

    Ok(())
}

/// Users with explicit access to an entity: direct user grants, active
/// participants of granted channels, and members of granted teams. Link
/// viewers are not listed. Sorted and deduplicated; ids that are not user ids
/// are skipped.
///
/// Run it inside the deleting transaction, before
/// [`delete_entity_access_rows`], to snapshot who could see an entity that is
/// about to disappear.
#[tracing::instrument(skip(executor), err)]
pub async fn entity_users<'e, E>(
    executor: E,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
) -> Result<Vec<MacroUserIdStr<'static>>, sqlx::Error>
where
    E: Executor<'e, Database = Postgres>,
{
    let users = sqlx::query_scalar!(
        r#"
    SELECT user_id FROM (
        -- Direct user grants
        SELECT source_id as user_id FROM entity_access
        WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'user'

        UNION ALL

        -- Channel Members
        SELECT cp.user_id FROM comms_channel_participants cp
        WHERE cp.left_at IS NULL AND cp.channel_id IN (
            SELECT source_id::uuid FROM entity_access
            WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'channel'
        )

        UNION ALL

        -- Team Members
        SELECT tu.user_id FROM team_user tu
        WHERE tu.team_id IN (
            SELECT source_id::uuid FROM entity_access
            WHERE entity_id = $1 AND entity_type = $2 AND source_type = 'team'
        )
    ) AS combined_users

    "#,
        entity_id,
        entity_type.as_ref(),
    )
    .fetch_all(executor)
    .await?;

    let mut users: Vec<MacroUserIdStr<'static>> = users
        .into_iter()
        .flatten()
        .filter_map(|user| {
            MacroUserIdStr::parse_from_str(user.as_str())
                .ok()
                .map(CowLike::into_owned)
        })
        .collect();
    users.sort_unstable_by(|a, b| a.as_ref().cmp(b.as_ref()));
    users.dedup();
    Ok(users)
}

/// Grant call-only comment access to an active participant of a standalone call.
///
/// The participant must already have been admitted by the call domain. The query
/// cannot grant access to other entities, channel calls, or nonparticipants, and
/// preserves stronger grants. It does not commit the caller's transaction.
pub async fn ensure_call_participant_comment_access(
    connection: &mut PgConnection,
    call_id: &macro_uuid::Uuid,
    user_id: MacroUserIdStr<'_>,
) -> Result<(), sqlx::Error> {
    let grant = Grant {
        source_id: user_id.as_ref(),
        source_type: EntityAccessSourceType::User,
        access_level: AccessLevel::Comment,
    };
    refuse_added_access(&mut *connection, call_id, EntityType::Call, &[grant]).await?;
    sqlx::query!(
        r#"INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
           SELECT c.id, 'call', p.user_id, 'user', 'comment'
           FROM calls c JOIN call_participants p ON p.call_id = c.id
           WHERE c.id = $1 AND c.channel_id IS NULL AND p.user_id = $2 AND p.left_at IS NULL
           ON CONFLICT (entity_id, entity_type, source_id, source_type)
           WHERE granted_from_project_id IS NULL
           DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = now()
           WHERE entity_access.access_level = 'view'"#,
        call_id,
        user_id.as_ref(),
    )
    .execute(&mut *connection)
    .await?;
    Ok(())
}

/// Bulk upserts entity access for users.
///
/// An owner row is never rewritten: the guard sits on the `DO UPDATE`, where
/// it filters the conflicting row, not on the conflict target, where it would
/// only steer index inference.
/// User ids are emails: only their count is recorded.
#[tracing::instrument(skip(connection, user_ids), fields(user_count = user_ids.len()), err)]
pub async fn upsert_user_entity_access_bulk(
    connection: &mut PgConnection,
    user_ids: &[MacroUserIdStr<'_>],
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    access_level: AccessLevel,
) -> anyhow::Result<()> {
    if user_ids.is_empty() {
        return Ok(());
    }
    let grants: Vec<Grant<'_>> = user_ids
        .iter()
        .map(|user_id| Grant {
            source_id: user_id.as_ref(),
            source_type: EntityAccessSourceType::User,
            access_level,
        })
        .collect();
    refuse_added_access(&mut *connection, entity_id, entity_type, &grants).await?;

    let macro_ids: Vec<String> = user_ids.iter().map(|s| s.to_string()).collect();

    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        SELECT $1, $2, u.user_id, 'user', $3
        FROM UNNEST($4::text[]) as u(user_id)
        ON CONFLICT (entity_id, entity_type, source_id, source_type)
        WHERE granted_from_project_id IS NULL
        DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = NOW()
        WHERE entity_access.access_level != 'owner'
        "#,
        entity_id,
        entity_type.as_ref(),
        sql_types::AccessLevel::from(access_level) as _,
        macro_ids.as_slice(),
    )
    .execute(&mut *connection)
    .await?;

    Ok(())
}

/// Simple entity wrapper
#[derive(Clone, Debug)]
pub struct SimpleEntity {
    /// The entity id
    pub entity_id: String,
    /// The entity type
    pub entity_type: String,
}

/// Gets all nested entities for a given project that inherit from it.
///
/// Includes the project itself (and its linked initiative, if this container
/// backs a Project). Stops descending into strict child folders or items that
/// have an entry in `entity_access_inheritance_override`.
#[tracing::instrument(skip(transaction), err)]
pub async fn get_nested_project_entities(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &macro_uuid::Uuid,
) -> Result<Vec<SimpleEntity>, sqlx::Error> {
    let results = sqlx::query!(
            r#"
            WITH RECURSIVE child_projects AS (
                SELECT id, initiative_id
                FROM "Project"
                WHERE id = $1

                UNION ALL

                SELECT p.id, p.initiative_id
                FROM "Project" p
                INNER JOIN child_projects cp ON p."parentId" = cp.id
                WHERE NOT EXISTS (
                    SELECT 1
                    FROM entity_access_inheritance_override ov
                    WHERE ov.entity_type = 'project'
                      AND ov.entity_id = CASE
                          WHEN p.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                          THEN p.id::uuid
                      END
                )
            )
            SELECT id as "entity_id!", 'project' as "entity_type!" FROM child_projects

            UNION ALL

            SELECT cp.initiative_id::text as "entity_id!", 'initiative' as "entity_type!"
            FROM child_projects cp
            WHERE cp.initiative_id IS NOT NULL
              AND (
                  cp.id = $1
                  OR NOT EXISTS (
                      SELECT 1
                      FROM entity_access_inheritance_override ov
                      WHERE ov.entity_type = 'initiative'
                        AND ov.entity_id = cp.initiative_id
                  )
              )

            UNION ALL

            SELECT d.id as "entity_id!", 'document' as "entity_type!" FROM "Document" d
            WHERE d."projectId" IN (SELECT id FROM child_projects)
              AND NOT EXISTS (
                  SELECT 1
                  FROM entity_access_inheritance_override ov
                  WHERE ov.entity_type = 'document'
                    AND ov.entity_id = CASE
                        WHEN d.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                        THEN d.id::uuid
                    END
              )

            UNION ALL

            SELECT c.id as "entity_id!", 'chat' as "entity_type!" FROM "Chat" c
            WHERE c."projectId" IN (SELECT id FROM child_projects)
              AND NOT EXISTS (
                  SELECT 1
                  FROM entity_access_inheritance_override ov
                  WHERE ov.entity_type = 'chat'
                    AND ov.entity_id = CASE
                        WHEN c.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                        THEN c.id::uuid
                    END
              )

            UNION ALL

            SELECT et.id::text as "entity_id!", 'email_thread' as "entity_type!" FROM email_threads et
            WHERE et.project_id IN (SELECT id FROM child_projects)
              AND NOT EXISTS (
                  SELECT 1
                  FROM entity_access_inheritance_override ov
                  WHERE ov.entity_type = 'email_thread'
                    AND ov.entity_id = et.id
              )

            UNION ALL

            SELECT de.database_id::text as "entity_id!", 'database' as "entity_type!" FROM database_entities de
            WHERE de.project_id IN (SELECT id FROM child_projects)
              AND NOT EXISTS (
                  SELECT 1
                  FROM entity_access_inheritance_override ov
                  WHERE ov.entity_type = 'database'
                    AND ov.entity_id = de.database_id
              )

            UNION ALL

            SELECT f.id::text as "entity_id!", 'form' as "entity_type!" FROM forms f
            WHERE f.project_id IN (SELECT id FROM child_projects)
              AND NOT EXISTS (
                  SELECT 1
                  FROM entity_access_inheritance_override ov
                  WHERE ov.entity_type = 'form'
                    AND ov.entity_id = f.id
              )
            "#,
            &project_id.to_string()
        )
        .map(|r| SimpleEntity {
            entity_id: r.entity_id,
            entity_type: r.entity_type,
        })
        .fetch_all(transaction.as_mut())
        .await?;

    Ok(results)
}

/// Walks up the project tree for inheritance propagation, starting with `project_id`
/// and stopping before any parent of a container with an active inheritance override.
#[tracing::instrument(skip(transaction), err)]
pub async fn walk_up_project_tree(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &macro_uuid::Uuid,
) -> Result<Vec<macro_uuid::Uuid>, sqlx::Error> {
    let results = sqlx::query!(
        r#"
            WITH RECURSIVE parent_projects AS (
                SELECT
                    p.id,
                    p."parentId",
                    EXISTS (
                        SELECT 1
                        FROM entity_access_inheritance_override ov
                        WHERE ov.entity_type = 'project'
                          AND ov.entity_id = CASE
                              WHEN p.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                              THEN p.id::uuid
                          END
                    ) AS stops_here
                FROM "Project" p
                WHERE p.id = $1

                UNION ALL

                SELECT
                    p.id,
                    p."parentId",
                    EXISTS (
                        SELECT 1
                        FROM entity_access_inheritance_override ov
                        WHERE ov.entity_type = 'project'
                          AND ov.entity_id = CASE
                              WHEN p.id ~ '^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$'
                              THEN p.id::uuid
                          END
                    ) AS stops_here
                FROM "Project" p
                INNER JOIN parent_projects pp ON p.id = pp."parentId"
                WHERE NOT pp.stops_here
            )
            SELECT id as "id!"
            FROM parent_projects
            "#,
        &project_id.to_string()
    )
    .map(|p| macro_uuid::string_to_uuid(&p.id).unwrap())
    .fetch_all(transaction.as_mut())
    .await?;

    Ok(results)
}

/// Walks up every ancestor container from `project_id` to root regardless of
/// inheritance overrides. Used when deleting inherited grants on move, removal,
/// or restriction so no stale ancestor grant can ever survive.
#[tracing::instrument(skip(transaction), err)]
pub async fn walk_up_all_project_ancestors(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &macro_uuid::Uuid,
) -> Result<Vec<macro_uuid::Uuid>, sqlx::Error> {
    let results = sqlx::query!(
        r#"
            WITH RECURSIVE parent_projects AS (
                SELECT id, "parentId"
                FROM "Project"
                WHERE id = $1

                UNION ALL

                SELECT p.id, p."parentId"
                FROM "Project" p
                INNER JOIN parent_projects pp ON p.id = pp."parentId"
            )
            SELECT id as "id!"
            FROM parent_projects
            "#,
        &project_id.to_string()
    )
    .map(|p| macro_uuid::string_to_uuid(&p.id).unwrap())
    .fetch_all(transaction.as_mut())
    .await?;

    Ok(results)
}

/// Updates the entity_access table according to the UpdateChannelSharePermission request.
/// *NOTE*: This strictly updates `entity_access` table. It does not update any other tables.
#[tracing::instrument(skip(transaction), err)]
pub async fn update_entity_access_channel_share_permissions(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: EntityType,
    channel_perms: &[UpdateChannelSharePermission],
) -> Result<(), sqlx::Error> {
    let mut upsert_channel_ids = Vec::new();
    let mut remove_channel_ids = Vec::new();

    for perm in channel_perms {
        match perm.operation {
            UpdateOperation::Add | UpdateOperation::Replace => {
                upsert_channel_ids.push((
                    perm.channel_id.clone(),
                    perm.access_level.unwrap_or(AccessLevel::View),
                ));
            }
            UpdateOperation::Remove => {
                remove_channel_ids.push(perm.channel_id.clone());
            }
        }
    }
    let grants: Vec<Grant<'_>> = upsert_channel_ids
        .iter()
        .map(|(channel_id, access_level)| Grant {
            source_id: channel_id,
            source_type: EntityAccessSourceType::Channel,
            access_level: *access_level,
        })
        .collect();
    refuse_added_access(transaction.as_mut(), entity_id, entity_type, &grants).await?;
    refuse_grant(!remove_channel_ids.is_empty())?;

    // We need to remove all required items from entity_access for the given entity id for all channels
    if !remove_channel_ids.is_empty() {
        match entity_type {
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::CalendarEvent
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::Skill
            | EntityType::ForeignEntity
            // Reminders and scheduled actions are never channel-shared: they
            // are private to one user.
            | EntityType::Reminder
            | EntityType::ScheduledAction
            // Runtimes are shared with people and teams, never channels.
            | EntityType::Harness
            // A database row is shared only through its database.
            | EntityType::DatabaseRow
            => {
                return Err(sqlx::Error::InvalidArgument(format!(
                    "received unexpected entity type {entity_type:?}"
                )));
            }
            EntityType::Project => {
                let paired_initiative =
                    inheritance::initiative_id_for_project(transaction.as_mut(), entity_id).await?;
                let project_items = get_nested_project_entities(transaction, entity_id).await?;
                let mut target_ids: Vec<macro_uuid::Uuid> = project_items
                    .iter()
                    .filter_map(|p| macro_uuid::string_to_uuid(&p.entity_id).ok())
                    .collect();
                if let Some(init_id) = paired_initiative
                    && !target_ids.contains(&init_id)
                {
                    target_ids.push(init_id);
                }

                sqlx::query!(
                    r#"
                    DELETE FROM entity_access
                    WHERE (source_id = ANY($1) AND source_type = 'channel')
                    AND (entity_id = ANY($2) OR granted_from_project_id = ANY($3))
                    "#,
                    &remove_channel_ids,
                    &target_ids,
                    &project_items
                        .iter()
                        .filter_map(|p| {
                            if p.entity_type == "project" {
                                Some(p.entity_id.clone())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<String>>(),
                )
                .execute(transaction.as_mut())
                .await?;
            }
            EntityType::Initiative => {
                sqlx::query!(
                    r#"
                    DELETE FROM entity_access
                    WHERE entity_id = $1 AND entity_type = 'initiative'
                    AND source_id = ANY($2) AND source_type = 'channel'
                    AND granted_from_project_id IS NULL
                    "#,
                    entity_id,
                    &remove_channel_ids,
                )
                .execute(transaction.as_mut())
                .await?;

                if let Some(backing_id) =
                    inheritance::backing_project_id_for_initiative(transaction.as_mut(), entity_id)
                        .await?
                {
                    let backing_str = backing_id.to_string();
                    sqlx::query!(
                        r#"
                        DELETE FROM entity_access
                        WHERE (source_id = ANY($1) AND source_type = 'channel')
                          AND (
                              (entity_id = $2 AND entity_type = 'project' AND granted_from_project_id IS NULL)
                              OR granted_from_project_id = $3
                          )
                        "#,
                        &remove_channel_ids,
                        backing_id,
                        backing_str,
                    )
                    .execute(transaction.as_mut())
                    .await?;
                }
            }
            EntityType::Database
            | EntityType::CrmPipeline
            | EntityType::Form
            | EntityType::AgentSession
            | EntityType::Chat
            | EntityType::Document
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ExternalChat => {
                sqlx::query!(
                    r#"
                    DELETE FROM entity_access
                    WHERE entity_id = $1 AND entity_type = $2
                    AND source_id = ANY($3) AND source_type = 'channel'
                    "#,
                    entity_id,
                    entity_type.as_ref(),
                    &remove_channel_ids,
                )
                .execute(transaction.as_mut())
                .await?;
            }
        }
    }

    // We need to upsert all required items into entity_access for all channels with the desired access level
    if !upsert_channel_ids.is_empty() {
        match entity_type {
            EntityType::User
            | EntityType::Team
            | EntityType::Channel
            | EntityType::ChannelMessage
            | EntityType::CalendarEvent
            | EntityType::StaticFile
            | EntityType::CrmCompany
            | EntityType::CrmContact
            | EntityType::Skill
            | EntityType::ForeignEntity
            // Reminders and scheduled actions are never channel-shared: they
            // are private to one user.
            | EntityType::Reminder
            | EntityType::ScheduledAction
            // Runtimes are shared with people and teams, never channels.
            | EntityType::Harness
            // A database row is shared only through its database.
            | EntityType::DatabaseRow
            => {
                return Err(sqlx::Error::InvalidArgument(format!(
                    "Received invalid EntityType {entity_type:?}"
                )));
            }
            EntityType::Project => {
                let paired_initiative =
                    inheritance::initiative_id_for_project(transaction.as_mut(), entity_id).await?;
                upsert_direct_channel_grants(
                    transaction,
                    entity_id,
                    "project",
                    &upsert_channel_ids,
                )
                .await?;
                if let Some(init_id) = paired_initiative {
                    upsert_direct_channel_grants(
                        transaction,
                        &init_id,
                        "initiative",
                        &upsert_channel_ids,
                    )
                    .await?;
                }
                propagate_channel_grants_to_project_descendants(
                    transaction,
                    entity_id,
                    paired_initiative.as_ref(),
                    &upsert_channel_ids,
                )
                .await?;
            }
            EntityType::Initiative => {
                upsert_direct_channel_grants(
                    transaction,
                    entity_id,
                    "initiative",
                    &upsert_channel_ids,
                )
                .await?;
                if let Some(backing_id) =
                    inheritance::backing_project_id_for_initiative(transaction.as_mut(), entity_id)
                        .await?
                {
                    upsert_direct_channel_grants(
                        transaction,
                        &backing_id,
                        "project",
                        &upsert_channel_ids,
                    )
                    .await?;
                    propagate_channel_grants_to_project_descendants(
                        transaction,
                        &backing_id,
                        Some(entity_id),
                        &upsert_channel_ids,
                    )
                    .await?;
                }
            }
            EntityType::Database
            | EntityType::CrmPipeline
            | EntityType::Form
            | EntityType::AgentSession
            | EntityType::Chat
            | EntityType::Document
            | EntityType::EmailThread
            | EntityType::Call
            | EntityType::ExternalChat => {
                let entity_type_str = entity_type.as_ref();
                upsert_direct_channel_grants(
                    transaction,
                    entity_id,
                    entity_type_str,
                    &upsert_channel_ids,
                )
                .await?;
            }
        }
    }

    Ok(())
}

async fn upsert_direct_channel_grants(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &macro_uuid::Uuid,
    entity_type: &str,
    upsert_channel_ids: &[(String, AccessLevel)],
) -> Result<(), sqlx::Error> {
    let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) ",
    );
    qb.push_values(upsert_channel_ids, |mut b, (channel_id, access_level)| {
        b.push_bind(entity_id)
            .push_bind(entity_type)
            .push_bind(channel_id)
            .push_bind(EntityAccessSourceType::Channel)
            .push_bind(sql_types::AccessLevel::from(*access_level));
    });
    qb.push(
        " ON CONFLICT (entity_id, entity_type, source_id, source_type) \
          WHERE granted_from_project_id IS NULL \
          DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = NOW()",
    );
    qb.build().execute(transaction.as_mut()).await?;
    Ok(())
}

async fn propagate_channel_grants_to_project_descendants(
    transaction: &mut Transaction<'_, Postgres>,
    project_id: &macro_uuid::Uuid,
    paired_initiative_id: Option<&macro_uuid::Uuid>,
    upsert_channel_ids: &[(String, AccessLevel)],
) -> Result<(), sqlx::Error> {
    let project_items = get_nested_project_entities(transaction, project_id).await?;
    let granted_from = project_id.to_string();
    let paired_initiative_str = paired_initiative_id.map(ToString::to_string);

    let rows: Vec<_> = project_items
        .iter()
        .filter(|e| !(e.entity_type == "project" && e.entity_id == granted_from))
        .filter(|e| {
            !(e.entity_type == "initiative"
                && paired_initiative_str.as_deref() == Some(e.entity_id.as_str()))
        })
        .filter_map(|e| {
            macro_uuid::string_to_uuid(&e.entity_id)
                .ok()
                .map(|id| (id, e.entity_type.clone()))
        })
        .flat_map(|(nested_id, nested_type)| {
            upsert_channel_ids
                .iter()
                .map(move |(channel_id, access_level)| {
                    (
                        nested_id,
                        nested_type.clone(),
                        channel_id.clone(),
                        *access_level,
                    )
                })
        })
        .collect();

    if !rows.is_empty() {
        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id) ",
        );
        qb.push_values(
            &rows,
            |mut b, (nested_id, nested_type, channel_id, access_level)| {
                b.push_bind(nested_id)
                    .push_bind(nested_type)
                    .push_bind(channel_id)
                    .push_bind(EntityAccessSourceType::Channel)
                    .push_bind(sql_types::AccessLevel::from(*access_level))
                    .push_bind(&granted_from);
            },
        );
        qb.push(
            " ON CONFLICT (entity_id, entity_type, source_id, source_type, granted_from_project_id) \
              WHERE granted_from_project_id IS NOT NULL \
              DO UPDATE SET access_level = EXCLUDED.access_level, updated_at = NOW()",
        );
        qb.build().execute(transaction.as_mut()).await?;
    }

    Ok(())
}
