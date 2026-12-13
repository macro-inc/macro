//! PostgreSQL storage for editing personal and team Status catalogs.

#[cfg(test)]
mod test;

use properties_core::status_options::{
    MAX_CUSTOM_STATUSES, StatusCatalog, StatusOptionsRepository, StatusWriteOutcome,
};
use properties_types::db;
use properties_types::service::property_option::PropertyOption;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use system_properties_core::model::{StatusCategory, SystemPropertyKey};
use uuid::Uuid;

use std::collections::HashMap;

use super::query_error::{OPTION_VALUE_INDEXES, violates_unique};
use super::status_catalogs::{BUILT_IN_STATUSES, switch_catalog};

/// Stores catalog statuses as `property_options` rows of the Status
/// definition, owned by a user or a team.
#[derive(Clone)]
pub struct PgStatusOptionsRepository {
    pool: PgPool,
}

impl PgStatusOptionsRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

/// The owner columns of a catalog's options.
fn owner(user: &str, catalog: StatusCatalog) -> (Option<&str>, Option<Uuid>) {
    match catalog {
        StatusCatalog::Personal => (Some(user), None),
        StatusCatalog::Team(team_id) => (None, Some(team_id)),
    }
}

/// A transaction holding the catalog's lock, so counts and "last in its
/// group" checks hold until commit.
async fn lock_catalog(
    pool: &PgPool,
    user: &str,
    catalog: StatusCatalog,
) -> anyhow::Result<Transaction<'static, Postgres>> {
    let mut transaction = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    sqlx::query!("SET LOCAL lock_timeout = '2s'")
        .execute(&mut *transaction)
        .await?;
    let key = match catalog {
        StatusCatalog::Personal => format!("status_catalog:user:{user}"),
        StatusCatalog::Team(team_id) => format!("status_catalog:team:{team_id}"),
    };
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
        .execute(&mut *transaction)
        .await?;
    Ok(transaction)
}

/// Each built-in among `ids` with the catalog's copy of it, switching the
/// catalog first if this is its first edit of a built-in. Empty when no id is
/// a built-in. The caller holds the catalog's lock.
async fn copies_for(
    connection: &mut PgConnection,
    user: &str,
    catalog: StatusCatalog,
    ids: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, Uuid>> {
    if !ids.iter().any(|id| BUILT_IN_STATUSES.contains(id)) {
        return Ok(HashMap::new());
    }
    let (owner_user_id, owner_team_id) = owner(user, catalog);
    let copies = switch_catalog(connection, owner_user_id, owner_team_id).await?;
    tracing::Span::current().record("switched", true);
    Ok(copies)
}

/// The catalog's own id for `option_id`: its copy, for a built-in.
async fn own_id(
    connection: &mut PgConnection,
    user: &str,
    catalog: StatusCatalog,
    option_id: Uuid,
) -> anyhow::Result<Uuid> {
    let copies = copies_for(connection, user, catalog, &[option_id]).await?;
    Ok(copies.get(&option_id).copied().unwrap_or(option_id))
}

/// A Status option of the catalog, archived or not.
async fn catalog_option(
    connection: &mut PgConnection,
    user: &str,
    catalog: StatusCatalog,
    option_id: Uuid,
) -> anyhow::Result<Option<PropertyOption>> {
    let (owner_user_id, owner_team_id) = owner(user, catalog);
    let row = sqlx::query_as!(
        db::PropertyOption,
        r#"
        SELECT id, property_definition_id, display_order, number_value, string_value,
            color, option_group, owner_user_id, owner_team_id, source_option_id,
            archived_at, created_at, updated_at
        FROM property_options
        WHERE id = $1
            AND property_definition_id = $2
            AND owner_user_id IS NOT DISTINCT FROM $3
            AND owner_team_id IS NOT DISTINCT FROM $4
        "#,
        option_id,
        SystemPropertyKey::STATUS_UUID,
        owner_user_id,
        owner_team_id,
    )
    .fetch_optional(&mut *connection)
    .await?;
    Ok(row.map(TryInto::try_into).transpose()?)
}

impl StatusOptionsRepository for PgStatusOptionsRepository {
    #[tracing::instrument(name = "tasks.statuses.can_edit", skip_all, err)]
    async fn can_edit(&self, user: &str, catalog: StatusCatalog) -> anyhow::Result<bool> {
        let StatusCatalog::Team(team_id) = catalog else {
            return Ok(true);
        };
        let admin = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM team t
                WHERE t.id = $2
                    AND (t.owner_id = $1 OR EXISTS (
                        SELECT 1 FROM team_user tu
                        WHERE tu.user_id = $1 AND tu.team_id = t.id
                            AND tu.team_role IN ('owner', 'admin')))
            ) AS "admin!"
            "#,
            user,
            team_id,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(admin)
    }

    #[tracing::instrument(name = "tasks.statuses.catalog_of", skip_all, err)]
    async fn catalog_of(
        &self,
        user: &str,
        option_id: Uuid,
    ) -> anyhow::Result<Option<StatusCatalog>> {
        // Another team's status reads as missing, not forbidden.
        let row = sqlx::query!(
            r#"
            SELECT option.owner_user_id, option.owner_team_id
            FROM property_options option
            WHERE option.id = $1
                AND option.property_definition_id = $2
                AND (option.owner_team_id IS NULL OR EXISTS (
                    SELECT 1 FROM team t
                    WHERE t.id = option.owner_team_id
                        AND (t.owner_id = $3 OR EXISTS (
                            SELECT 1 FROM team_user tu
                            WHERE tu.team_id = t.id AND tu.user_id = $3))))
            "#,
            option_id,
            SystemPropertyKey::STATUS_UUID,
            user,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(
            row.and_then(|row| match (row.owner_user_id, row.owner_team_id) {
                (Some(owner), _) if owner == user => Some(StatusCatalog::Personal),
                (None, Some(team_id)) => Some(StatusCatalog::Team(team_id)),
                _ => None,
            }),
        )
    }

    async fn is_built_in(&self, option_id: Uuid) -> anyhow::Result<bool> {
        Ok(BUILT_IN_STATUSES.contains(&option_id))
    }

    #[tracing::instrument(name = "tasks.statuses.persist_create", skip_all, err)]
    async fn create(
        &self,
        user: &str,
        catalog: StatusCatalog,
        id: Uuid,
        name: &str,
        group: StatusCategory,
        color: Option<&str>,
    ) -> anyhow::Result<StatusWriteOutcome> {
        let mut transaction = lock_catalog(&self.pool, user, catalog).await?;

        // A retried create finds the status it made.
        let taken = sqlx::query_scalar!("SELECT id FROM property_options WHERE id = $1", id)
            .fetch_optional(&mut *transaction)
            .await?;
        if taken.is_some() {
            return Ok(
                match catalog_option(&mut transaction, user, catalog, id).await? {
                    Some(option) => StatusWriteOutcome::Done(option),
                    None => StatusWriteOutcome::IdTaken,
                },
            );
        }

        let (owner_user_id, owner_team_id) = owner(user, catalog);
        let custom = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM property_options
            WHERE property_definition_id = $1
                AND COALESCE(owner_user_id, '') = COALESCE($2, '')
                AND COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid)
                AND source_option_id IS NULL
                AND archived_at IS NULL
            "#,
            SystemPropertyKey::STATUS_UUID,
            owner_user_id,
            owner_team_id,
        )
        .fetch_one(&mut *transaction)
        .await?;
        if custom >= MAX_CUSTOM_STATUSES {
            return Ok(StatusWriteOutcome::LimitReached);
        }

        // New statuses go last in the catalog's order.
        let inserted = sqlx::query_as!(
            db::PropertyOption,
            r#"
            INSERT INTO property_options (
                id, property_definition_id, display_order, string_value, color,
                option_group, owner_user_id, owner_team_id
            )
            SELECT $1, $2, COALESCE(MAX(display_order) + 1, 0), $3, $4, $5, $6, $7
            FROM property_options
            WHERE property_definition_id = $2
                AND COALESCE(owner_user_id, '') = COALESCE($6, '')
                AND COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = COALESCE($7, '00000000-0000-0000-0000-000000000000'::uuid)
            RETURNING id, property_definition_id, display_order, number_value, string_value,
                color, option_group, owner_user_id, owner_team_id, source_option_id,
                archived_at, created_at, updated_at
            "#,
            id,
            SystemPropertyKey::STATUS_UUID,
            name,
            color,
            group.as_group(),
            owner_user_id,
            owner_team_id,
        )
        .fetch_one(&mut *transaction)
        .await;
        let option = match inserted {
            Ok(row) => row.try_into()?,
            Err(error) if violates_unique(&error, &OPTION_VALUE_INDEXES) => {
                return Ok(StatusWriteOutcome::DuplicateName);
            }
            Err(error) => return Err(error.into()),
        };
        transaction.commit().await?;
        Ok(StatusWriteOutcome::Done(option))
    }

    #[tracing::instrument(
        name = "tasks.statuses.persist_update",
        skip_all,
        fields(switched = tracing::field::Empty),
        err
    )]
    async fn update(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_id: Uuid,
        name: Option<&str>,
        color: Option<&str>,
    ) -> anyhow::Result<StatusWriteOutcome> {
        let mut transaction = lock_catalog(&self.pool, user, catalog).await?;
        let option_id = own_id(&mut transaction, user, catalog, option_id).await?;
        let (owner_user_id, owner_team_id) = owner(user, catalog);
        let updated = sqlx::query_as!(
            db::PropertyOption,
            r#"
            UPDATE property_options
            SET string_value = COALESCE($5, string_value),
                color = CASE WHEN $6::text IS NULL THEN color ELSE NULLIF($6, '') END,
                updated_at = NOW()
            WHERE id = $1
                AND property_definition_id = $2
                AND owner_user_id IS NOT DISTINCT FROM $3
                AND owner_team_id IS NOT DISTINCT FROM $4
                AND archived_at IS NULL
            RETURNING id, property_definition_id, display_order, number_value, string_value,
                color, option_group, owner_user_id, owner_team_id, source_option_id,
                archived_at, created_at, updated_at
            "#,
            option_id,
            SystemPropertyKey::STATUS_UUID,
            owner_user_id,
            owner_team_id,
            name,
            color,
        )
        .fetch_optional(&mut *transaction)
        .await;
        let outcome = match updated {
            Ok(Some(row)) => StatusWriteOutcome::Done(row.try_into()?),
            Ok(None) => StatusWriteOutcome::NotFound,
            // The failed statement aborts the transaction, switch included.
            Err(error) if violates_unique(&error, &OPTION_VALUE_INDEXES) => {
                return Ok(StatusWriteOutcome::DuplicateName);
            }
            Err(error) => return Err(error.into()),
        };
        transaction.commit().await?;
        Ok(outcome)
    }

    #[tracing::instrument(name = "tasks.statuses.persist_order", skip_all, fields(count = option_ids.len(), switched = tracing::field::Empty), err)]
    async fn reorder(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_ids: &[Uuid],
    ) -> anyhow::Result<bool> {
        let mut transaction = lock_catalog(&self.pool, user, catalog).await?;
        let copies = copies_for(&mut transaction, user, catalog, option_ids).await?;
        let option_ids: Vec<Uuid> = option_ids
            .iter()
            .map(|id| copies.get(id).copied().unwrap_or(*id))
            .collect();
        let option_ids = option_ids.as_slice();
        let (owner_user_id, owner_team_id) = owner(user, catalog);
        // The list names every active status, so no two share a position.
        let active = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!"
            FROM property_options
            WHERE property_definition_id = $1
                AND COALESCE(owner_user_id, '') = COALESCE($2, '')
                AND COALESCE(owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = COALESCE($3, '00000000-0000-0000-0000-000000000000'::uuid)
                AND archived_at IS NULL
            "#,
            SystemPropertyKey::STATUS_UUID,
            owner_user_id,
            owner_team_id,
        )
        .fetch_one(&mut *transaction)
        .await?;
        if usize::try_from(active).ok() != Some(option_ids.len()) {
            return Ok(false);
        }
        let moved = sqlx::query!(
            r#"
            UPDATE property_options option
            SET display_order = listed.position - 1, updated_at = NOW()
            FROM unnest($1::uuid[]) WITH ORDINALITY AS listed(id, position)
            WHERE option.id = listed.id
                AND option.property_definition_id = $2
                AND option.owner_user_id IS NOT DISTINCT FROM $3
                AND option.owner_team_id IS NOT DISTINCT FROM $4
                AND option.archived_at IS NULL
            "#,
            option_ids,
            SystemPropertyKey::STATUS_UUID,
            owner_user_id,
            owner_team_id,
        )
        .execute(&mut *transaction)
        .await?
        .rows_affected();
        // A foreign, archived or repeated id moves nothing.
        if usize::try_from(moved).ok() != Some(option_ids.len()) {
            return Ok(false);
        }
        transaction.commit().await?;
        Ok(true)
    }

    #[tracing::instrument(
        name = "tasks.statuses.persist_archive",
        skip_all,
        fields(switched = tracing::field::Empty),
        err
    )]
    async fn archive(
        &self,
        user: &str,
        catalog: StatusCatalog,
        option_id: Uuid,
    ) -> anyhow::Result<StatusWriteOutcome> {
        let mut transaction = lock_catalog(&self.pool, user, catalog).await?;
        let option_id = own_id(&mut transaction, user, catalog, option_id).await?;
        let (owner_user_id, owner_team_id) = owner(user, catalog);
        // Writers that name a built-in fall back to the first active status of
        // its group, so a catalog keeps an unstarted and a completed one.
        let archived = sqlx::query_as!(
            db::PropertyOption,
            r#"
            UPDATE property_options option
            SET archived_at = NOW(), updated_at = NOW()
            WHERE option.id = $1
                AND option.property_definition_id = $2
                AND option.owner_user_id IS NOT DISTINCT FROM $3
                AND option.owner_team_id IS NOT DISTINCT FROM $4
                AND option.archived_at IS NULL
                AND (
                    option.option_group NOT IN ('unstarted', 'completed')
                    OR EXISTS (
                        SELECT 1 FROM property_options other
                        WHERE other.property_definition_id = $2
                            AND COALESCE(other.owner_user_id, '') = COALESCE($3, '')
                            AND COALESCE(other.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                                = COALESCE($4, '00000000-0000-0000-0000-000000000000'::uuid)
                            AND other.option_group = option.option_group
                            AND other.archived_at IS NULL
                            AND other.id <> option.id
                    )
                )
            RETURNING id, property_definition_id, display_order, number_value, string_value,
                color, option_group, owner_user_id, owner_team_id, source_option_id,
                archived_at, created_at, updated_at
            "#,
            option_id,
            SystemPropertyKey::STATUS_UUID,
            owner_user_id,
            owner_team_id,
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let outcome = match archived {
            Some(row) => StatusWriteOutcome::Done(row.try_into()?),
            None => match catalog_option(&mut transaction, user, catalog, option_id).await? {
                Some(option) if option.archived => StatusWriteOutcome::Done(option),
                Some(_) => StatusWriteOutcome::LastInGroup,
                None => StatusWriteOutcome::NotFound,
            },
        };
        transaction.commit().await?;
        Ok(outcome)
    }
}
