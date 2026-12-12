//! The services through the shared fake, over the three sources it builds.
//! Each use case has a case it allows and one it refuses. The rules
//! themselves are tested in `integrations_core` over neutral sources; these
//! check the fake puts each connection where the catalog serves it, and the
//! catalog statuses as a consumer sees them.

use crate::fake::{FakeConnection, FakeConnectors, HOSTED, NATIVE};
use ai_toolset::ToolSet;
use integrations_core::models::{
    AddedBy, AgentAccount, ConnectStep, ConnectingFor, ConnectorId, ConnectorKey, ConnectorsError,
    ServerUrl, Sought, Status,
};
use integrations_core::served::Actor;
use integrations_core::service::{
    ApiConnectionsService, ConnectionManagementService, McpConnectionsService,
};
use integrations_core::serving::{NoticeKind, ServingStatus};
use macro_user_id::user_id::MacroUserIdStr;

const STRIPE_SERVER: &str = "https://mcp.stripe.com/";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn app_key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(app(slug))
}

fn notices(connectors: &[integrations_core::models::Connector], slug: &str) -> Vec<NoticeKind> {
    connectors
        .iter()
        .find(|connector| *connector.key() == app_key(slug))
        .map(|connector| {
            connector
                .notices()
                .iter()
                .map(|notice| notice.kind)
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn a_held_catalog_app_is_connected_with_mcp_and_api() {
    let connectors = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(
            &user(),
            FakeConnection::app("linear").with_tools(&["issues"]),
        )
        .build();

    let listed = connectors.list(&user()).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status(), Status::Connected);
    assert!(listed[0].surfaces().api());

    let mcp = connectors.connections(&user(), Actor::User).await.unwrap();
    assert_eq!(mcp.status(&app_key("linear")), Status::Connected);
    let tools = connectors
        .toolset(&mcp.handles().cloned().collect::<Vec<_>>())
        .await;
    assert!(
        !ToolSet::<()>::request_schemas(&tools)
            .unwrap_or_default()
            .is_empty()
    );

    let api = connectors
        .connection(
            &user(),
            &app("linear"),
            Actor::Import {
                job: "job-1".into(),
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        api.actor(),
        &Actor::Import {
            job: "job-1".into()
        }
    );
}

#[tokio::test]
async fn an_unheld_app_has_no_api_connection() {
    let connectors = FakeConnectors::new().with_catalog_app("linear").build();

    let api = connectors
        .connection(&user(), &app("linear"), Actor::User)
        .await
        .unwrap();
    assert!(api.is_none());
}

#[tokio::test]
async fn a_vendor_server_connection_is_its_app_with_mcp_only() {
    let connectors = FakeConnectors::new()
        .with_overlay("stripe", STRIPE_SERVER)
        .with_connection(&user(), FakeConnection::app("stripe"))
        .build();

    let mcp = connectors
        .connections_to(&user(), Sought::App(&app("stripe")), Actor::User)
        .await
        .unwrap();
    assert_eq!(mcp.handles().count(), 1);
    let api = connectors
        .connection(&user(), &app("stripe"), Actor::User)
        .await
        .unwrap();
    assert!(api.is_none());
}

#[tokio::test]
async fn a_server_added_by_url_lists_and_an_agent_may_add_only_public_https() {
    let connectors = FakeConnectors::new().build();
    let wiki = ServerUrl::parse("https://wiki.example.com/mcp").unwrap();

    connectors
        .add_server(&user(), wiki.clone(), "Wiki", AddedBy::Agent, None)
        .await
        .unwrap();
    let servers = connectors
        .connections_to(&user(), Sought::Servers, Actor::User)
        .await
        .unwrap();
    assert!(servers.destinations().contains(&ConnectorKey::Server(wiki)));

    let local = ServerUrl::parse("http://localhost:9/mcp").unwrap();
    assert!(
        connectors
            .add_server(&user(), local, "Local", AddedBy::Agent, None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn disabling_renaming_and_removing_change_the_next_answer() {
    let connectors = FakeConnectors::new()
        .with_connection(&user(), FakeConnection::app("notion"))
        .build();

    connectors
        .set_enabled(&user(), &app_key("notion"), false)
        .await
        .unwrap();
    connectors
        .rename(&user(), &app_key("notion"), "Team wiki")
        .await
        .unwrap();
    let listed = connectors.list(&user()).await.unwrap();
    assert_eq!(listed[0].status(), Status::Disabled);
    assert_eq!(listed[0].name(), "Team wiki");

    connectors
        .remove(&user(), &app_key("notion"))
        .await
        .unwrap();
    assert!(connectors.list(&user()).await.unwrap().is_empty());
    assert!(matches!(
        connectors.remove(&user(), &app_key("notion")).await,
        Err(ConnectorsError::NotFound(_))
    ));
}

#[tokio::test]
async fn connecting_goes_through_the_serving_source() {
    let connectors = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_overlay("stripe", STRIPE_SERVER)
        .build();

    let step = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = step else {
        panic!("expected a consent page, got {step:?}");
    };
    assert!(url.as_str().contains(&format!("source={HOSTED}")));

    let step = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves)
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = step else {
        panic!("expected a sign-in page, got {step:?}");
    };
    assert!(url.as_str().contains(&format!("source={NATIVE}")));

    let connected = connectors
        .complete_connect(&user(), &app("linear"))
        .await
        .unwrap();
    assert_eq!(connected.status(), Status::Connected);
}

#[tokio::test]
async fn the_github_link_connects_only_the_signed_in_account() {
    let connectors = FakeConnectors::new().build();

    assert!(
        connectors
            .start_connect(&user(), &app_key("github"), ConnectingFor::Themselves)
            .await
            .is_ok()
    );
    assert!(matches!(
        connectors
            .start_connect(&user(), &app_key("github"), ConnectingFor::ManagedAccount)
            .await,
        Err(ConnectorsError::SignedInAccountOnly(_))
    ));
}

#[tokio::test]
async fn an_app_nothing_serves_is_not_connectable() {
    let connectors = FakeConnectors::new().with_catalog_app("linear").build();

    assert!(connectors.connectable(&app("linear")).await.unwrap());
    assert!(!connectors.connectable(&app("nowhere")).await.unwrap());
}

#[tokio::test]
async fn a_providers_endpoints_are_reached_through_its_one_connection() {
    let connectors = FakeConnectors::new()
        .with_connector_provider("google", true, &["drive", "gmail"])
        .with_connection(&user(), FakeConnection::app("google"))
        .build();

    let google = connectors
        .connection(&user(), &app("google"), Actor::User)
        .await
        .unwrap();
    assert!(google.is_some());
    let holders = connectors
        .holders(
            &app("google"),
            Actor::Sync {
                integration: app("google"),
            },
        )
        .await
        .unwrap();
    assert_eq!(holders.len(), 1);
    // No product of it is in the catalog.
    assert!(!connectors.connectable(&app("google_drive")).await.unwrap());
}

#[tokio::test]
async fn holders_are_only_users_with_an_enabled_api_connection() {
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap();
    let connectors = FakeConnectors::new()
        .with_catalog_app("granola")
        .with_connection(&user(), FakeConnection::app("granola"))
        .with_connection(&other, FakeConnection::app("granola").disabled())
        .build();

    let holders = connectors
        .holders(
            &app("granola"),
            Actor::Sync {
                integration: app("granola"),
            },
        )
        .await
        .unwrap();
    assert_eq!(holders.len(), 1);
    assert_eq!(holders[0].user(), &user());
}

#[tokio::test]
async fn a_degraded_source_keeps_serving_with_an_outage_notice() {
    let connectors = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_source_status(HOSTED, ServingStatus::Degraded, Some("Slow right now"))
        .with_connection(&user(), FakeConnection::app("linear"))
        .build();

    let listed = connectors.list(&user()).await.unwrap();
    assert_eq!(listed[0].status(), Status::Connected);
    assert_eq!(notices(&listed, "linear"), vec![NoticeKind::Outage]);
    assert!(connectors.connectable(&app("linear")).await.unwrap());
}

#[tokio::test]
async fn a_deprecating_row_still_works_and_offers_an_upgrade() {
    let connectors = FakeConnectors::new()
        .with_overlay("linear", "https://mcp.linear.app/")
        .with_catalog_app("linear")
        .with_connection(&user(), FakeConnection::server("https://mcp.linear.app/"))
        .build();

    let listed = connectors.list(&user()).await.unwrap();
    assert_eq!(
        notices(&listed, "linear"),
        vec![NoticeKind::UpgradeAvailable]
    );
    assert_eq!(listed[0].status(), Status::Connected);
}

#[tokio::test]
async fn a_deprecated_row_must_reconnect_and_is_not_dialed() {
    let connectors = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_row_status("linear", ServingStatus::Deprecated, None)
        .with_connection(&user(), FakeConnection::app("linear"))
        .build();

    let listed = connectors.list(&user()).await.unwrap();
    assert!(notices(&listed, "linear").contains(&NoticeKind::MustReconnect));
    let mcp = connectors.connections(&user(), Actor::User).await.unwrap();
    assert_eq!(mcp.handles().count(), 0);
}

#[tokio::test]
async fn removing_everything_removes_each_connection_and_no_one_elses() {
    let agent = MacroUserIdStr::parse_from_str("macro|teammate@agents.macro.invalid").unwrap();
    let connectors = FakeConnectors::new()
        .with_overlay("stripe", STRIPE_SERVER)
        .with_connection(&agent, FakeConnection::app("notion"))
        .with_connection(&agent, FakeConnection::app("github"))
        .with_connection(&agent, FakeConnection::app("stripe"))
        .with_connection(&user(), FakeConnection::app("notion"))
        .build();

    let closed = connectors
        .remove_all(&AgentAccount::new(agent.clone()).unwrap())
        .await;

    assert_eq!(closed.removed.len(), 3);
    assert!(closed.failure.is_none());
    assert!(connectors.list(&agent).await.unwrap().is_empty());
    assert_eq!(connectors.list(&user()).await.unwrap().len(), 1);
}
