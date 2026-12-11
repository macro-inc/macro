use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn connection_updates_stay_with_the_user_and_preserve_the_name(pool: PgPool) {
    let owner = parse_user("macro|owner@example.com").unwrap();
    let other = parse_user("macro|other@example.com").unwrap();
    let repo = ConnectionsRepo::new(pool);
    for user in [&owner, &other] {
        repo.put(&ConnectionRow {
            user: user.clone(),
            provider_id: "notion".into(),
            server_name: "Notion".into(),
            grant_id: "g1".into(),
            enabled: true,
        })
        .await
        .unwrap();
    }
    repo.rename(&owner, &["notion"], "Mine").await.unwrap();
    repo.set_enabled(&owner, &["notion"], false).await.unwrap();
    assert_eq!(
        repo.holders(&["notion"]).await.unwrap(),
        vec![other.clone()]
    );
    repo.put(&ConnectionRow {
        user: owner.clone(),
        provider_id: "notion".into(),
        server_name: "Notion".into(),
        grant_id: "g2".into(),
        enabled: true,
    })
    .await
    .unwrap();
    let rows = repo.list(&owner).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].server_name, "Mine");
    assert_eq!(rows[0].grant_id, "g2");
    assert!(rows[0].enabled);
    repo.delete(&owner, &["notion"]).await.unwrap();
    assert!(repo.list(&owner).await.unwrap().is_empty());
    let other_rows = repo.list(&other).await.unwrap();
    assert_eq!(other_rows.len(), 1);
    assert_eq!(other_rows[0].grant_id, "g1");
    assert_eq!(other_rows[0].server_name, "Notion");
}
