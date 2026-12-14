use sqlx::{Pool, Postgres};

/// CI clones every test database from a `template1` that already holds the macrodb
/// schema (`just setup_test_template`). These tests build their own schema, so they
/// start from an empty `public` schema.
const EMPTY_PUBLIC_SCHEMA: &str = "DROP SCHEMA public CASCADE; CREATE SCHEMA public;";

const MIGRATION: &str = include_str!("../migrations/20261214154251_resync_task_status_facts.sql");

const STATUS: &str = "00000001-0000-0000-0000-000000000002";
const OTHER_DEFINITION: &str = "00000001-0000-0000-0000-000000000099";
const COMPLETED: &str = "00000001-0000-0000-0002-000000000004";
const IN_PROGRESS: &str = "00000001-0000-0000-0002-000000000002";
const COPY_OF_COMPLETED: &str = "20000000-0000-0000-0000-000000000004";
const OTHER_OPTION: &str = "40000000-0000-0000-0000-000000000001";
const GONE: &str = "30000000-0000-0000-0000-000000000001";

type Facts = (String, Option<String>, Option<String>);

#[sqlx::test(migrations = false)]
async fn migration_restores_facts_that_differ_from_the_selected_option(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    create_minimal_tables(&pool).await?;
    sqlx::raw_sql(&format!(
        r#"
        INSERT INTO entity_properties
            (id, property_definition_id, values, status_option_group, status_source_option_id)
        VALUES
            -- Written by an earlier release: no facts.
            ('a-unset', '{STATUS}', '{{"value":["{COMPLETED}"]}}', NULL, NULL),
            -- Value changed by an earlier release: the facts of the old option.
            ('b-stale', '{STATUS}', '{{"value":["{IN_PROGRESS}"]}}', 'completed', NULL),
            ('c-copy', '{STATUS}', '{{"value":["{COPY_OF_COMPLETED}"]}}', 'completed', NULL),
            ('d-right', '{STATUS}', '{{"value":["{COMPLETED}"]}}', 'completed', NULL),
            -- Selects no option, or one that is gone: no facts.
            ('e-empty', '{STATUS}', '{{"value":[]}}', 'completed', NULL),
            ('f-gone', '{STATUS}', '{{"value":["{GONE}"]}}', 'completed', NULL),
            ('g-null', '{STATUS}', NULL, 'completed', NULL),
            -- Another property's option is no Status option.
            ('g-other-option', '{STATUS}', '{{"value":["{OTHER_OPTION}"]}}', 'completed', NULL),
            -- Another property stores no facts and is left alone.
            ('h-other', '{OTHER_DEFINITION}', '{{"value":["{COMPLETED}"]}}', 'completed', NULL)
        "#
    ))
    .execute(&pool)
    .await?;

    run_migration(&pool).await?;
    // A rerun finds nothing to change.
    run_migration(&pool).await?;

    let rows = sqlx::query_as::<_, Facts>(
        "SELECT id, status_option_group, status_source_option_id::text
         FROM entity_properties ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    let completed = Some("completed".to_owned());
    assert_eq!(
        rows,
        vec![
            ("a-unset".to_owned(), completed.clone(), None),
            ("b-stale".to_owned(), Some("in_progress".to_owned()), None),
            (
                "c-copy".to_owned(),
                completed.clone(),
                Some(COMPLETED.to_owned())
            ),
            ("d-right".to_owned(), completed.clone(), None),
            ("e-empty".to_owned(), None, None),
            ("f-gone".to_owned(), None, None),
            ("g-null".to_owned(), None, None),
            ("g-other-option".to_owned(), None, None),
            ("h-other".to_owned(), completed, None),
        ]
    );
    Ok(())
}

async fn create_minimal_tables(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA).execute(pool).await?;
    sqlx::raw_sql(&format!(
        r#"
        CREATE TABLE property_options (
            id uuid PRIMARY KEY,
            property_definition_id uuid NOT NULL,
            option_group text,
            source_option_id uuid
        );
        CREATE TABLE entity_properties (
            id text PRIMARY KEY,
            property_definition_id uuid NOT NULL,
            values jsonb,
            status_option_group text,
            status_source_option_id uuid
        );
        INSERT INTO property_options (id, property_definition_id, option_group, source_option_id)
        VALUES
            ('{COMPLETED}', '{STATUS}', 'completed', NULL),
            ('{IN_PROGRESS}', '{STATUS}', 'in_progress', NULL),
            ('{COPY_OF_COMPLETED}', '{STATUS}', 'completed', '{COMPLETED}'),
            ('{OTHER_OPTION}', '{OTHER_DEFINITION}', 'completed', NULL);
        "#
    ))
    .execute(pool)
    .await?;
    Ok(())
}

async fn run_migration(pool: &Pool<Postgres>) -> anyhow::Result<()> {
    sqlx::raw_sql(MIGRATION).execute(pool).await?;
    Ok(())
}
