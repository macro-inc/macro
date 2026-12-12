use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

fn row(user: &MacroUserIdStr<'static>, connected_account_id: &str) -> ComposioRow {
    ComposioRow {
        integration_id: None,
        user: user.clone(),
        app_slug: "hubspot".into(),
        server_name: "HubSpot".into(),
        auth_config_id: "ac_hubspot".into(),
        connected_account_id: connected_account_id.into(),
        enabled: true,
    }
}

/// Rows stay with their user; reconnecting answers the replaced connection
/// id, keeps the user's name and turns the row back on.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../integrations/outbound/fixtures",
        scripts("users", "connector_users")
    )
)]
async fn rows_stay_with_their_user_and_reconnecting_answers_the_old_id(pool: PgPool) {
    let owner = parse_user("macro|owner@example.com").unwrap();
    let other = parse_user("macro|other@example.com").unwrap();
    let repo = ComposioRepo::new(pool);

    assert_eq!(repo.upsert(&row(&owner, "c1")).await.unwrap(), None);
    assert_eq!(repo.upsert(&row(&other, "o1")).await.unwrap(), None);
    repo.rename(&owner, &["hubspot"], "Mine").await.unwrap();
    assert_eq!(
        repo.set_enabled(&owner, &["hubspot"], false).await.unwrap(),
        1
    );
    assert_eq!(
        repo.holders(&["hubspot"]).await.unwrap(),
        vec![other.clone()]
    );

    assert_eq!(
        repo.upsert(&row(&owner, "c2")).await.unwrap().as_deref(),
        Some("c1")
    );
    assert_eq!(repo.upsert(&row(&owner, "c2")).await.unwrap(), None);

    let rows = repo.list(&owner).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].server_name, "Mine");
    assert_eq!(rows[0].connected_account_id, "c2");
    assert!(rows[0].enabled);

    repo.delete(&owner, &["hubspot"]).await.unwrap();
    assert!(repo.list(&owner).await.unwrap().is_empty());
    assert_eq!(
        repo.list(&other).await.unwrap()[0].connected_account_id,
        "o1"
    );
    assert_eq!(repo.rename(&owner, &["hubspot"], "x").await.unwrap(), 0);
}
