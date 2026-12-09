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
    // Stripe's native overlay no longer counts for Stripe: the connector
    // serves it and the user hasn't connected it there. The direct
    // connection is kept as a server added by URL.
    assert_eq!(connections.status(&app_key("stripe")), Status::NotConnected);
    assert_eq!(
        connections.status(&server_key(STRIPE_SERVER)),
        Status::Connected
    );
    let names: Vec<_> = connections
        .handles()
        .map(|handle| handle.key().to_string())
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
}

/// A connection the user made straight to an overlaid app's own server
/// keeps working on the flag, as a server added by URL: it lists, and its
/// tools run. Connecting the app itself goes to the connector.
#[tokio::test]
async fn flag_on_keeps_a_direct_connection_and_connects_the_app_through_the_connector() {
    let mut direct = row(SourceKind::Native, server_key(STRIPE_SERVER));
    direct.name = "Stripe".to_owned();
    direct.tools = vec!["charges".to_owned()];
    let world = World::new().holding(direct).flagged(&user());
    let connectors = world.connectors();

    let listing = connectors.list(&user()).await.unwrap();
    assert_eq!(
        listed(&listing),
        [(STRIPE_SERVER.to_owned(), Status::Connected)]
    );

    let connections = connectors.connections(&user()).await.unwrap();
    let handles: Vec<McpHandle<McpServer>> = connections.handles().cloned().collect();
    assert_eq!(handles.len(), 1);
    assert_eq!(*handles[0].key(), server_key(STRIPE_SERVER));
    let tools = connectors.toolset(&handles).await;
    let names: Vec<String> = tools.catalog().into_iter().map(|tool| tool.name).collect();
    assert_eq!(names, ["mcp__Stripe__charges"]);
    let answer = ToolSet::<()>::dispatch_tool_call(
        &tools,
        (),
        ai_toolset::RequestContext::new(user()),
        "mcp__Stripe__charges",
        &serde_json::json!({}),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(answer.to_string().contains("Stripe:charges"));

    let connect = connectors
        .start_connect(&user(), &app_key("stripe"), ConnectingFor::Themselves)
        .await
        .unwrap();
    let ConnectStep::OpenUrl(url) = connect else {
        panic!("fake sources open URLs");
    };
    assert_eq!(url.query(), Some("source=ConnectV2&key=stripe"));

    // Managed as the server it now lists as.
    connectors
        .set_enabled(&user(), &server_key(STRIPE_SERVER), false)
        .await
        .unwrap();
    assert!(world.rows().iter().all(|row| !row.enabled));
}

/// Flag off, the same direct connection is the app, as before.
#[tokio::test]
async fn flag_off_a_direct_connection_is_its_app() {
    let world = World::new().holding(row(SourceKind::Native, server_key(STRIPE_SERVER)));

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(listed(&listing), [("stripe".to_owned(), Status::Connected)]);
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
async fn flag_on_listing_without_the_connectors_catalog_keeps_everything_else() {
    // Macro can't read the connector's catalog (its client login refused,
    // a 5xx, unreachable): the listing leaves the connector's connections
    // out and still lists GitHub and the server added by URL.
    let world = holding_everywhere()
        .flagged(&user())
        .catalog_down(SourceKind::ConnectV2);

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        status_in(&listing, &app_key("github")),
        Some(Status::Connected)
    );
    assert_eq!(
        status_in(&listing, &server_key("https://tools.example.com/mcp")),
        Some(Status::Connected)
    );
    assert_eq!(status_in(&listing, &app_key("linear")), None);
}

#[tokio::test]
async fn flag_on_listing_still_fails_when_a_store_is_down() {
    let world = holding_everywhere()
        .flagged(&user())
        .source_down(SourceKind::ConnectV2);

    assert!(world.connectors().list(&user()).await.is_err());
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
        catalog_down: Vec::new(),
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

/// A user who holds Google Drive through Pipedream and Google through the
/// connector, as a Drive import finds them.
fn holding_google_both_ways() -> World {
    World::new()
        .holding(row(SourceKind::Pipedream, app_key("google_drive")))
        .holding(row(SourceKind::ConnectV2, app_key("google")))
}

#[tokio::test]
async fn flag_off_drive_api_is_pipedreams_google_drive() {
    let world = holding_google_both_ways();

    let api = world
        .connectors()
        .connection(&user(), &app("google_drive"))
        .await
        .unwrap()
        .expect("Pipedream's Google Drive");

    assert_eq!(api.app(), &app("google_drive"));
}

#[tokio::test]
async fn flag_off_drive_api_never_reaches_the_connectors_google() {
    let world = World::new().holding(row(SourceKind::ConnectV2, app_key("google")));

    let api = world
        .connectors()
        .connection(&user(), &app("google_drive"))
        .await
        .unwrap();

    assert!(api.is_none());
}

#[tokio::test]
async fn flag_on_drive_api_is_the_connectors_google() {
    let world = holding_google_both_ways().flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("google_drive"))
        .await
        .unwrap()
        .expect("the connector's Google");

    assert_eq!(api.app(), &app("google"));
}

#[tokio::test]
async fn flag_on_drive_api_never_reaches_pipedream() {
    let world = World::new()
        .holding(row(SourceKind::Pipedream, app_key("google_drive")))
        .flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("google_drive"))
        .await
        .unwrap();

    assert!(api.is_none());
}

#[tokio::test]
async fn flag_on_a_product_the_provider_does_not_list_is_not_reached() {
    // Google lists drive, docs and sheets; Gmail is not one of its servers.
    let world = holding_google_both_ways().flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("google_gmail"))
        .await
        .unwrap();

    assert!(api.is_none());
}

fn holder_users(holders: &[ApiHandle]) -> Vec<(String, String)> {
    let mut users: Vec<_> = holders
        .iter()
        .map(|handle| (handle.user().to_string(), handle.app().to_string()))
        .collect();
    users.sort();
    users
}

/// A Drive sync's holders: the flagged user through the connector's Google,
/// the other through Pipedream's Google Drive.
#[tokio::test]
async fn drive_holders_are_each_users_counted_connection() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("google")))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::Pipedream,
            app_key("google_drive"),
            true,
        ))
        .flagged(&user());

    let holders = world
        .connectors()
        .holders(&app("google_drive"))
        .await
        .unwrap();

    assert_eq!(
        holder_users(&holders),
        [
            (other_user().to_string(), "google_drive".to_owned()),
            (user().to_string(), "google".to_owned()),
        ]
    );
}

#[tokio::test]
async fn flag_off_drive_holders_leave_out_the_connectors_google() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("google")))
        .holding(FakeRow::new(
            other_user(),
            SourceKind::Pipedream,
            app_key("google_drive"),
            true,
        ));

    let holders = world
        .connectors()
        .holders(&app("google_drive"))
        .await
        .unwrap();

    assert_eq!(
        holder_users(&holders),
        [(other_user().to_string(), "google_drive".to_owned())]
    );
}

fn opened(step: ConnectStep) -> String {
    match step {
        ConnectStep::OpenUrl(url) => url.query().unwrap_or_default().to_owned(),
        ConnectStep::EmbeddedDialog { .. } | ConnectStep::NangoConnect { .. } => {
            panic!("fake sources open URLs")
        }
    }
}

#[tokio::test]
async fn flag_on_connecting_drive_connects_the_connectors_google() {
    let world = World::new().flagged(&user());

    let step = world
        .connectors()
        .start_connect(&user(), &app_key("google_drive"), ConnectingFor::Themselves)
        .await
        .unwrap();

    assert_eq!(opened(step), "source=ConnectV2&key=google");
}

#[tokio::test]
async fn flag_on_reconnecting_drive_steps_up_the_held_google() {
    let mut google = row(SourceKind::ConnectV2, app_key("google"));
    google.grant = GrantState::NeedsScope;
    let world = World::new().holding(google).flagged(&user());
    let connectors = world.connectors();

    let step = connectors
        .start_connect(&user(), &app_key("google_drive"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(step), "source=ConnectV2&key=google");

    let connected = connectors
        .complete_connect(&user(), &app("google_drive"))
        .await
        .unwrap();
    assert_eq!(connected.key(), &app_key("google"));
    assert_eq!(connected.status(), Status::Connected);
    let api = connectors
        .connection(&user(), &app("google_drive"))
        .await
        .unwrap()
        .expect("Drive through Google");
    assert_eq!(api.app(), &app("google"));
}

#[tokio::test]
async fn flag_off_connecting_drive_goes_through_pipedream() {
    let world = World::new();

    let step = world
        .connectors()
        .start_connect(&user(), &app_key("google_drive"), ConnectingFor::Themselves)
        .await
        .unwrap();

    assert_eq!(opened(step), "source=Pipedream&key=google_drive");
}

// The apps a flagged user should reconnect.

fn named(mut row: FakeRow, name: &str) -> FakeRow {
    row.name = name.to_owned();
    row
}

fn replaced_names(replaced: &[ReplacedConnection]) -> Vec<(String, String)> {
    replaced
        .iter()
        .map(|replaced| (replaced.app().to_string(), replaced.name().to_owned()))
        .collect()
}

/// Notion, Asana and Slack (stored as `slack_v2`) through Pipedream.
fn held_through_pipedream() -> World {
    World::new()
        .holding(named(
            row(SourceKind::Pipedream, app_key("notion")),
            "Notion",
        ))
        .holding(named(row(SourceKind::Pipedream, app_key("asana")), "Asana"))
        .holding(named(
            row(SourceKind::Pipedream, app_key("slack_v2")),
            "Slack",
        ))
}

#[tokio::test]
async fn flag_on_lists_the_pipedream_apps_to_reconnect_by_name() {
    let world = held_through_pipedream().flagged(&user());

    let replaced = world.connectors().replaced(&user()).await.unwrap();

    assert_eq!(
        replaced_names(&replaced),
        [
            ("asana".to_owned(), "Asana".to_owned()),
            ("notion".to_owned(), "Notion".to_owned()),
            ("slack".to_owned(), "Slack".to_owned()),
        ]
    );
}

#[tokio::test]
async fn flag_on_leaves_out_apps_connected_again_and_ones_turned_off() {
    let mut asana = named(row(SourceKind::Pipedream, app_key("asana")), "Asana");
    asana.enabled = false;
    let world = World::new()
        .holding(named(
            row(SourceKind::Pipedream, app_key("notion")),
            "Notion",
        ))
        .holding(asana)
        .holding(named(
            row(SourceKind::Pipedream, app_key("slack_v2")),
            "Slack",
        ))
        // Slack connected again through Nango, which this world's model
        // designates over the connector for Slack.
        .holding(row(SourceKind::Nango, app_key("slack")))
        .nango_flagged(&user());

    let replaced = world.connectors().replaced(&user()).await.unwrap();

    assert_eq!(
        replaced_names(&replaced),
        [("notion".to_owned(), "Notion".to_owned())]
    );
}

#[tokio::test]
async fn flag_on_without_pipedream_connections_lists_nothing() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("linear")))
        .holding(row(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ))
        .flagged(&user());

    let replaced = world.connectors().replaced(&user()).await.unwrap();

    assert!(replaced.is_empty(), "{replaced:?}");
}

#[tokio::test]
async fn flag_off_lists_nothing_to_reconnect() {
    let world = held_through_pipedream();

    let replaced = world.connectors().replaced(&user()).await.unwrap();

    assert!(replaced.is_empty(), "{replaced:?}");
}

#[tokio::test]
async fn a_failed_flag_read_lists_nothing_to_reconnect() {
    let world = held_through_pipedream().flag_failing(&user());

    let replaced = world.connectors().replaced(&user()).await.unwrap();

    assert!(replaced.is_empty(), "{replaced:?}");
}

#[tokio::test]
async fn another_users_pipedream_connections_are_not_theirs_to_reconnect() {
    let world = held_through_pipedream().flagged(&other_user());

    let replaced = world.connectors().replaced(&other_user()).await.unwrap();

    assert!(replaced.is_empty(), "{replaced:?}");
}
