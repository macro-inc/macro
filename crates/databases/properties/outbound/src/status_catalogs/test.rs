use super::*;
use crate::entity_properties_get_query::{
    get_entity_properties_for_index, get_entity_properties_values,
};
use crate::status_options::PgStatusOptionsRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_core::status_options::{StatusCatalog, StatusOptionsRepository, StatusWriteOutcome};
use properties_core::status_repoints::StatusRepointService;
use properties_types::EntityType;
use properties_types::service::property_option::{PropertyOption, PropertyOptionValue};
use properties_types::service::property_value::PropertyValue;

const OWNER: &str = "macro|owner@example.com";
const TEAM: Uuid = Uuid::from_u128(0x20000000_0000_0000_0000_000000000001);
/// Bound to the owner's personal catalog, on In Progress.
const PERSONAL_TASK: &str = "10000000-0000-0000-0000-000000000001";
/// Bound to the team's catalog, on Completed.
const TEAM_TASK: &str = "10000000-0000-0000-0000-000000000002";
/// Bound to the team's catalog, on Canceled.
const CANCELED_TEAM_TASK: &str = "10000000-0000-0000-0000-000000000007";

/// Three tasks with Status values on built-ins: one in the owner's personal
/// catalog, two in the team's.
async fn seed(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ('00000000-0000-0000-0000-0000000000aa', 'owner@example.com', 'owner@example.com', 'cus_placeholder');
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|owner@example.com', 'owner@example.com', '00000000-0000-0000-0000-0000000000aa');
        INSERT INTO "Document" (id, name, owner) VALUES
            ('10000000-0000-0000-0000-000000000001', 'Personal task', 'macro|owner@example.com'),
            ('10000000-0000-0000-0000-000000000002', 'Team task', 'macro|owner@example.com'),
            ('10000000-0000-0000-0000-000000000007', 'Canceled team task', 'macro|owner@example.com');
        INSERT INTO task_catalog_bindings (document_id, scope_kind, user_id, team_id) VALUES
            ('10000000-0000-0000-0000-000000000001', 'personal', 'macro|owner@example.com', NULL),
            ('10000000-0000-0000-0000-000000000002', 'team', NULL, '20000000-0000-0000-0000-000000000001'),
            ('10000000-0000-0000-0000-000000000007', 'team', NULL, '20000000-0000-0000-0000-000000000001');
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, status_option_group) VALUES
            ('30000000-0000-0000-0000-000000000001', '10000000-0000-0000-0000-000000000001', 'TASK',
                '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000002"]}', 'started'),
            ('30000000-0000-0000-0000-000000000002', '10000000-0000-0000-0000-000000000002', 'TASK',
                '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000004"]}', 'completed'),
            ('30000000-0000-0000-0000-000000000007', '10000000-0000-0000-0000-000000000007', 'TASK',
                '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000005"]}', 'canceled');
        "#,
    )
    .execute(pool)
    .await?;
    Ok(())
}

fn written(outcome: StatusWriteOutcome) -> PropertyOption {
    match outcome {
        StatusWriteOutcome::Done(option) => option,
        other => panic!("expected a status, got {other:?}"),
    }
}

/// Renames the team's Completed: its first built-in edit.
async fn rename_team_completed(pool: &PgPool) -> anyhow::Result<PropertyOption> {
    let repo = PgStatusOptionsRepository::new(pool.clone());
    Ok(written(
        repo.update(
            OWNER,
            StatusCatalog::Team(TEAM),
            StatusOption::COMPLETED_UUID,
            Some("Shipped"),
            None,
        )
        .await?,
    ))
}

async fn team_copies(pool: &PgPool) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM property_options
           WHERE owner_team_id = $1 AND source_option_id IS NOT NULL"#,
        TEAM,
    )
    .fetch_one(pool)
    .await?)
}

async fn queued(pool: &PgPool) -> anyhow::Result<i64> {
    Ok(
        sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM status_catalog_repoints"#)
            .fetch_one(pool)
            .await?,
    )
}

async fn stored(
    pool: &PgPool,
    task: &str,
) -> anyhow::Result<(String, Option<String>, Option<Uuid>)> {
    let row = sqlx::query!(
        r#"SELECT values->'value'->>0 AS "option!", status_option_group, status_source_option_id
           FROM entity_properties WHERE entity_id = $1"#,
        task,
    )
    .fetch_one(pool)
    .await?;
    Ok((
        row.option,
        row.status_option_group,
        row.status_source_option_id,
    ))
}

async fn shown_status(pool: &PgPool, task: &str) -> anyhow::Result<Vec<Uuid>> {
    let properties = get_entity_properties_values(pool, task, EntityType::Task, None).await?;
    let status = properties
        .into_iter()
        .find(|property| property.definition.id == SystemPropertyKey::STATUS_UUID)
        .expect("a Status value");
    match status.value {
        Some(PropertyValue::SelectOption(ids)) => Ok(ids),
        other => panic!("expected a select value, got {other:?}"),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_built_in_edit_switches_the_catalog_once(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let shipped = rename_team_completed(&pool).await?;
    assert_eq!(shipped.source_option_id, Some(StatusOption::COMPLETED_UUID));
    assert_eq!(shipped.value, PropertyOptionValue::String("Shipped".into()));
    assert_eq!(shipped.group.as_deref(), Some("completed"));
    assert_eq!(team_copies(&pool).await?, 7);
    assert_eq!(queued(&pool).await?, 1);

    // Later edits change the copies; the built-in keeps its name.
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let archived = written(
        repo.archive(
            OWNER,
            StatusCatalog::Team(TEAM),
            StatusOption::CANCELED_UUID,
        )
        .await?,
    );
    assert_eq!(archived.source_option_id, Some(StatusOption::CANCELED_UUID));
    assert!(archived.archived);
    assert_eq!(team_copies(&pool).await?, 7);
    assert_eq!(queued(&pool).await?, 1);
    let built_in = sqlx::query_scalar!(
        r#"SELECT string_value AS "name!" FROM property_options WHERE id = $1"#,
        StatusOption::COMPLETED_UUID,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(built_in, "Completed");
    // The personal catalog is untouched.
    let personal = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM property_options WHERE owner_user_id = $1"#,
        OWNER,
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(personal, 0);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reorder_naming_built_ins_switches_and_orders_the_copies(
    pool: PgPool,
) -> anyhow::Result<()> {
    seed(&pool).await?;
    let repo = PgStatusOptionsRepository::new(pool.clone());
    let queued_status = written(
        repo.create(
            OWNER,
            StatusCatalog::Personal,
            Uuid::now_v7(),
            "Queued",
            system_properties_core::model::StatusCategory::Unstarted,
            None,
        )
        .await?,
    );
    let mut order = vec![queued_status.id];
    order.extend(BUILT_IN_STATUSES);
    assert!(repo.reorder(OWNER, StatusCatalog::Personal, &order).await?);

    let names = sqlx::query_scalar!(
        r#"SELECT string_value AS "name!" FROM property_options
           WHERE owner_user_id = $1 ORDER BY display_order"#,
        OWNER,
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(names.len(), 8);
    assert_eq!(names[0], "Queued");
    assert_eq!(names[1], "Not Started");
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reads_show_a_built_in_as_its_catalog_copy(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let shipped = rename_team_completed(&pool).await?;

    assert_eq!(shown_status(&pool, TEAM_TASK).await?, vec![shipped.id]);
    // A catalog without copies shows the built-in.
    assert_eq!(
        shown_status(&pool, PERSONAL_TASK).await?,
        vec![StatusOption::IN_PROGRESS_UUID]
    );
    // The index also keeps the built-in, as it does for a moved task.
    let indexed = get_entity_properties_for_index(&pool, TEAM_TASK, EntityType::Task).await?;
    let status = indexed
        .iter()
        .find(|property| property.definition_id == SystemPropertyKey::STATUS_UUID.to_string())
        .expect("an indexed Status");
    assert_eq!(
        status.values,
        vec![
            shipped.id.to_string(),
            StatusOption::COMPLETED_UUID.to_string()
        ]
    );
    assert_eq!(status.status_categories, vec!["completed".to_string()]);
    Ok(())
}

// A personal binding may also name a team; its catalog is still its user's,
// as Status writes and the repoint read it.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_personal_binding_naming_a_team_shows_its_user_copy(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let task = "10000000-0000-0000-0000-000000000009";
    sqlx::raw_sql(
        r#"
        INSERT INTO "Document" (id, name, owner)
        VALUES ('10000000-0000-0000-0000-000000000009', 'Personal task with a team', 'macro|owner@example.com');
        INSERT INTO task_catalog_bindings (document_id, scope_kind, user_id, team_id)
        VALUES ('10000000-0000-0000-0000-000000000009', 'personal', 'macro|owner@example.com',
            '20000000-0000-0000-0000-000000000001');
        INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values, status_option_group)
        VALUES ('30000000-0000-0000-0000-000000000009', '10000000-0000-0000-0000-000000000009', 'TASK',
            '00000001-0000-0000-0000-000000000002', '{"type": "SelectOption", "value": ["00000001-0000-0000-0002-000000000002"]}', 'started');
        "#,
    )
    .execute(&pool)
    .await?;
    let doing = written(
        PgStatusOptionsRepository::new(pool.clone())
            .update(
                OWNER,
                StatusCatalog::Personal,
                StatusOption::IN_PROGRESS_UUID,
                Some("Doing"),
                None,
            )
            .await?,
    );
    assert_eq!(shown_status(&pool, task).await?, vec![doing.id]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_repoint_moves_the_catalog_tasks_then_finishes(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    let shipped = rename_team_completed(&pool).await?;
    let service = StatusRepointService::new(PgStatusRepointRepository::new(pool.clone()));

    let job = service.claim().await?.expect("a queued repoint");
    assert_eq!(job.owner, RepointOwner::Team(TEAM));
    assert_eq!(job.attempt, 1);
    // Claimed, so no other worker takes it.
    assert!(service.claim().await?.is_none());
    assert_eq!(service.run(&job).await?, 2);

    assert_eq!(
        stored(&pool, TEAM_TASK).await?,
        (
            shipped.id.to_string(),
            Some("completed".into()),
            Some(StatusOption::COMPLETED_UUID)
        )
    );
    let (canceled, group, source) = stored(&pool, CANCELED_TEAM_TASK).await?;
    assert_ne!(canceled, StatusOption::CANCELED_UUID.to_string());
    assert_eq!(group.as_deref(), Some("canceled"));
    assert_eq!(source, Some(StatusOption::CANCELED_UUID));
    // Another catalog's task stays on the built-in.
    assert_eq!(
        stored(&pool, PERSONAL_TASK).await?.0,
        StatusOption::IN_PROGRESS_UUID.to_string()
    );
    assert_eq!(queued(&pool).await?, 0);
    // Reads show the same value as before the move.
    assert_eq!(shown_status(&pool, TEAM_TASK).await?, vec![shipped.id]);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_repoint_waits_for_its_retry(pool: PgPool) -> anyhow::Result<()> {
    seed(&pool).await?;
    rename_team_completed(&pool).await?;
    let repository = PgStatusRepointRepository::new(pool.clone());

    let job = repository.claim().await?.expect("a queued repoint");
    repository.retry_later(&job, "lock timeout").await?;
    assert!(repository.claim().await?.is_none());
    let row = sqlx::query!(
        r#"SELECT attempts, last_error, claimed_until, next_attempt_at > now() AS "later!"
           FROM status_catalog_repoints"#
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(row.attempts, 1);
    assert_eq!(row.last_error.as_deref(), Some("lock timeout"));
    assert!(row.claimed_until.is_none());
    assert!(row.later);

    // Once due, the next claim counts a second attempt.
    sqlx::query!("UPDATE status_catalog_repoints SET next_attempt_at = now()")
        .execute(&pool)
        .await?;
    assert_eq!(repository.claim().await?.expect("due again").attempt, 2);
    Ok(())
}
