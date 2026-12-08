//! Per-entity access inheritance overrides for items nested inside folders and projects.
//!
//! By default, every entity inside a container (`"Project"`, including containers
//! backing an `initiative`) inherits grants from that container and its ancestors.
//! Inserting an override row into `entity_access_inheritance_override` stops
//! downward inheritance at that entity (and, for a container, for its entire
//! subtree relative to strict ancestors) while keeping the container's own direct
//! grants flowing into its own non-overridden children.

use entity_kind::EntityType;
use macro_uuid::Uuid;
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, Transaction};

use crate::{
    get_nested_project_entities,
    project_grants::{inherit_project_grants, project_grant_sources, refuse_inherited_access},
    walk_up_all_project_ancestors, walk_up_project_tree,
};

/// Current inheritance status and parent container context for an entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessInheritanceState {
    /// Whether this entity currently inherits grants from its parent container chain.
    pub inherits_parent_access: bool,
    /// Immediate parent container (`"Project".id`) if the entity is filed in one.
    pub parent_container_id: Option<Uuid>,
    /// Display name of the immediate parent container, if any.
    pub parent_container_name: Option<String>,
    /// Initiative identifier if the immediate parent container backs a Project.
    pub parent_initiative_id: Option<Uuid>,
}

/// Whether `entity_type` participates in container access inheritance overrides.
pub fn supports_inheritance_override(entity_type: EntityType) -> bool {
    matches!(
        entity_type,
        EntityType::Document
            | EntityType::Project
            | EntityType::Database
            | EntityType::Form
            | EntityType::Chat
            | EntityType::EmailThread
            | EntityType::Initiative
    )
}

/// Look up the live backing `"Project"` id for an initiative, if one exists.
#[tracing::instrument(skip(connection), err)]
pub async fn backing_project_id_for_initiative(
    connection: &mut PgConnection,
    initiative_id: &Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    let id = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM "Project"
        WHERE initiative_id = $1
          AND "deletedAt" IS NULL
        "#,
        initiative_id,
    )
    .fetch_optional(connection)
    .await?;
    Ok(id.and_then(|raw| macro_uuid::string_to_uuid(&raw).ok()))
}

/// Look up the initiative id backed by a `"Project"` container, if any.
#[tracing::instrument(skip(connection), err)]
pub async fn initiative_id_for_project(
    connection: &mut PgConnection,
    project_id: &Uuid,
) -> Result<Option<Uuid>, sqlx::Error> {
    let project_id_str = project_id.to_string();
    let row = sqlx::query_scalar!(
        r#"
        SELECT initiative_id
        FROM "Project"
        WHERE id = $1
        "#,
        project_id_str,
    )
    .fetch_optional(connection)
    .await?;
    Ok(row.flatten())
}

/// Whether `(entity_id, entity_type)` currently opts out of inheriting parent container grants.
#[tracing::instrument(skip(connection), err)]
pub async fn is_inheritance_disabled(
    connection: &mut PgConnection,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<bool, sqlx::Error> {
    if !supports_inheritance_override(entity_type) {
        return Ok(false);
    }
    sqlx::query_scalar!(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM entity_access_inheritance_override
            WHERE entity_id = $1
              AND entity_type = $2
        ) AS "disabled!"
        "#,
        entity_id,
        entity_type.as_ref(),
    )
    .fetch_one(connection)
    .await
}

/// Resolve the immediate parent container id (in `"Project"`) of an entity, if filed.
async fn resolve_parent_container_id(
    connection: &mut PgConnection,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<Option<Uuid>, sqlx::Error> {
    let entity_id_str = entity_id.to_string();
    let raw: Option<String> = match entity_type {
        EntityType::Document => sqlx::query_scalar!(
            r#"SELECT "projectId" FROM "Document" WHERE id = $1 AND "deletedAt" IS NULL"#,
            entity_id_str,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::Project => sqlx::query_scalar!(
            r#"SELECT "parentId" FROM "Project" WHERE id = $1 AND "deletedAt" IS NULL"#,
            entity_id_str,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::Initiative => sqlx::query_scalar!(
            r#"SELECT "parentId" FROM "Project" WHERE initiative_id = $1 AND "deletedAt" IS NULL"#,
            entity_id,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::Database => sqlx::query_scalar!(
            r#"SELECT project_id FROM database_entities WHERE database_id = $1 AND trashed_at IS NULL"#,
            entity_id,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::Form => sqlx::query_scalar!(
            r#"SELECT project_id FROM forms WHERE id = $1 AND trashed_at IS NULL"#,
            entity_id,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::Chat => sqlx::query_scalar!(
            r#"SELECT "projectId" FROM "Chat" WHERE id = $1 AND "deletedAt" IS NULL"#,
            entity_id_str,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        EntityType::EmailThread => sqlx::query_scalar!(
            r#"SELECT project_id FROM email_threads WHERE id = $1"#,
            entity_id,
        )
        .fetch_optional(connection)
        .await?
        .flatten(),
        _ => None,
    };
    Ok(raw.and_then(|id| macro_uuid::string_to_uuid(&id).ok()))
}

async fn load_parent_summary(
    connection: &mut PgConnection,
    parent_id: Option<Uuid>,
) -> Result<(Option<Uuid>, Option<String>, Option<Uuid>), sqlx::Error> {
    let Some(parent_id) = parent_id else {
        return Ok((None, None, None));
    };
    let parent_str = parent_id.to_string();
    let row = sqlx::query!(
        r#"
        SELECT id, name, initiative_id
        FROM "Project"
        WHERE id = $1 AND "deletedAt" IS NULL
        "#,
        parent_str,
    )
    .fetch_optional(connection)
    .await?;
    Ok(match row {
        Some(row) => (
            macro_uuid::string_to_uuid(&row.id).ok(),
            Some(row.name),
            row.initiative_id,
        ),
        None => (None, None, None),
    })
}

/// Read the current access-inheritance state for an entity.
#[tracing::instrument(skip(pool), err)]
pub async fn get_inheritance_state(
    pool: &PgPool,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<AccessInheritanceState, sqlx::Error> {
    let mut conn = pool.acquire().await?;
    get_inheritance_state_on_conn(&mut conn, entity_id, entity_type).await
}

async fn get_inheritance_state_on_conn(
    connection: &mut PgConnection,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<AccessInheritanceState, sqlx::Error> {
    let disabled = is_inheritance_disabled(connection, entity_id, entity_type).await?;
    let parent_id = resolve_parent_container_id(connection, entity_id, entity_type).await?;
    let (parent_container_id, parent_container_name, parent_initiative_id) =
        load_parent_summary(connection, parent_id).await?;
    Ok(AccessInheritanceState {
        inherits_parent_access: !disabled,
        parent_container_id,
        parent_container_name,
        parent_initiative_id,
    })
}

/// Enable or disable parent-container access inheritance for `entity_id` inside an
/// existing transaction guarded by [`crate::team_share::acquire_guard`].
///
/// - Setting `inherit_parent_access = false` records the override and removes all
///   `entity_access` rows inherited from strict ancestors (across the entity's
///   non-overridden subtree when it is a container), while keeping direct grants
///   and the container's own contributions to its children intact.
/// - Setting `inherit_parent_access = true` removes the override and re-inherits
///   active ancestor grants (checked against scoped-agent sharing rules first).
/// - For a Project (`Initiative`) or its backing `"Project"` container, both sides
///   of the 1:1 pair are updated together so they never diverge.
#[tracing::instrument(skip(transaction), err)]
pub async fn set_inheritance(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &Uuid,
    entity_type: EntityType,
    inherit_parent_access: bool,
) -> Result<AccessInheritanceState, sqlx::Error> {
    if !supports_inheritance_override(entity_type) {
        return Err(sqlx::Error::InvalidArgument(format!(
            "entity type {entity_type:?} does not support access inheritance overrides"
        )));
    }

    // Resolve container pairing when targeting a Project or a backing folder.
    let container_id: Option<Uuid> = match entity_type {
        EntityType::Project => Some(*entity_id),
        EntityType::Initiative => {
            backing_project_id_for_initiative(transaction.as_mut(), entity_id).await?
        }
        _ => None,
    };
    let paired_initiative_id: Option<Uuid> = match entity_type {
        EntityType::Initiative => Some(*entity_id),
        EntityType::Project => initiative_id_for_project(transaction.as_mut(), entity_id).await?,
        _ => None,
    };

    let parent_id =
        resolve_parent_container_id(transaction.as_mut(), entity_id, entity_type).await?;

    if inherit_parent_access {
        // Re-enabling inheritance can widen access; refuse under scoped agent sessions.
        if let Some(parent_uuid) = parent_id {
            let ancestor_ids = walk_up_project_tree(transaction, &parent_uuid).await?;
            let sources = project_grant_sources(transaction, &ancestor_ids).await?;
            if !sources.is_empty() {
                if let Some(cid) = container_id {
                    let subtree = get_nested_project_entities(transaction, &cid).await?;
                    let filed: Vec<(Uuid, &str)> = subtree
                        .iter()
                        .filter_map(|item| {
                            let id = macro_uuid::string_to_uuid(&item.entity_id).ok()?;
                            Some((id, item.entity_type.as_str()))
                        })
                        .collect();
                    if !filed.is_empty() {
                        refuse_inherited_access(transaction.as_mut(), &filed, &sources).await?;
                    }
                } else {
                    refuse_inherited_access(
                        transaction.as_mut(),
                        &[(*entity_id, entity_type.as_ref())],
                        &sources,
                    )
                    .await?;
                }
            }
        }

        delete_override_row(transaction.as_mut(), entity_id, entity_type).await?;
        if let Some(cid) = container_id {
            delete_override_row(transaction.as_mut(), &cid, EntityType::Project).await?;
        }
        if let Some(init_id) = paired_initiative_id {
            delete_override_row(transaction.as_mut(), &init_id, EntityType::Initiative).await?;
        }

        if let Some(parent_uuid) = parent_id {
            if let Some(cid) = container_id {
                let ancestor_ids = walk_up_project_tree(transaction, &parent_uuid).await?;
                let sources = project_grant_sources(transaction, &ancestor_ids).await?;
                if !sources.is_empty() {
                    let subtree = get_nested_project_entities(transaction, &cid).await?;
                    insert_inherited_rows(transaction, &subtree, &sources).await?;
                }
            } else {
                inherit_project_grants(transaction, entity_id, entity_type, &parent_uuid).await?;
            }
        }
    } else {
        insert_override_row(transaction.as_mut(), entity_id, entity_type).await?;
        if let Some(cid) = container_id {
            insert_override_row(transaction.as_mut(), &cid, EntityType::Project).await?;
        }
        if let Some(init_id) = paired_initiative_id {
            insert_override_row(transaction.as_mut(), &init_id, EntityType::Initiative).await?;
        }

        if let Some(parent_uuid) = parent_id {
            let ancestor_ids: Vec<String> =
                walk_up_all_project_ancestors(transaction, &parent_uuid)
                    .await?
                    .into_iter()
                    .map(|id| id.to_string())
                    .collect();

            if !ancestor_ids.is_empty() {
                if let Some(cid) = container_id {
                    let subtree = get_nested_project_entities(transaction, &cid).await?;
                    let entity_ids: Vec<Uuid> = subtree
                        .iter()
                        .filter_map(|item| macro_uuid::string_to_uuid(&item.entity_id).ok())
                        .collect();
                    if !entity_ids.is_empty() {
                        sqlx::query!(
                            r#"
                            DELETE FROM entity_access
                            WHERE entity_id = ANY($1)
                              AND granted_from_project_id = ANY($2)
                            "#,
                            &entity_ids,
                            &ancestor_ids,
                        )
                        .execute(transaction.as_mut())
                        .await?;
                    }
                } else {
                    sqlx::query!(
                        r#"
                        DELETE FROM entity_access
                        WHERE entity_id = $1
                          AND entity_type = $2
                          AND granted_from_project_id = ANY($3)
                        "#,
                        entity_id,
                        entity_type.as_ref(),
                        &ancestor_ids,
                    )
                    .execute(transaction.as_mut())
                    .await?;
                }
            }
        }
    }

    get_inheritance_state_on_conn(transaction.as_mut(), entity_id, entity_type).await
}

async fn insert_override_row(
    connection: &mut PgConnection,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        INSERT INTO entity_access_inheritance_override (entity_id, entity_type)
        VALUES ($1, $2)
        ON CONFLICT (entity_id, entity_type) DO NOTHING
        "#,
        entity_id,
        entity_type.as_ref(),
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn delete_override_row(
    connection: &mut PgConnection,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM entity_access_inheritance_override
        WHERE entity_id = $1
          AND entity_type = $2
        "#,
        entity_id,
        entity_type.as_ref(),
    )
    .execute(connection)
    .await?;
    Ok(())
}

/// Remove any inheritance override row for a deleted entity.
#[tracing::instrument(skip(transaction), err)]
pub async fn delete_inheritance_override(
    transaction: &mut Transaction<'_, Postgres>,
    entity_id: &Uuid,
    entity_type: EntityType,
) -> Result<(), sqlx::Error> {
    delete_override_row(transaction.as_mut(), entity_id, entity_type).await
}

const INHERITED_CHUNK_SIZE: usize = 8_192;

async fn insert_inherited_rows(
    transaction: &mut Transaction<'_, Postgres>,
    entities: &[crate::SimpleEntity],
    sources: &[crate::project_grants::ProjectGrantSource],
) -> Result<(), sqlx::Error> {
    let rows: Vec<_> = entities
        .iter()
        .filter_map(|entity| {
            macro_uuid::string_to_uuid(&entity.entity_id)
                .ok()
                .map(|id| (id, entity.entity_type.as_str()))
        })
        .flat_map(|(entity_id, entity_type)| {
            sources
                .iter()
                .map(move |source| (entity_id, entity_type, source))
        })
        .collect();
    for chunk in rows.chunks(INHERITED_CHUNK_SIZE) {
        let mut qb: QueryBuilder<Postgres> = QueryBuilder::new(
            "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level, granted_from_project_id) ",
        );
        qb.push_values(chunk, |mut b, (entity_id, entity_type, source)| {
            b.push_bind(*entity_id)
                .push_bind(*entity_type)
                .push_bind(&source.source_id)
                .push_bind(source.source_type)
                .push_bind(crate::sql_types::AccessLevel::from(source.access_level))
                .push_bind(source.project_id.to_string());
        });
        qb.push(" ON CONFLICT DO NOTHING");
        qb.build().execute(transaction.as_mut()).await?;
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::{
        AccessLevel, EntityAccessSourceType, direct_share, insert_entity_access_row,
        project_grants::inherit_project_grants,
    };
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use macro_user_id::user_id::MacroUserIdStr;

    const OWNER: &str = "macro|inheritance-owner@example.com";
    const GUEST_1: &str = "macro|guest-one@external.test";
    const GUEST_2: &str = "macro|guest-two@external.test";
    const INTERNAL_USER: &str = "macro|internal-team@example.com";

    async fn has_access(
        pool: &PgPool,
        entity_id: Uuid,
        entity_type: &str,
        source_id: &str,
    ) -> bool {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1
                FROM entity_access
                WHERE entity_id = $1
                  AND entity_type = $2
                  AND source_id = $3
            ) AS "exists!"
            "#,
            entity_id,
            entity_type,
            source_id,
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn restricted_subfolder_blocks_parent_grants_but_keeps_own_grants_flowing(pool: PgPool) {
        let project_folder = Uuid::now_v7();
        let internal_sub = Uuid::now_v7();
        let shared_doc = Uuid::now_v7();
        let secret_doc = Uuid::now_v7();
        let later_secret_doc = Uuid::now_v7();

        sqlx::query!(
            r#"
            INSERT INTO "Project" (id, name, "userId", "parentId", "createdAt", "updatedAt")
            VALUES
                ($1, 'External Client Project', $3, NULL, NOW(), NOW()),
                ($2, 'Internal Notes', $3, $1, NOW(), NOW())
            "#,
            project_folder.to_string(),
            internal_sub.to_string(),
            OWNER,
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query!(
            r#"
            INSERT INTO "Document" (id, name, owner, "projectId", "createdAt", "updatedAt")
            VALUES
                ($1, 'Public Brief', $4, $3, NOW(), NOW()),
                ($2, 'Internal Pricing', $4, $5, NOW(), NOW())
            "#,
            shared_doc.to_string(),
            secret_doc.to_string(),
            project_folder.to_string(),
            OWNER,
            internal_sub.to_string(),
        )
        .execute(&pool)
        .await
        .unwrap();

        // Share the outer project folder with GUEST_1 and propagate to children.
        let mut tx = pool.begin().await.unwrap();
        direct_share::set(
            &mut tx,
            &project_folder,
            EntityType::Project,
            &MacroUserIdStr::parse_from_str(GUEST_1).unwrap(),
            Some(AccessLevel::Edit),
            true,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        assert!(has_access(&pool, shared_doc, "document", GUEST_1).await);
        assert!(has_access(&pool, internal_sub, "project", GUEST_1).await);
        assert!(has_access(&pool, secret_doc, "document", GUEST_1).await);

        // Restrict `Internal Notes` subfolder so it stops inheriting from `External Client Project`.
        let mut tx = pool.begin().await.unwrap();
        let state = set_inheritance(&mut tx, &internal_sub, EntityType::Project, false)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert!(!state.inherits_parent_access);
        assert_eq!(state.parent_container_id, Some(project_folder));
        assert_eq!(
            state.parent_container_name.as_deref(),
            Some("External Client Project")
        );

        // GUEST_1 keeps Public Brief, loses Internal Notes + Internal Pricing.
        assert!(has_access(&pool, shared_doc, "document", GUEST_1).await);
        assert!(!has_access(&pool, internal_sub, "project", GUEST_1).await);
        assert!(!has_access(&pool, secret_doc, "document", GUEST_1).await);

        // Sharing the outer project with a 2nd external guest must NEVER leak into `Internal Notes`.
        let mut tx = pool.begin().await.unwrap();
        direct_share::set(
            &mut tx,
            &project_folder,
            EntityType::Project,
            &MacroUserIdStr::parse_from_str(GUEST_2).unwrap(),
            Some(AccessLevel::View),
            true,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        assert!(has_access(&pool, shared_doc, "document", GUEST_2).await);
        assert!(!has_access(&pool, internal_sub, "project", GUEST_2).await);
        assert!(!has_access(&pool, secret_doc, "document", GUEST_2).await);

        // Sharing `Internal Notes` directly with INTERNAL_USER propagates to `secret_doc` AND
        // to any new document filed into `Internal Notes`, while still blocking GUEST_1/GUEST_2!
        let mut tx = pool.begin().await.unwrap();
        direct_share::set(
            &mut tx,
            &internal_sub,
            EntityType::Project,
            &MacroUserIdStr::parse_from_str(INTERNAL_USER).unwrap(),
            Some(AccessLevel::Edit),
            true,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        assert!(has_access(&pool, internal_sub, "project", INTERNAL_USER).await);
        assert!(has_access(&pool, secret_doc, "document", INTERNAL_USER).await);

        sqlx::query!(
            r#"
            INSERT INTO "Document" (id, name, owner, "projectId", "createdAt", "updatedAt")
            VALUES ($1, 'Q4 Margin Sheet', $2, $3, NOW(), NOW())
            "#,
            later_secret_doc.to_string(),
            OWNER,
            internal_sub.to_string(),
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut tx = pool.begin().await.unwrap();
        inherit_project_grants(
            &mut tx,
            &later_secret_doc,
            EntityType::Document,
            &internal_sub,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        assert!(has_access(&pool, later_secret_doc, "document", INTERNAL_USER).await);
        assert!(!has_access(&pool, later_secret_doc, "document", GUEST_1).await);
        assert!(!has_access(&pool, later_secret_doc, "document", GUEST_2).await);

        // Re-enabling inheritance restores both GUEST_1 and GUEST_2 across the subfolder.
        let mut tx = pool.begin().await.unwrap();
        let restored = set_inheritance(&mut tx, &internal_sub, EntityType::Project, true)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert!(restored.inherits_parent_access);
        assert!(has_access(&pool, internal_sub, "project", GUEST_1).await);
        assert!(has_access(&pool, secret_doc, "document", GUEST_2).await);
        assert!(has_access(&pool, later_secret_doc, "document", GUEST_1).await);
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn initiative_direct_share_mirrors_backing_folder_and_propagates_without_self_grant(
        pool: PgPool,
    ) {
        let init_id = Uuid::now_v7();
        let backing_id = Uuid::now_v7();
        let doc_id = Uuid::now_v7();

        let sp_id = sqlx::query_scalar!(
            r#"INSERT INTO "SharePermission" ("createdAt", "updatedAt") VALUES (NOW(), NOW()) RETURNING id"#
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let owner_mu_id = Uuid::now_v7();
        let owner_email = OWNER.trim_start_matches("macro|");
        sqlx::query!(
            r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $2) ON CONFLICT DO NOTHING"#,
            owner_mu_id,
            OWNER,
            owner_email,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"#,
            OWNER,
            owner_email,
            owner_mu_id,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"INSERT INTO initiative (id, name, owner_user_id, share_permission_id) VALUES ($1, 'Website', $2, $3)"#,
            init_id,
            OWNER,
            sp_id,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO "Project" (id, name, "userId", "parentId", initiative_id, "createdAt", "updatedAt")
            VALUES ($1, 'Website', $2, NULL, $3, NOW(), NOW())
            "#,
            backing_id.to_string(),
            OWNER,
            init_id,
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!(
            r#"
            INSERT INTO "Document" (id, name, owner, "projectId", "createdAt", "updatedAt")
            VALUES ($1, 'Design Brief', $2, $3, NOW(), NOW())
            "#,
            doc_id.to_string(),
            OWNER,
            backing_id.to_string(),
        )
        .execute(&pool)
        .await
        .unwrap();

        let mut tx = pool.begin().await.unwrap();
        insert_entity_access_row(
            &mut tx,
            &init_id,
            EntityType::Initiative,
            OWNER,
            EntityAccessSourceType::User,
            AccessLevel::Owner,
        )
        .await
        .unwrap();
        direct_share::set(
            &mut tx,
            &init_id,
            EntityType::Initiative,
            &MacroUserIdStr::parse_from_str(GUEST_1).unwrap(),
            Some(AccessLevel::View),
            true,
        )
        .await
        .unwrap();
        tx.commit().await.unwrap();

        assert!(has_access(&pool, init_id, "initiative", GUEST_1).await);
        assert!(has_access(&pool, backing_id, "project", GUEST_1).await);
        assert!(has_access(&pool, doc_id, "document", GUEST_1).await);

        // Crucially, the initiative must NOT receive a redundant inherited row from its own backing folder.
        let redundant_self_grant: i64 = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM entity_access
            WHERE entity_id = $1
              AND entity_type = 'initiative'
              AND granted_from_project_id = $2
            "#,
            init_id,
            backing_id.to_string(),
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(redundant_self_grant, 0);
    }
}
