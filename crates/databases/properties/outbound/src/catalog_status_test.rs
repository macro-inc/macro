//! Status read from option categories and the legacy write's catalog lookup,
//! with a personal catalog that copies, renames and reorders system options.

use super::properties_pg_repo::PropertiesPgRepo;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use properties_core::ports::PropertiesRepo;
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

async fn set_status(pool: &PgPool, task: &str, option: Uuid) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values)
         VALUES ($1, $2, 'TASK', $3, $4)
         ON CONFLICT (entity_id, entity_type, property_definition_id)
         DO UPDATE SET values = EXCLUDED.values",
        Uuid::now_v7(),
        task,
        SystemPropertyKey::STATUS_UUID,
        serde_json::json!({"type": "SelectOption", "value": [option]}),
    )
    .execute(pool)
    .await?;
    Ok(())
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
        let read_completed = sqlx::query_scalar!(
            r#"SELECT task_status_is_completed(values) AS "completed!"
               FROM entity_properties WHERE entity_id = $1"#,
            task
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(read_completed, completed);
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
        let row = sqlx::query!(
            r#"SELECT task_status_value_matches(values, ARRAY[$2]::uuid[]) AS "matches!",
                   task_status_source_option_ids(values) AS "sources!"
               FROM entity_properties WHERE entity_id = $1"#,
            task,
            filter,
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(row.matches, matches, "{selected} against {filter}");
        let sources = if selected == doing {
            vec![StatusOption::IN_PROGRESS_UUID]
        } else {
            Vec::new()
        };
        assert_eq!(row.sources, sources);
    }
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
