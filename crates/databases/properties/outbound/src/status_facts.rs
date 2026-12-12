//! The facts a Status value stores next to it (`entity_properties`
//! `status_option_group`, `status_source_option_id`): its selected option's
//! group and the built-in it was copied from. Readers match them as plain
//! columns, so every statement that writes a Status value sets them too.
//!
//! Status is single-select: the facts are the first selected option's, and
//! empty when the value selects none or the option is gone.
//!
//! Also the Status option a write stores on a task: the task catalog's own
//! option for a system option or another catalog's ([`task_catalog_status_option`]).

use properties_types::service::property_option::PropertyOption;
use properties_types::{EntityType, db};
use sqlx::{PgConnection, PgExecutor};
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;

/// The stored facts of one Status value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StatusFacts {
    /// The selected option's group (`completed`, `canceled`, ...).
    pub group: Option<String>,
    /// The system option the selected option was copied from.
    pub source_option_id: Option<Uuid>,
}

impl StatusFacts {
    /// The facts of a Status value selecting `option`.
    pub fn of(option: &PropertyOption) -> Self {
        Self {
            group: option.group.clone(),
            source_option_id: option.source_option_id,
        }
    }
}

/// The option a stored select value selects first, if any.
pub fn first_selected_option(value: &serde_json::Value) -> Option<Uuid> {
    value
        .get("value")?
        .as_array()?
        .first()?
        .as_str()?
        .parse()
        .ok()
}

/// The facts of each of `values`, in order, for values of
/// `property_definition_id`. Any definition but Status stores none, so it
/// reads nothing.
pub async fn status_facts<'v>(
    executor: impl PgExecutor<'_>,
    property_definition_id: Uuid,
    values: impl IntoIterator<Item = Option<&'v serde_json::Value>>,
) -> Result<Vec<StatusFacts>, sqlx::Error> {
    let selected: Vec<Option<Uuid>> = values
        .into_iter()
        .map(|value| {
            (property_definition_id == SystemPropertyKey::STATUS_UUID)
                .then(|| value.and_then(first_selected_option))
                .flatten()
        })
        .collect();
    let ids: Vec<Uuid> = selected.iter().flatten().copied().collect();
    if ids.is_empty() {
        return Ok(vec![StatusFacts::default(); selected.len()]);
    }
    let options = sqlx::query!(
        r#"
        SELECT id, option_group, source_option_id
        FROM property_options
        WHERE id = ANY($1) AND property_definition_id = $2
        "#,
        &ids,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_all(executor)
    .await?;
    Ok(selected
        .into_iter()
        .map(|id| {
            id.and_then(|id| options.iter().find(|option| option.id == id))
                .map(|option| StatusFacts {
                    group: option.option_group.clone(),
                    source_option_id: option.source_option_id,
                })
                .unwrap_or_default()
        })
        .collect())
}

/// The facts of one value of `property_definition_id`.
pub async fn status_facts_of(
    executor: impl PgExecutor<'_>,
    property_definition_id: Uuid,
    value: Option<&serde_json::Value>,
) -> Result<StatusFacts, sqlx::Error> {
    Ok(status_facts(executor, property_definition_id, [value])
        .await?
        .pop()
        .unwrap_or_default())
}

/// Rewrite the stored facts of the Status values with these row ids from
/// their current values, for a statement that changed the values in SQL (an
/// option's removal). Runs in the caller's transaction, after that statement.
pub async fn refresh_status_facts(
    conn: &mut PgConnection,
    entity_property_ids: &[Uuid],
) -> Result<(), sqlx::Error> {
    if entity_property_ids.is_empty() {
        return Ok(());
    }
    let rows = sqlx::query!(
        r#"
        SELECT id, values AS "values: serde_json::Value"
        FROM entity_properties
        WHERE id = ANY($1) AND property_definition_id = $2
        "#,
        entity_property_ids,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_all(&mut *conn)
    .await?;
    let facts = status_facts(
        &mut *conn,
        SystemPropertyKey::STATUS_UUID,
        rows.iter().map(|row| row.values.as_ref()),
    )
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let (groups, sources) = columns(&facts);
    sqlx::query!(
        r#"
        UPDATE entity_properties ep
        SET status_option_group = fact.option_group,
            status_source_option_id = fact.source_option_id
        FROM UNNEST($1::uuid[], $2::text[], $3::uuid[])
            AS fact(id, option_group, source_option_id)
        WHERE ep.id = fact.id
          AND (ep.status_option_group, ep.status_source_option_id)
              IS DISTINCT FROM (fact.option_group, fact.source_option_id)
        "#,
        &ids,
        &groups as &[Option<String>],
        &sources as &[Option<Uuid>],
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Rewrite the stored facts of every Status value holding `option_id`, after
/// its group or source changed. Runs in the caller's transaction, after the
/// option's update. Finds the values through the Status value index.
pub async fn refresh_option_status_facts(
    conn: &mut PgConnection,
    option_id: Uuid,
) -> Result<(), sqlx::Error> {
    // The Status id is a literal so a generic plan can still use the partial
    // Status value index.
    let ids = sqlx::query_scalar!(
        r#"
        SELECT id FROM entity_properties
        WHERE property_definition_id = '00000001-0000-0000-0000-000000000002'
          AND values->'value' ? $1
        "#,
        option_id.to_string(),
    )
    .fetch_all(&mut *conn)
    .await?;
    refresh_status_facts(conn, &ids).await
}

/// Facts split into the two column arrays a statement binds.
pub fn columns(facts: &[StatusFacts]) -> (Vec<Option<String>>, Vec<Option<Uuid>>) {
    facts
        .iter()
        .map(|fact| (fact.group.clone(), fact.source_option_id))
        .unzip()
}

/// The Status option a write stores on a task when given `option_id`: the
/// task catalog's own option for a system option (the deprecated legacy
/// writers, `system_properties_core::legacy_status_write`) or another
/// catalog's (a template captured elsewhere), else `option_id`'s own row.
///
/// The pick, in order: the task catalog's active option that is, or was copied
/// from, the requested option's built-in; the catalog's first active option in
/// display order with the requested group; then the same two in the system catalog,
/// for a catalog without the status. A task created in the same transaction
/// has no binding yet; its initial scope stands in. Every lookup seeks an
/// owner key (`unique_property_options_source_per_owner`,
/// `idx_property_options_definition_owner`), so the cost does not grow with
/// the number of catalogs.
#[tracing::instrument(skip(conn), err)]
pub async fn task_catalog_status_option(
    conn: &mut PgConnection,
    task_id: &str,
    option_id: Uuid,
) -> Result<PropertyOption, sqlx::Error> {
    let requested = option_row(&mut *conn, option_id).await?;
    let Some(group) = requested.option_group.clone() else {
        return converted(requested);
    };
    let Some(catalog) = task_catalog(&mut *conn, task_id).await? else {
        return converted(requested);
    };
    let requested_owner = (
        requested.owner_user_id.clone().unwrap_or_default(),
        requested.owner_team_id.unwrap_or(Uuid::nil()),
    );
    if requested_owner == catalog {
        return converted(requested);
    }
    let built_in = requested.source_option_id.unwrap_or(requested.id);
    let pick = sqlx::query_scalar!(
        r#"
        SELECT pick.id AS "id!"
        FROM (VALUES (0, $4::text, $5::uuid), (1, '', '00000000-0000-0000-0000-000000000000'::uuid))
            AS catalog(rank, owner_user, owner_team)
        CROSS JOIN LATERAL (
            SELECT 0 AS exact, own.id, own.display_order
            FROM property_options own
            WHERE own.id = $1
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
                AND own.archived_at IS NULL
            UNION ALL
            SELECT 0, own.id, own.display_order
            FROM property_options own
            WHERE own.source_option_id = $1
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
                AND own.archived_at IS NULL
            UNION ALL
            (SELECT 1, own.id, own.display_order
            FROM property_options own
            WHERE own.property_definition_id = $2
                AND COALESCE(own.owner_user_id, '') = catalog.owner_user
                AND COALESCE(own.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                    = catalog.owner_team
                AND own.archived_at IS NULL
                AND own.option_group = $3
            ORDER BY own.display_order, own.id
            LIMIT 1)
        ) pick
        ORDER BY catalog.rank, pick.exact, pick.display_order, pick.id
        LIMIT 1
        "#,
        built_in,
        requested.property_definition_id,
        group,
        catalog.0,
        catalog.1,
    )
    .fetch_optional(&mut *conn)
    .await?;
    match pick {
        Some(id) if id != requested.id => converted(option_row(conn, id).await?),
        _ => converted(requested),
    }
}

/// The option of a task's catalog a writer means by a Status `name` (the agent
/// task-status tool, imports, the document task adapter), `None` when no
/// active option has it. Names match case-insensitively, a space and an
/// underscore alike, among the task catalog's options and the system ones.
/// The pick, in order: an option in the category of the built-in with that
/// name, so a renamed built-in's name keeps its category; the catalog's own
/// over a system option; the exact spelling; display order. A system option
/// then maps to the task catalog's own, as [`task_catalog_status_option`].
#[tracing::instrument(skip(conn), err)]
pub async fn task_catalog_status_option_by_name(
    conn: &mut PgConnection,
    task_id: &str,
    name: &str,
) -> Result<Option<PropertyOption>, sqlx::Error> {
    // A task without a catalog reads the system options alone.
    let (owner_user, owner_team) = task_catalog(&mut *conn, task_id).await?.unwrap_or_default();
    let named = sqlx::query!(
        r#"
        WITH built_in AS (
            SELECT option.option_group
            FROM property_options option
            WHERE option.property_definition_id = $1
                AND option.owner_user_id IS NULL AND option.owner_team_id IS NULL
                AND lower(replace(option.string_value, ' ', '_'))
                    = lower(replace($4, ' ', '_'))
            LIMIT 1
        )
        SELECT option.id,
            option.owner_user_id IS NULL AND option.owner_team_id IS NULL AS "system!"
        FROM property_options option
        LEFT JOIN built_in ON TRUE
        -- The system catalog and the task's own, as
        -- idx_property_options_definition_owner serves them.
        WHERE option.property_definition_id = $1
            AND COALESCE(option.owner_user_id, '') = ANY(ARRAY['', $2::text])
            AND COALESCE(option.owner_team_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = ANY(ARRAY['00000000-0000-0000-0000-000000000000'::uuid, $3::uuid])
            AND option.archived_at IS NULL
            AND lower(replace(option.string_value, ' ', '_'))
                = lower(replace($4, ' ', '_'))
        ORDER BY option.option_group = built_in.option_group IS NOT FALSE DESC,
            option.owner_user_id IS NULL AND option.owner_team_id IS NULL,
            option.string_value = $4 DESC,
            option.display_order, option.id
        LIMIT 1
        "#,
        SystemPropertyKey::STATUS_UUID,
        owner_user,
        owner_team,
        name,
    )
    .fetch_optional(&mut *conn)
    .await?;
    match named {
        None => Ok(None),
        Some(named) if named.system => task_catalog_status_option(conn, task_id, named.id)
            .await
            .map(Some),
        Some(named) => converted(option_row(conn, named.id).await?).map(Some),
    }
}

/// The task's catalog owner key in the option indexes' form (`''` and the nil
/// team for none): its binding, or for a task bound later in its creating
/// transaction, its initial scope. `None` for a task with neither.
async fn task_catalog(
    conn: &mut PgConnection,
    task_id: &str,
) -> Result<Option<(String, Uuid)>, sqlx::Error> {
    let scope = sqlx::query!(
        r#"
        SELECT scope_kind AS "scope_kind!", user_id, team_id
        FROM task_catalog_bindings WHERE document_id = $1
        UNION ALL
        SELECT initial.scope_kind AS "scope_kind!", initial.user_id, initial.team_id
        FROM initial_task_catalog_scope($1) initial
        WHERE NOT EXISTS (SELECT 1 FROM task_catalog_bindings WHERE document_id = $1)
        LIMIT 1
        "#,
        task_id,
    )
    .fetch_optional(conn)
    .await?;
    Ok(scope.map(|scope| match scope.scope_kind.as_str() {
        "personal" => (scope.user_id.unwrap_or_default(), Uuid::nil()),
        "team" => (String::new(), scope.team_id.unwrap_or(Uuid::nil())),
        _ => (String::new(), Uuid::nil()),
    }))
}

async fn option_row(
    executor: impl PgExecutor<'_>,
    option_id: Uuid,
) -> Result<db::PropertyOption, sqlx::Error> {
    sqlx::query_as!(
        db::PropertyOption,
        r#"
        SELECT
            id,
            property_definition_id,
            display_order,
            number_value,
            string_value,
            color,
            option_group,
            owner_user_id,
            owner_team_id,
            source_option_id,
            archived_at,
            created_at,
            updated_at
        FROM property_options
        WHERE id = $1
        "#,
        option_id,
    )
    .fetch_one(executor)
    .await
}

fn converted(row: db::PropertyOption) -> Result<PropertyOption, sqlx::Error> {
    row.try_into()
        .map_err(|err: properties_types::db::DbConversionError| sqlx::Error::Decode(Box::new(err)))
}

/// Whether a task's Status is in the completed or canceled group. A task
/// without Status is open.
pub async fn task_status_is_closed(
    executor: impl PgExecutor<'_>,
    task_id: &str,
) -> Result<bool, sqlx::Error> {
    let closed = sqlx::query_scalar!(
        r#"
        SELECT status_option_group IN ('completed', 'canceled') AS "closed!"
        FROM entity_properties
        WHERE entity_id = $1 AND entity_type = $2 AND property_definition_id = $3
          AND status_option_group IS NOT NULL
        "#,
        task_id,
        EntityType::Task as EntityType,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_optional(executor)
    .await?;
    Ok(closed.unwrap_or(false))
}
