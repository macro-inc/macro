//! Status read from its stored group and source, the writes that store them,
//! and the legacy write's catalog lookup, with a personal catalog that copies,
//! renames and reorders system options.

use super::properties_pg_repo::PropertiesPgRepo;
use super::status_facts::{self, StatusFacts};
use super::{entity_property_queries, property_option_queries};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_core::model::EntityPropertyOptionUpdate;
use properties_core::ports::PropertiesRepo;
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use sqlx::PgPool;
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use uuid::Uuid;

const OWNER: &str = "macro|owner@example.com";

async fn personal_task(pool: &PgPool, owner: &str) -> anyhow::Result<String> {
    let task = Uuid::now_v7().to_string();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner) VALUES ($1, 'Task', $2)"#,
        task,
        owner
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
        task
    )
    .execute(pool)
    .await?;
    Ok(task)
}

/// An option in OWNER's personal catalog; `source` names the system option it
/// was copied from, `None` for a custom status.
async fn copy_option(
    pool: &PgPool,
    name: &str,
    category: &str,
    display_order: i32,
    source: Option<Uuid>,
) -> anyhow::Result<Uuid> {
    owned_option(pool, OWNER, name, category, display_order, source).await
}

async fn owned_option(
    pool: &PgPool,
    owner: &str,
    name: &str,
    category: &str,
    display_order: i32,
    source: Option<Uuid>,
) -> anyhow::Result<Uuid> {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_options
            (id, property_definition_id, display_order, string_value, option_group,
             owner_user_id, source_option_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        id,
        SystemPropertyKey::STATUS_UUID,
        display_order,
        name,
        category,
        owner,
        source,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

/// Writes a task's Status through the shared single-value write.
async fn set_status(pool: &PgPool, task: &str, option: Uuid) -> anyhow::Result<()> {
    entity_property_queries::upsert_entity_property(
        pool,
        task,
        EntityType::Task,
        SystemPropertyKey::STATUS_UUID,
        Some(PropertyValue::SelectOption(vec![option])),
    )
    .await?;
    Ok(())
}

/// The task's stored Status facts.
async fn stored_facts(pool: &PgPool, task: &str) -> anyhow::Result<StatusFacts> {
    let row = sqlx::query!(
        "SELECT status_option_group, status_source_option_id FROM entity_properties
         WHERE entity_id = $1 AND property_definition_id = $2",
        task,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_one(pool)
    .await?;
    Ok(StatusFacts {
        group: row.status_option_group,
        source_option_id: row.status_source_option_id,
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_catalog_option_reads_by_its_category(pool: PgPool) -> anyhow::Result<()> {
    let repo = PropertiesPgRepo::new(pool.clone());
    let task = personal_task(&pool, OWNER).await?;
    let shipped = copy_option(&pool, "Shipped", "completed", 3, None).await?;
    let dropped = copy_option(&pool, "Dropped", "canceled", 4, None).await?;
    let doing = copy_option(&pool, "Doing", "started", 1, None).await?;

    assert!(
        !repo.task_status_is_closed(&task).await?,
        "no Status is open"
    );
    for (option, closed, completed) in [
        (shipped, true, true),
        (dropped, true, false),
        (doing, false, false),
    ] {
        set_status(&pool, &task, option).await?;
        assert_eq!(repo.task_status_is_closed(&task).await?, closed);
        let stored = stored_facts(&pool, &task).await?;
        assert_eq!(stored.group.as_deref() == Some("completed"), completed);
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_system_option_maps_to_its_copy_then_the_first_in_its_category(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PropertiesPgRepo::new(pool.clone());
    let task = personal_task(&pool, OWNER).await?;
    let custom_started = copy_option(&pool, "Queued", "started", 1, None).await?;
    let doing = copy_option(
        &pool,
        "Doing",
        "started",
        2,
        Some(StatusOption::IN_PROGRESS_UUID),
    )
    .await?;
    let wont_do = copy_option(
        &pool,
        "Won't do",
        "canceled",
        4,
        Some(StatusOption::CANCELED_UUID),
    )
    .await?;
    copy_option(&pool, "Duplicate", "canceled", 5, None).await?;

    for (system, own) in [
        // The renamed copy, ahead of an earlier custom option.
        (StatusOption::IN_PROGRESS_UUID, doing),
        // In Review has no copy: the first started option stands in.
        (StatusOption::IN_REVIEW_UUID, custom_started),
        (StatusOption::CANCELED_UUID, wont_do),
        // A custom namesake is not a copy: the first canceled option is.
        (StatusOption::DUPLICATE_UUID, wont_do),
        // No completed option in the catalog: the system option stays.
        (StatusOption::COMPLETED_UUID, StatusOption::COMPLETED_UUID),
        // A catalog option is never remapped.
        (wont_do, wont_do),
    ] {
        let stored = repo.task_catalog_status_option(&task, system).await?;
        assert_eq!(stored.id, own);
        assert!(stored.group.is_some(), "the stored row carries its group");
    }

    let elsewhere = personal_task(&pool, "macro|other@example.com").await?;
    assert_eq!(
        repo.task_catalog_status_option(&elsewhere, StatusOption::CANCELED_UUID)
            .await?
            .id,
        StatusOption::CANCELED_UUID,
        "another owner's task keeps the system option",
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_system_option_filter_matches_its_copies(pool: PgPool) -> anyhow::Result<()> {
    let task = personal_task(&pool, OWNER).await?;
    let doing = copy_option(
        &pool,
        "Doing",
        "started",
        1,
        Some(StatusOption::IN_PROGRESS_UUID),
    )
    .await?;
    let custom = copy_option(&pool, "In Progress", "started", 2, None).await?;

    for (selected, filter, matches) in [
        (doing, StatusOption::IN_PROGRESS_UUID, true),
        (doing, doing, true),
        (doing, StatusOption::IN_REVIEW_UUID, false),
        // A custom namesake is not a copy.
        (custom, StatusOption::IN_PROGRESS_UUID, false),
        (custom, custom, true),
        (
            StatusOption::IN_PROGRESS_UUID,
            StatusOption::IN_PROGRESS_UUID,
            true,
        ),
        (StatusOption::IN_PROGRESS_UUID, doing, false),
    ] {
        set_status(&pool, &task, selected).await?;
        // The predicate the Soup and frecency Status filters use.
        let row_matches = sqlx::query_scalar!(
            r#"SELECT COALESCE(values->'value' ? $2::text OR status_source_option_id = $3, FALSE) AS "matches!"
               FROM entity_properties WHERE entity_id = $1"#,
            task,
            filter.to_string(),
            filter,
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(row_matches, matches, "{selected} against {filter}");
        let source = (selected == doing).then_some(StatusOption::IN_PROGRESS_UUID);
        assert_eq!(stored_facts(&pool, &task).await?.source_option_id, source);
    }

    // Changing an option's source refreshes the values that hold it.
    set_status(&pool, &task, custom).await?;
    let mut tx = pool.begin().await?;
    sqlx::query!(
        "UPDATE property_options SET source_option_id = $2, option_group = 'completed' WHERE id = $1",
        custom,
        StatusOption::IN_REVIEW_UUID,
    )
    .execute(&mut *tx)
    .await?;
    status_facts::refresh_option_status_facts(&mut tx, custom).await?;
    tx.commit().await?;
    assert_eq!(
        stored_facts(&pool, &task).await?,
        StatusFacts {
            group: Some("completed".to_owned()),
            source_option_id: Some(StatusOption::IN_REVIEW_UUID),
        }
    );
    Ok(())
}

/// Every Rust Status write stores the facts itself: no trigger computes them.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rust_status_writes_store_their_facts(pool: PgPool) -> anyhow::Result<()> {
    let task = personal_task(&pool, OWNER).await?;
    let doing = copy_option(
        &pool,
        "Doing",
        "started",
        1,
        Some(StatusOption::IN_PROGRESS_UUID),
    )
    .await?;
    let shipped = copy_option(&pool, "Shipped", "completed", 2, None).await?;
    let started = StatusFacts {
        group: Some("started".to_owned()),
        source_option_id: Some(StatusOption::IN_PROGRESS_UUID),
    };
    let completed = StatusFacts {
        group: Some("completed".to_owned()),
        source_option_id: None,
    };

    set_status(&pool, &task, doing).await?;
    assert_eq!(stored_facts(&pool, &task).await?, started);

    // The bulk cell write.
    let mut tx = pool.begin().await?;
    entity_property_queries::set_entity_values_in_transaction(
        &mut tx,
        EntityType::Task,
        SystemPropertyKey::STATUS_UUID,
        &[(
            task.clone(),
            Some(PropertyValue::SelectOption(vec![shipped])),
        )],
    )
    .await?;
    tx.commit().await?;
    assert_eq!(stored_facts(&pool, &task).await?, completed);

    // The option-list write.
    entity_property_queries::bulk_update_entity_property_options(
        &pool,
        &task,
        EntityType::Task,
        &[EntityPropertyOptionUpdate {
            property_definition_id: SystemPropertyKey::STATUS_UUID,
            add_option_ids: vec![doing],
            remove_option_ids: vec![shipped],
        }],
    )
    .await?;
    assert_eq!(stored_facts(&pool, &task).await?, started);

    // Deleting the selected option empties the facts with the value.
    property_option_queries::delete_property_option(&pool, SystemPropertyKey::STATUS_UUID, doing)
        .await?;
    assert_eq!(stored_facts(&pool, &task).await?, StatusFacts::default());

    // The legacy write stores the mapped option's facts.
    let mut conn = pool.acquire().await?;
    let mapped =
        status_facts::task_catalog_status_option(&mut conn, &task, StatusOption::COMPLETED_UUID)
            .await?;
    assert_eq!(mapped.id, shipped);
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_catalogs_option_maps_to_the_task_catalog(pool: PgPool) -> anyhow::Result<()> {
    const OTHER: &str = "macro|other@example.com";
    let repo = PropertiesPgRepo::new(pool.clone());
    let task = personal_task(&pool, OWNER).await?;
    let doing = copy_option(
        &pool,
        "Doing",
        "started",
        2,
        Some(StatusOption::IN_PROGRESS_UUID),
    )
    .await?;
    let wont_do = copy_option(&pool, "Won't do", "canceled", 4, None).await?;
    let their_doing = owned_option(
        &pool,
        OTHER,
        "Working",
        "started",
        1,
        Some(StatusOption::IN_PROGRESS_UUID),
    )
    .await?;
    let their_dropped = owned_option(&pool, OTHER, "Dropped", "canceled", 3, None).await?;

    for (foreign, own) in [
        // Copies of one built-in map to each other.
        (their_doing, doing),
        // A custom option maps to the first in its category.
        (their_dropped, wont_do),
    ] {
        assert_eq!(
            repo.task_catalog_status_option(&task, foreign).await?.id,
            own
        );
    }

    let catalogless = personal_task(&pool, "macro|third@example.com").await?;
    for (foreign, system) in [
        (doing, StatusOption::IN_PROGRESS_UUID),
        (wont_do, StatusOption::CANCELED_UUID),
    ] {
        assert_eq!(
            repo.task_catalog_status_option(&catalogless, foreign)
                .await?
                .id,
            system,
            "a catalog without the status takes the system catalog's",
        );
    }
    Ok(())
}

async fn archive(pool: &PgPool, option: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE property_options SET archived_at = NOW() WHERE id = $1",
        option
    )
    .execute(pool)
    .await?;
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_archived_copy_falls_back_to_the_first_active_option_of_its_category(
    pool: PgPool,
) -> anyhow::Result<()> {
    let repo = PropertiesPgRepo::new(pool.clone());
    let task = personal_task(&pool, OWNER).await?;
    let queued = copy_option(&pool, "Queued", "unstarted", 0, None).await?;
    let todo = copy_option(
        &pool,
        "Todo",
        "unstarted",
        1,
        Some(StatusOption::NOT_STARTED_UUID),
    )
    .await?;
    let done = copy_option(
        &pool,
        "Done",
        "completed",
        3,
        Some(StatusOption::COMPLETED_UUID),
    )
    .await?;
    archive(&pool, todo).await?;
    archive(&pool, done).await?;

    // The archived copy is skipped for the first active unstarted option.
    assert_eq!(
        repo.task_catalog_status_option(&task, StatusOption::NOT_STARTED_UUID)
            .await?
            .id,
        queued
    );
    // No active completed option: the system option stays.
    assert_eq!(
        repo.task_catalog_status_option(&task, StatusOption::COMPLETED_UUID)
            .await?
            .id,
        StatusOption::COMPLETED_UUID
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_status_name_resolves_in_the_task_catalog(pool: PgPool) -> anyhow::Result<()> {
    let repo = PropertiesPgRepo::new(pool.clone());
    let task = personal_task(&pool, OWNER).await?;
    let todo = copy_option(
        &pool,
        "Todo",
        "unstarted",
        0,
        Some(StatusOption::NOT_STARTED_UUID),
    )
    .await?;
    let backlog = copy_option(
        &pool,
        "Backlog",
        "backlog",
        -1,
        Some(StatusOption::BACKLOG_UUID),
    )
    .await?;
    let review = copy_option(&pool, "Needs Review", "started", 2, None).await?;
    let shipped = copy_option(&pool, "Shipped", "completed", 3, None).await?;
    let gone = copy_option(&pool, "Gone", "canceled", 4, None).await?;
    archive(&pool, gone).await?;

    let by_name = |name: &'static str| {
        let repo = &repo;
        let task = &task;
        async move {
            anyhow::Ok(
                repo.task_catalog_status_option_by_name(task, name)
                    .await?
                    .map(|option| option.id),
            )
        }
    };
    // Custom statuses, any case, spaces or underscores.
    assert_eq!(by_name("needs review").await?, Some(review));
    assert_eq!(by_name("NEEDS_REVIEW").await?, Some(review));
    assert_eq!(by_name("backlog").await?, Some(backlog));
    // A built-in's name reaches its renamed copy.
    assert_eq!(by_name("Not Started").await?, Some(todo));
    assert_eq!(by_name("not_started").await?, Some(todo));
    // A built-in without a copy maps to the first of its category.
    assert_eq!(by_name("Completed").await?, Some(shipped));
    // Duplicate has no copy and the catalog no active canceled option.
    assert_eq!(
        by_name("Duplicate").await?,
        Some(StatusOption::DUPLICATE_UUID)
    );
    // A custom status that took a built-in's name in another category does
    // not catch writers of that name: they mean the built-in.
    copy_option(&pool, "In Progress", "backlog", 5, None).await?;
    assert_eq!(by_name("In Progress").await?, Some(review));
    // Archived and unknown names match nothing.
    assert_eq!(by_name("Gone").await?, None);
    assert_eq!(by_name("Someday").await?, None);

    // Another person's statuses are not this task's.
    owned_option(
        &pool,
        "macro|other@example.com",
        "Parked",
        "backlog",
        0,
        None,
    )
    .await?;
    assert_eq!(by_name("Parked").await?, None);

    // A task on the system catalog reads the system names.
    let catalogless = personal_task(&pool, "macro|third@example.com").await?;
    assert_eq!(
        repo.task_catalog_status_option_by_name(&catalogless, "in review")
            .await?
            .map(|option| option.id),
        Some(StatusOption::IN_REVIEW_UUID)
    );
    Ok(())
}

/// The Status option ids an entity read attaches to `task`.
fn attached(
    properties: &std::collections::HashMap<
        String,
        Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>,
    >,
    task: &str,
) -> Vec<Uuid> {
    properties[task]
        .iter()
        .find(|property| property.definition.id == SystemPropertyKey::STATUS_UUID)
        .and_then(|property| property.options.as_ref())
        .map(|options| options.iter().map(|option| option.id).collect())
        .unwrap_or_default()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn entity_reads_attach_the_viewers_catalogs_and_the_selected_option(
    pool: PgPool,
) -> anyhow::Result<()> {
    use super::entity_properties_get_query::{
        get_bulk_entity_properties_values, get_bulk_entity_properties_values_filtered,
        get_entity_properties_values,
    };
    use macro_user_id::user_id::MacroUserIdStr;
    use properties_types::service::property_value::PropertyValue;
    use properties_types::{EntityReference, EntityType};

    const OTHER: &str = "macro|other@example.com";
    let task = personal_task(&pool, OTHER).await?;
    let doing = copy_option(&pool, "Doing", "started", 2, None).await?;
    let their_doing = owned_option(&pool, OTHER, "Working", "started", 1, None).await?;
    let their_unused = owned_option(&pool, OTHER, "Dropped", "canceled", 3, None).await?;
    set_status(&pool, &task, their_doing).await?;
    let refs = [EntityReference {
        entity_id: task.clone(),
        entity_type: EntityType::Task,
        specific_message_id: None,
    }];

    let unscoped = get_bulk_entity_properties_values(&pool, &refs, None).await?;
    let options = attached(&unscoped, &task);
    assert!(options.contains(&their_doing), "the selected option stays");
    assert!(options.contains(&StatusOption::COMPLETED_UUID));
    assert!(!options.contains(&their_unused) && !options.contains(&doing));
    let status = unscoped[&task]
        .iter()
        .find(|property| property.definition.id == SystemPropertyKey::STATUS_UUID)
        .expect("status property");
    assert_eq!(
        status.value,
        Some(PropertyValue::SelectOption(vec![their_doing])),
        "validation keeps a value from another catalog",
    );

    let owner = MacroUserIdStr::parse_from_str(OWNER).expect("user id");
    let viewed = get_bulk_entity_properties_values_filtered(
        &pool,
        &refs,
        &[SystemPropertyKey::STATUS_UUID],
        Some(&owner),
    )
    .await?;
    let options = attached(&viewed, &task);
    assert!(options.contains(&doing), "the viewer's catalog is attached");
    assert!(options.contains(&their_doing));
    assert!(!options.contains(&their_unused));

    let single = get_entity_properties_values(&pool, &task, EntityType::Task, Some(OWNER)).await?;
    let options = attached(&[(task.clone(), single)].into(), &task);
    assert!(options.contains(&doing) && options.contains(&their_doing));
    assert!(!options.contains(&their_unused));
    Ok(())
}
