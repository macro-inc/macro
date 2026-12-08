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

/// A connection that holds Granola as tools only (its vendor's MCP server)
/// gives no Granola API access, so that user's sync is off.
#[tokio::test]
async fn granola_sync_is_off_for_a_tools_only_connection() {
    let tools_only = user("tools-only");
    let fake = FakeConnectors::new()
        .with_overlay("granola", "https://mcp.granola.ai/mcp")
        .with_connection(&tools_only, FakeConnection::app("granola"));
    let accounts = accounts(&fake);

    assert!(!accounts.connected(&tools_only).await.unwrap());
    assert!(accounts.holders().await.unwrap().is_empty());
}

mod reconcile;
