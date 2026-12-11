use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use system_properties_core::model::StatusOption;

const USER: &str = "macro|owner@example.com";
const PERSONAL_TASK: &str = "10000000-0000-0000-0000-000000000001";
const TEAM_TASK: &str = "10000000-0000-0000-0000-000000000002";
const SYSTEM_TASK: &str = "10000000-0000-0000-0000-000000000003";
const UNSET_TASK: &str = "10000000-0000-0000-0000-000000000004";
const TEAMS: [Uuid; 3] = [
    Uuid::from_u128(0x20000000_0000_0000_0000_000000000001),
    Uuid::from_u128(0x20000000_0000_0000_0000_000000000002),
    Uuid::from_u128(0x20000000_0000_0000_0000_000000000003),
];

/// The task's Status option id, name, and catalog owner, if it has one.
async fn status_of(
    pool: &PgPool,
    task: &str,
) -> anyhow::Result<Option<(Uuid, String, Option<String>, Option<Uuid>)>> {
    let row = sqlx::query!(
        r#"
        SELECT option.id, option.string_value AS "name!", option.owner_user_id, option.owner_team_id
        FROM entity_properties status
        JOIN property_options option ON option.id::TEXT = status.values->'value'->>0
        WHERE status.entity_id = $1 AND status.property_definition_id = $2
        "#,
        task,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|row| (row.id, row.name, row.owner_user_id, row.owner_team_id)))
}

/// The task's stored Status group and source option.
async fn stored_facts(pool: &PgPool, task: &str) -> anyhow::Result<(Option<String>, Option<Uuid>)> {
    let row = sqlx::query!(
        "SELECT status_option_group, status_source_option_id FROM entity_properties WHERE entity_id = $1 AND property_definition_id = $2",
        task,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_one(pool)
    .await?;
    Ok((row.status_option_group, row.status_source_option_id))
}

async fn catalog_option_count(pool: &PgPool, catalog: &Catalog) -> anyhow::Result<i64> {
    let (user_id, team_id) = catalog.owner();
    let count = sqlx::query_scalar!(
        r#"
        SELECT count(*) AS "count!" FROM property_options
        WHERE property_definition_id = $3
            AND owner_user_id IS NOT DISTINCT FROM $1
            AND owner_team_id IS NOT DISTINCT FROM $2
        "#,
        user_id,
        team_id,
        SystemPropertyKey::STATUS_UUID,
    )
    .fetch_one(pool)
    .await?;
    Ok(count)
}

/// Runs every catalog, two per page.
async fn run_all(pool: &PgPool, system: &[Uuid], direction: Direction) -> anyhow::Result<u64> {
    let mut moved = 0;
    let mut after = None;
    loop {
        let page = catalogs_after(pool, after.as_ref(), 2).await?;
        let Some(last) = page.last().cloned() else {
            return Ok(moved);
        };
        for catalog in &page {
            moved += run_catalog(pool, system, catalog, direction).await?;
        }
        after = Some(last);
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("status_catalogs"))
)]
async fn pages_personal_catalogs_then_each_team_once(pool: PgPool) -> anyhow::Result<()> {
    let personal = Catalog::Personal(USER.to_owned());
    assert_eq!(
        catalogs_after(&pool, None, 2).await?,
        vec![personal.clone()]
    );
    let first = catalogs_after(&pool, Some(&personal), 2).await?;
    assert_eq!(
        first,
        vec![Catalog::Team(TEAMS[0]), Catalog::Team(TEAMS[1])]
    );
    let rest = catalogs_after(&pool, first.last(), 2).await?;
    assert_eq!(rest, vec![Catalog::Team(TEAMS[2])]);
    assert!(catalogs_after(&pool, rest.last(), 2).await?.is_empty());
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("status_catalogs"))
)]
async fn switch_and_undo_follow_each_copy_to_its_source_and_repeat_as_no_ops(
    pool: PgPool,
) -> anyhow::Result<()> {
    let system = system_options(&pool).await?;
    let personal = Catalog::Personal(USER.to_owned());
    let team = Catalog::Team(TEAMS[0]);
    assert_eq!(
        tasks_to_move(&pool, &system, &team, Direction::Switch).await?,
        2
    );

    assert_eq!(run_all(&pool, &system, Direction::Switch).await?, 3);
    for catalog in [&personal, &team, &Catalog::Team(TEAMS[2])] {
        assert_eq!(catalog_option_count(&pool, catalog).await?, 7);
    }
    let (id, name, user_id, _) = status_of(&pool, PERSONAL_TASK).await?.expect("status");
    assert_ne!(id, StatusOption::InProgress.uuid());
    assert_eq!(
        (name.as_str(), user_id.as_deref()),
        ("In Progress", Some(USER))
    );
    let (_, name, _, team_id) = status_of(&pool, TEAM_TASK).await?.expect("status");
    assert_eq!((name.as_str(), team_id), ("Completed", Some(TEAMS[0])));
    assert_eq!(
        stored_facts(&pool, TEAM_TASK).await?,
        (
            Some("completed".to_owned()),
            Some(StatusOption::Completed.uuid())
        )
    );
    let (id, ..) = status_of(&pool, SYSTEM_TASK).await?.expect("status");
    assert_eq!(id, StatusOption::NotStarted.uuid());
    assert!(status_of(&pool, UNSET_TASK).await?.is_none());

    // A copy keeps its link through a rename: a rerun copies nothing again,
    // and undo still finds the copy's source.
    sqlx::query!(
        "UPDATE property_options SET string_value = 'Done' WHERE owner_team_id = $1 AND source_option_id = $2",
        TEAMS[0],
        StatusOption::Completed.uuid(),
    )
    .execute(&pool)
    .await?;
    assert_eq!(run_all(&pool, &system, Direction::Switch).await?, 0);
    assert_eq!(catalog_option_count(&pool, &team).await?, 7);

    assert_eq!(
        tasks_to_move(&pool, &system, &team, Direction::Undo).await?,
        2
    );
    assert_eq!(run_all(&pool, &system, Direction::Undo).await?, 3);
    assert_eq!(run_all(&pool, &system, Direction::Undo).await?, 0);
    let (id, ..) = status_of(&pool, PERSONAL_TASK).await?.expect("status");
    assert_eq!(id, StatusOption::InProgress.uuid());
    let (id, ..) = status_of(&pool, TEAM_TASK).await?.expect("status");
    assert_eq!(id, StatusOption::Completed.uuid());
    assert_eq!(
        stored_facts(&pool, TEAM_TASK).await?,
        (Some("completed".to_owned()), None)
    );

    // The copies stay, and the next switch reuses them.
    assert_eq!(run_all(&pool, &system, Direction::Switch).await?, 3);
    assert_eq!(catalog_option_count(&pool, &team).await?, 7);
    Ok(())
}
