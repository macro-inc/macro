//! The services for users on and off the `connect-v2` flag: each side reads
//! only its own sources, so a user's connections on the other side are left
//! where they are.

use super::*;

/// A user who holds Linear through Pipedream and through the connector,
/// Stripe natively (its overlay), a server by URL, and GitHub.
fn holding_everywhere() -> World {
    World::new()
        .holding(row(SourceKind::Pipedream, app_key("linear")))
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .holding(row(SourceKind::GithubLink, app_key("github")))
}

fn listed(listing: &[Connector]) -> Vec<(String, Status)> {
    listing
        .iter()
        .map(|connector| (connector.key().to_string(), connector.status()))
        .collect()
}

#[tokio::test]
async fn flag_off_answers_as_before_the_connector_existed() {
    let with_connector = holding_everywhere();
    let without_connector = World::new()
        .holding(row(SourceKind::Pipedream, app_key("linear")))
        .holding(row(SourceKind::Native, server_key(STRIPE_SERVER)))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .holding(row(SourceKind::GithubLink, app_key("github")));

    let listing = with_connector.connectors().list(&user()).await.unwrap();
    let before = without_connector.connectors().list(&user()).await.unwrap();

    assert_eq!(listed(&listing), listed(&before));
    let api = with_connector
        .connectors()
        .connection(&user(), &app("linear"))
        .await
        .unwrap()
        .expect("Pipedream's API");
    assert_eq!(api.app(), &app("linear"));
}

#[tokio::test]
async fn flag_on_counts_the_connector_github_and_servers_only() {
    let world = holding_everywhere().flagged(&user());

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.status(&app_key("github")), Status::Connected);
    assert_eq!(
        connections.status(&server_key("https://tools.example.com/mcp")),
        Status::Connected
    );
    // Stripe's native overlay no longer counts; the connector serves Stripe
    // but the user hasn't connected it there.
    assert_eq!(connections.status(&app_key("stripe")), Status::NotConnected);
    let names: Vec<_> = connections
        .handles()
        .map(|handle| handle.key().to_string())
        .collect();
    assert_eq!(names.len(), 3, "{names:?}");
}

#[tokio::test]
async fn flag_on_never_reads_pipedream() {
    // Pipedream is down: a flagged user's listing doesn't notice.
    let world = holding_everywhere()
        .flagged(&user())
        .source_down(SourceKind::Pipedream);

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        status_in(&listing, &app_key("linear")),
        Some(Status::Connected)
    );
}

#[tokio::test]
async fn flag_off_never_reads_the_connector() {
    let world = holding_everywhere().source_down(SourceKind::ConnectV2);

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        status_in(&listing, &app_key("linear")),
        Some(Status::Connected)
    );
}

#[tokio::test]
async fn flag_on_removing_an_app_leaves_its_pipedream_connection() {
    let world = holding_everywhere().flagged(&user());

    world
        .connectors()
        .remove(&user(), &app_key("linear"))
        .await
        .unwrap();

    let linear: Vec<_> = world
        .rows()
        .into_iter()
        .filter(|row| row.key == app_key("linear"))
        .map(|row| row.source)
        .collect();
    assert_eq!(linear, [SourceKind::Pipedream]);
}

#[tokio::test]
async fn flag_off_removing_an_app_leaves_its_connector_connection() {
    let world = holding_everywhere();

    world
        .connectors()
        .remove(&user(), &app_key("linear"))
        .await
        .unwrap();

    let linear: Vec<_> = world
        .rows()
        .into_iter()
        .filter(|row| row.key == app_key("linear"))
        .map(|row| row.source)
        .collect();
    assert_eq!(linear, [SourceKind::ConnectV2]);
}

#[tokio::test]
async fn turning_the_flag_back_off_gives_pipedream_connections_back() {
    let on = holding_everywhere().flagged(&user());
    on.connectors()
        .set_enabled(&user(), &app_key("linear"), false)
        .await
        .unwrap();

    // The same store, flag off: Pipedream's Linear is untouched and usable.
    let off = World {
        store: on.store.clone(),
        flags: HashMap::new(),
        down: Vec::new(),
        removal_down: Vec::new(),
    };
    let connections = off.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
}

#[tokio::test]
async fn flag_on_connecting_goes_through_the_connector() {
    let world = World::new().flagged(&user());
    let connectors = world.connectors();
    let opened = |step: ConnectStep| match step {
        ConnectStep::OpenUrl(url) => url.query().unwrap_or_default().to_owned(),
        ConnectStep::EmbeddedDialog { .. } | ConnectStep::NangoConnect { .. } => {
            panic!("fake sources open URLs")
        }
    };

    let linear = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(linear), "source=ConnectV2&key=linear");

    let stripe = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(stripe), "source=ConnectV2&key=stripe");

    // Asana is Pipedream's alone: nothing serves it with the flag on.
    let asana = connectors
        .start_connect(&user(), &app_key("asana"), ConnectingFor::Themselves)
        .await
        .unwrap_err();
    assert!(matches!(asana, ConnectorsError::UnknownApp(_)));

    // GitHub stays the account link: its page, not the connector's.
    let github = connectors
        .start_connect(&user(), &app_key("github"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert!(!opened(github).contains("ConnectV2"));
}

#[tokio::test]
async fn a_failed_flag_read_is_off() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .flag_failing(&user());

    let connections = world.connectors().connections(&user()).await.unwrap();

    assert_eq!(connections.status(&app_key("linear")), Status::NotConnected);
}

#[tokio::test]
async fn flag_on_api_comes_from_the_connector() {
    let world = holding_everywhere().flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("linear"))
        .await
        .unwrap();

    assert!(api.is_some());
}

/// A provider whose client covers several products reaches each as its own
/// MCP server: one connection, every server's tools, named by server.
#[tokio::test]
async fn a_provider_with_several_mcp_servers_gives_every_servers_tools() {
    let mut acme = row(SourceKind::ConnectV2, app_key("linear"));
    acme.name = "Acme".to_owned();
    acme.tools = vec!["search".to_owned()];
    acme.servers = vec!["files".to_owned(), "docs".to_owned()];
    let world = World::new().holding(acme).flagged(&user());
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.handles().count(), 1);
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    let tools = connectors.toolset(&handles).await;

    let mut names: Vec<String> = tools.catalog().into_iter().map(|tool| tool.name).collect();
    names.sort();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|name| name.contains("files")), "{names:?}");
    assert!(names.iter().any(|name| name.contains("docs")), "{names:?}");
}

/// A connection a call was refused a scope through stays connected and
/// usable, says it needs more access, and connecting it again goes through
/// the connector (a step-up there, merged into the same grant).
#[tokio::test]
async fn a_connection_lacking_a_scope_stays_usable_and_asks_for_more_access() {
    let mut linear = row(SourceKind::ConnectV2, app_key("linear"));
    linear.grant = GrantState::NeedsScope;
    let world = World::new().holding(linear).flagged(&user());
    let connectors = world.connectors();

    let connections = connectors.connections(&user()).await.unwrap();
    assert_eq!(connections.status(&app_key("linear")), Status::Connected);
    assert_eq!(connections.handles().count(), 1);

    let listing = connectors.list(&user()).await.unwrap();
    let linear = listing
        .iter()
        .find(|connector| *connector.key() == app_key("linear"))
        .unwrap();
    assert!(linear.needs_more_access());
    assert_eq!(linear.status(), Status::Connected);

    let step = connectors
        .start_connect(&user(), &app_key("linear"), ConnectingFor::Themselves)
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = step else {
        panic!("a page to open");
    };
    assert_eq!(url.query(), Some("source=ConnectV2&key=linear"));
}
