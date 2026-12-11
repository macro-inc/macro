use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;

const USER: &str = "macro|owner@example.com";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(USER).unwrap().into_owned()
}

async fn insert(pool: &PgPool, slug: &str, account: &str, enabled: bool, provider: &str) {
    sqlx::query!(
        "INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, enabled, provider) VALUES ($1, $2, $3, $4, $5, $6)",
        USER,
        slug,
        format!("{slug} name"),
        account,
        enabled,
        provider,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn stored(pool: &PgPool) -> Vec<(String, String, String, bool, String)> {
    sqlx::query!(
        "SELECT app_slug, server_name, account_id, enabled, provider FROM pipedream_mcp_connections WHERE user_id = $1 ORDER BY app_slug",
        USER,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.app_slug, row.server_name, row.account_id, row.enabled, row.provider))
    .collect()
}

fn slugs(rows: &[PipedreamRow]) -> Vec<&str> {
    rows.iter().map(|row| row.app_slug.as_str()).collect()
}

/// The repository reads and changes only Pipedream's rows, never the rows
/// the original Macro Connect left (`provider = 'connect'`).
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn it_sees_and_changes_only_pipedreams_rows(pool: PgPool) {
    insert(&pool, "linear", "apn_linear", true, "pipedream").await;
    insert(&pool, "slack_v2", "apn_slack", false, "pipedream").await;
    insert(&pool, "notion", "notion", true, "connect").await;
    let repo = PipedreamRepo::new(pool.clone());

    assert_eq!(
        slugs(&repo.list(&user()).await.unwrap()),
        ["linear", "slack_v2"]
    );
    assert_eq!(
        repo.set_enabled(&user(), &["notion"], false).await.unwrap(),
        0
    );
    assert_eq!(repo.rename(&user(), &["notion"], "Mine").await.unwrap(), 0);
    repo.delete(&user(), &["notion"]).await.unwrap();

    assert_eq!(
        repo.set_enabled(&user(), &["slack_v2"], true)
            .await
            .unwrap(),
        1
    );
    assert_eq!(repo.rename(&user(), &["linear"], "Mine").await.unwrap(), 1);
    repo.delete(&user(), &["slack_v2"]).await.unwrap();

    assert_eq!(
        stored(&pool).await,
        vec![
            (
                "linear".into(),
                "Mine".into(),
                "apn_linear".into(),
                true,
                "pipedream".into()
            ),
            (
                "notion".into(),
                "notion name".into(),
                "notion".into(),
                true,
                "connect".into()
            ),
        ]
    );
}
