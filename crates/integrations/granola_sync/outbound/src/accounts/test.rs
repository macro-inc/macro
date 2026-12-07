use super::*;
use macro_user_id::cowlike::CowLike;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@test.com"))
        .unwrap()
        .into_owned()
}

fn accounts(
    fake: &FakeConnectors,
) -> ConnectedAccounts<connectors_outbound::composition::Connectors> {
    ConnectedAccounts(Arc::new(fake.build()))
}

#[tokio::test]
async fn a_granola_connection_with_api_access_syncs() {
    let fake = FakeConnectors::new()
        .with_connection(&user("a"), FakeConnection::app("granola"))
        .with_connection(&user("b"), FakeConnection::app("granola").disabled());
    let accounts = accounts(&fake);

    assert!(accounts.connected(&user("a")).await.unwrap());
    assert!(!accounts.connected(&user("b")).await.unwrap());
    assert!(!accounts.connected(&user("c")).await.unwrap());
    assert_eq!(accounts.holders().await.unwrap(), vec![user("a")]);
}

/// A Granola connection with tools only gives no API access, and a user
/// off the connector service's rollout holds no counted Granola connection:
/// neither syncs.
#[tokio::test]
async fn granola_sync_is_off_without_api_access() {
    let tools_only = FakeConnectors::new()
        .with_service_app("granola", false)
        .with_connection(&user("a"), FakeConnection::app("granola"));
    let unflagged = FakeConnectors::new()
        .with_connector_service_off(&user("a"))
        .with_connection(&user("a"), FakeConnection::app("granola"));

    for fake in [tools_only, unflagged] {
        let accounts = accounts(&fake);
        assert!(!accounts.connected(&user("a")).await.unwrap());
        assert!(accounts.holders().await.unwrap().is_empty());
    }
}

mod reconcile;
