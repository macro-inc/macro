use super::*;
use macro_user_id::cowlike::CowLike;

fn agent(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@agents.macro.invalid"))
        .unwrap()
        .into_owned()
}

fn entry(name: &str, description: &str) -> StdioCatalogEntry {
    StdioCatalogEntry {
        name: StdioServerName::try_new(name.to_owned()).unwrap(),
        description: description.to_owned(),
    }
}

async fn seeded(pool: &PgPool) -> PgStdioServers {
    sqlx::raw_sql(include_str!("teammates.sql"))
        .execute(pool)
        .await
        .unwrap();
    PgStdioServers::new(pool.clone())
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_report_replaces_the_catalog_and_keeps_the_owners_settings(pool: PgPool) {
    let servers = seeded(&pool).await;
    servers
        .report(
            &agent("one"),
            &[entry("github", "GitHub"), entry("sqlite", "SQLite")],
        )
        .await
        .unwrap();
    let sqlite = StdioServerName::try_new("sqlite".to_owned()).unwrap();
    assert!(
        servers
            .set_enabled(&agent("one"), &sqlite, true)
            .await
            .unwrap()
    );

    let reported = servers
        .report(&agent("one"), &[entry("sqlite", "SQLite")])
        .await
        .unwrap();

    assert_eq!(
        reported,
        vec![StdioServer {
            name: sqlite.clone(),
            description: "SQLite".to_owned(),
            enabled: true,
        }]
    );
    let github = StdioServerName::try_new("github".to_owned()).unwrap();
    assert!(
        !servers
            .set_enabled(&agent("one"), &github, true)
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn each_teammate_keeps_its_own_servers(pool: PgPool) {
    let servers = seeded(&pool).await;
    servers
        .report(&agent("one"), &[entry("sqlite", "SQLite")])
        .await
        .unwrap();
    servers.report(&agent("two"), &[]).await.unwrap();
    let sqlite = StdioServerName::try_new("sqlite".to_owned()).unwrap();

    assert!(
        !servers
            .set_enabled(&agent("two"), &sqlite, true)
            .await
            .unwrap()
    );
    assert!(servers.list(&agent("two")).await.unwrap().is_empty());
    assert_eq!(servers.list(&agent("one")).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn removing_a_teammate_removes_its_servers(pool: PgPool) {
    let servers = seeded(&pool).await;
    servers
        .report(&agent("one"), &[entry("sqlite", "SQLite")])
        .await
        .unwrap();

    sqlx::raw_sql("DELETE FROM team_agents WHERE user_id = 'macro|one@agents.macro.invalid'")
        .execute(&pool)
        .await
        .unwrap();

    assert!(servers.list(&agent("one")).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_changed_description_turns_a_server_off(pool: PgPool) {
    let servers = seeded(&pool).await;
    servers
        .report(&agent("one"), &[entry("sqlite", "SQLite")])
        .await
        .unwrap();
    let sqlite = StdioServerName::try_new("sqlite".to_owned()).unwrap();
    servers
        .set_enabled(&agent("one"), &sqlite, true)
        .await
        .unwrap();

    let same = servers
        .report(&agent("one"), &[entry("sqlite", "SQLite")])
        .await
        .unwrap();
    let changed = servers
        .report(&agent("one"), &[entry("sqlite", "SQLite, and the shell")])
        .await
        .unwrap();

    assert!(same[0].enabled);
    assert!(!changed[0].enabled);
}
