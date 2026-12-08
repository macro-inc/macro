//! Section 2's rules, one named case per table cell and numbered rule, plus
//! properties over random inputs.

use super::*;
use crate::catalog::Overlays;
use crate::models::{
    ApiRequest, ApiResponse, PermitRefused, Selection, ServerUrl, Upstream,
};
use crate::ports::{ApiConnection, GrantState, McpConnection};

use std::sync::Arc;

/// Resolving never dials, so the tests need no real session type.
pub(super) struct NoSession;

mod properties;

/// A connection the rules may pick but no test dials.
struct Undialed;

#[async_trait::async_trait]
impl McpConnection<NoSession> for Undialed {
    async fn dial(&self) -> Result<NoSession, rootcause::Report> {
        Err(rootcause::report!("not dialed in rule tests"))
    }

    async fn upstream(&self) -> Result<Upstream, rootcause::Report> {
        Err(rootcause::report!("not addressed in rule tests"))
    }
}

#[async_trait::async_trait]
impl ApiConnection for Undialed {
    async fn call(&self, _request: ApiRequest) -> Result<ApiResponse, rootcause::Report> {
        Err(rootcause::report!("not called in rule tests"))
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn app_key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(app(slug))
}

fn server_key(url: &str) -> ConnectorKey {
    ConnectorKey::Server(ServerUrl::parse(url).unwrap())
}

const STRIPE_SERVER: &str = "https://mcp.stripe.com";
const FIGMA_SERVER: &str = "https://mcp.figma.com/mcp";
const ATLASSIAN_SERVER: &str = "https://mcp.atlassian.com/v1/sse";

/// Stripe and Figma are overlaid, and Jira and Confluence share one overlay
/// server.
fn overlays() -> Overlays {
    Overlays::new([
        (app("stripe"), ServerUrl::parse(STRIPE_SERVER).unwrap()),
        (app("figma"), ServerUrl::parse(FIGMA_SERVER).unwrap()),
        (app("jira"), ServerUrl::parse(ATLASSIAN_SERVER).unwrap()),
        (
            app("confluence"),
            ServerUrl::parse(ATLASSIAN_SERVER).unwrap(),
        ),
    ])
}

/// A connection `source` holds, enabled and authorized, providing MCP and,
/// where the source can, an API. Its name says which source it came from.
fn held(source: SourceKind, key: ConnectorKey) -> SourceConnection<NoSession> {
    let api: Option<Arc<dyn ApiConnection>> = match source {
        SourceKind::ConnectV2 => Some(Arc::new(Undialed)),
        SourceKind::Native | SourceKind::GithubLink => None,
    };
    SourceConnection {
        source,
        source_id: key.to_string(),
        name: format!("{source:?}"),
        key,
        enabled: true,
        grant: GrantState::Working,
        mcp: Some(Arc::new(Undialed)),
        api,
    }
}

fn disabled(connection: SourceConnection<NoSession>) -> SourceConnection<NoSession> {
    SourceConnection {
        enabled: false,
        ..connection
    }
}

fn unauthorized(connection: SourceConnection<NoSession>) -> SourceConnection<NoSession> {
    SourceConnection {
        grant: GrantState::Dead,
        ..connection
    }
}

fn without_a_grant(connection: SourceConnection<NoSession>) -> SourceConnection<NoSession> {
    SourceConnection {
        grant: GrantState::Missing,
        ..connection
    }
}

/// The connector serves Slack, Linear, Asana (with an API) and Stripe (an
/// overlaid app); not Figma, Jira or Confluence.
fn connector() -> ConnectorSupport {
    ConnectorSupport::new([
        (app("slack"), Surfaces::new(true, false)),
        (app("linear"), Surfaces::new(true, true)),
        (app("asana"), Surfaces::new(true, true)),
        (app("stripe"), Surfaces::new(true, false)),
    ])
}

fn run(connections: Vec<SourceConnection<NoSession>>) -> Resolution<NoSession> {
    resolve(&user(), &overlays(), &connector(), connections)
}

/// The name of the connection whose handle is offered for `key`.
fn handle_name(resolution: &Resolution<NoSession>, key: &ConnectorKey) -> Option<String> {
    resolution
        .mcp
        .handles()
        .find(|handle| handle.key() == key)
        .map(|handle| handle.name().to_owned())
}

fn every_source(key: ConnectorKey) -> Vec<SourceConnection<NoSession>> {
    vec![
        held(SourceKind::GithubLink, key.clone()),
        held(SourceKind::ConnectV2, key),
    ]
}

// The table: GitHub.

#[test]
fn github_counts_the_account_link() {
    let resolution = run(every_source(app_key("github")));

    assert_eq!(resolution.mcp.status(&app_key("github")), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &app_key("github")).as_deref(),
        Some("GithubLink")
    );
}

// The table: an app the connector serves.

#[test]
fn an_app_the_connector_serves_counts_the_connector() {
    let resolution = run(vec![
        held(SourceKind::ConnectV2, app_key("linear")),
        held(SourceKind::Native, server_key("https://mcp.linear.app/mcp")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("linear")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn slack_comes_through_the_connector() {
    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("slack_v2"))]);

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &app_key("slack")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn an_overlaid_app_the_connector_serves_counts_the_connector() {
    let resolution = run(vec![
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
        held(SourceKind::ConnectV2, app_key("stripe")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("stripe")).as_deref(),
        Some("ConnectV2")
    );
    assert_eq!(resolution.mcp.resolved().len(), 1);
}

#[test]
fn a_dead_connector_grant_needs_reauth() {
    let resolution = run(vec![unauthorized(held(
        SourceKind::ConnectV2,
        app_key("linear"),
    ))]);

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NeedsReauth
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// The table: any other app, overlaid or not.

#[test]
fn a_connector_connection_to_an_app_it_no_longer_serves_is_not_connected() {
    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("notion"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("notion")),
        Status::NotConnected
    );
    assert!(resolution.api.is_empty());
}

/// The native MCP overlays are not served: a native row at an overlaid
/// app's server is that app (rule 5), and nothing native counts for it,
/// whether or not the connector serves the app.
#[test]
fn a_native_overlay_never_counts() {
    let resolution = run(vec![
        held(SourceKind::Native, server_key(FIGMA_SERVER)),
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
    ]);

    assert_eq!(
        resolution.mcp.status(&app_key("figma")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&app_key("stripe")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(FIGMA_SERVER)),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// The table: a server added by URL.

#[test]
fn url_server_counts_its_own_row() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(vec![held(SourceKind::Native, server_key(url))]);

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &server_key(url)).as_deref(),
        Some("Native")
    );
}

#[test]
fn url_server_without_a_grant_is_usable() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(vec![without_a_grant(held(
        SourceKind::Native,
        server_key(url),
    ))]);

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
}

/// A server whose grant is known dead is not dialed anonymously: the
/// proxy would refuse it, so it needs signing in again.
#[test]
fn url_server_whose_grant_is_dead_needs_reauth() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(vec![unauthorized(held(
        SourceKind::Native,
        server_key(url),
    ))]);

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::NeedsReauth);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// Rule 1: any other source is ignored.

#[test]
fn rule1_a_connector_connection_to_github_is_ignored() {
    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("github"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("github")),
        Status::NotConnected
    );
    assert!(resolution.api.is_empty());
}

// Rule 2: a disabled connection is not connected.

#[test]
fn rule2_disabled_connection_is_not_connected() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(vec![
        disabled(held(SourceKind::ConnectV2, app_key("linear"))),
        disabled(held(SourceKind::Native, server_key(url))),
    ]);

    assert_eq!(resolution.mcp.status(&app_key("linear")), Status::Disabled);
    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Disabled);
    assert_eq!(resolution.mcp.handles().count(), 0);
    assert!(resolution.api.is_empty());
    assert_eq!(
        resolution.mcp.permit(&app_key("linear")).unwrap_err(),
        PermitRefused::NotUsable(Status::Disabled)
    );
}

#[test]
fn rule2_disabled_counted_connection_does_not_fall_back_to_another_source() {
    let resolution = run(vec![
        disabled(held(SourceKind::ConnectV2, app_key("stripe"))),
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
    ]);

    assert_eq!(resolution.mcp.status(&app_key("stripe")), Status::Disabled);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// Rule 3: at most one connection per app.

#[test]
fn rule3_two_connections_to_one_app_give_one_answer() {
    let resolution = run(vec![
        held(SourceKind::ConnectV2, app_key("linear")),
        held(SourceKind::ConnectV2, app_key("linear")),
        held(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp"),
        ),
        held(
            SourceKind::Native,
            server_key("https://tools.example.com/mcp/"),
        ),
    ]);

    assert_eq!(resolution.mcp.resolved().len(), 2);
    assert_eq!(resolution.mcp.handles().count(), 2);
    assert_eq!(resolution.api.len(), 1);
}

#[test]
fn rule3_the_usable_connection_wins() {
    let mut usable = held(SourceKind::ConnectV2, app_key("slack"));
    usable.source_id = "slack_v2".to_owned();
    usable.name = "usable".to_owned();
    let mut off = disabled(held(SourceKind::ConnectV2, app_key("slack")));
    off.source_id = "slack".to_owned();

    for connections in [
        vec![usable.clone(), off.clone()],
        vec![off.clone(), usable.clone()],
    ] {
        let resolution = run(connections);

        assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
        assert_eq!(
            handle_name(&resolution, &app_key("slack")).as_deref(),
            Some("usable")
        );
    }
}

// Rule 4: `slack` and `slack_v2` are one app.

#[test]
fn rule4_slack_v2_is_slack() {
    assert_eq!(app("slack_v2"), app("slack"));

    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("slack_v2"))]);

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
}

#[test]
fn rule4_an_overlay_under_the_alias_is_the_app() {
    let overlays = Overlays::new([(
        app("slack_v2"),
        ServerUrl::parse("https://mcp.slack.com/mcp").unwrap(),
    )]);
    let resolution = resolve(
        &user(),
        &overlays,
        &connector(),
        vec![held(
            SourceKind::Native,
            server_key("https://mcp.slack.com/mcp"),
        )],
    );

    // The row is Slack's, not a server added by URL, and only the
    // connector's connection counts for Slack.
    assert_eq!(
        resolution.mcp.status(&server_key("https://mcp.slack.com/mcp")),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::NotConnected);
}

// Rule 5: a native row is an app only at that app's overlay URL.

#[test]
fn rule5_native_row_at_the_overlay_url_is_the_app_not_a_server() {
    let resolution = run(vec![held(
        SourceKind::Native,
        server_key("https://MCP.stripe.com/"),
    )]);

    assert_eq!(
        resolution.mcp.status(&server_key(STRIPE_SERVER)),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

#[test]
fn rule5_native_row_to_a_vendor_that_is_not_overlaid_is_a_url_server() {
    let linear_server = "https://mcp.linear.app/mcp";
    let resolution = run(vec![
        held(SourceKind::Native, server_key(linear_server)),
        held(SourceKind::ConnectV2, app_key("linear")),
    ]);

    assert_eq!(
        resolution.mcp.status(&server_key(linear_server)),
        Status::Connected
    );
    assert_eq!(
        handle_name(&resolution, &app_key("linear")).as_deref(),
        Some("ConnectV2")
    );
    assert_eq!(resolution.mcp.handles().count(), 2);
}

#[test]
fn rule5_native_row_alone_does_not_connect_an_app() {
    let resolution = run(vec![held(
        SourceKind::Native,
        server_key("https://mcp.linear.app/mcp"),
    )]);

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NotConnected
    );
}

#[test]
fn rule5_native_row_on_another_path_of_the_overlay_host_is_a_url_server() {
    let other_path = "https://mcp.stripe.com/beta";
    let resolution = run(vec![held(SourceKind::Native, server_key(other_path))]);

    assert_eq!(
        resolution.mcp.status(&app_key("stripe")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(other_path)),
        Status::Connected
    );
}

// Rule 5 with a shared overlay address: one row stands for every app there.

#[test]
fn shared_overlay_address_row_is_every_app_there_and_no_server() {
    let resolution = run(vec![held(SourceKind::Native, server_key(ATLASSIAN_SERVER))]);

    assert_eq!(
        resolution.mcp.status(&server_key(ATLASSIAN_SERVER)),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.status(&app_key("jira")), Status::NotConnected);
    assert_eq!(
        resolution.mcp.status(&app_key("confluence")),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// Rule 6: API access comes from the counted connection.

#[test]
fn rule6_api_comes_from_the_connector_where_its_catalog_lists_one() {
    let resolution = run(vec![
        held(SourceKind::ConnectV2, app_key("linear")),
        held(SourceKind::ConnectV2, app_key("slack")),
    ]);

    let apps: Vec<_> = resolution
        .api
        .iter()
        .map(|handle| handle.app().as_str().to_owned())
        .collect();
    assert_eq!(apps, ["linear"]);
}

#[test]
fn rule6_native_and_the_github_link_never_provide_an_api() {
    let url = "https://tools.example.com/mcp";
    let mut native = held(SourceKind::Native, server_key(url));
    native.api = Some(Arc::new(Undialed));
    let mut link = held(SourceKind::GithubLink, app_key("github"));
    link.api = Some(Arc::new(Undialed));

    let resolution = run(vec![native, link]);

    assert_eq!(resolution.mcp.handles().count(), 2);
    assert!(resolution.api.is_empty());
}

#[test]
fn rule6_the_api_comes_from_the_connection_that_counts() {
    let connector = held(SourceKind::ConnectV2, app_key("linear"));
    let connector_api = connector.api.clone().unwrap();
    let mut native = held(SourceKind::Native, server_key("https://mcp.linear.app/mcp"));
    native.api = Some(Arc::new(Undialed));

    let resolution = run(vec![native, connector]);

    assert_eq!(resolution.api.len(), 1);
    assert!(Arc::ptr_eq(resolution.api[0].connection(), &connector_api));
}

// Rule 7: an agent reaches only the apps it was given.

#[test]
fn rule7_selected_apps_reach_only_those_apps() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(vec![
            held(SourceKind::ConnectV2, app_key("linear")),
            held(SourceKind::ConnectV2, app_key("asana")),
            held(SourceKind::Native, server_key(url)),
        ],
    );
    let scoped = resolution.mcp.scoped(&Selection::Apps(vec![app("linear")]));

    let keys: Vec<_> = scoped
        .handles()
        .map(|handle| handle.key().clone())
        .collect();
    assert_eq!(keys, vec![app_key("linear")]);
    assert_eq!(scoped.destinations(), vec![app_key("linear")]);
    assert!(scoped.permit(&app_key("linear")).is_ok());
    assert_eq!(
        scoped.permit(&app_key("asana")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped.permit(&server_key(url)).unwrap_err(),
        PermitRefused::OutOfScope
    );
}

#[test]
fn rule7_selected_app_not_connected_is_advertised_and_asks_to_connect() {
    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("linear"))],
    );
    let scoped = resolution
        .mcp
        .scoped(&Selection::Apps(vec![app("linear"), app("notion")]));

    assert_eq!(
        scoped.destinations(),
        vec![app_key("linear"), app_key("notion")]
    );
    assert_eq!(
        scoped.permit(&app_key("notion")).unwrap_err(),
        PermitRefused::NotUsable(Status::NotConnected)
    );
}

#[test]
fn rule7_all_apps_still_gets_a_connect_prompt_for_an_unconnected_app() {
    let resolution = run(vec![held(SourceKind::ConnectV2, app_key("linear"))],
    );
    let scoped = resolution.mcp.scoped(&Selection::All);

    assert_eq!(scoped.destinations(), vec![app_key("linear")]);
    assert_eq!(
        scoped.permit(&app_key("notion")).unwrap_err(),
        PermitRefused::NotUsable(Status::NotConnected)
    );
}

#[test]
fn rule7_scoping_again_only_narrows() {
    let resolution = run(vec![
            held(SourceKind::ConnectV2, app_key("linear")),
            held(SourceKind::ConnectV2, app_key("asana")),
        ],
    );
    let scoped = resolution
        .mcp
        .scoped(&Selection::Apps(vec![app("linear")]))
        .scoped(&Selection::All)
        .scoped(&Selection::Apps(vec![app("linear"), app("asana")]));

    assert_eq!(
        scoped.permit(&app_key("asana")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert!(scoped.permit(&app_key("linear")).is_ok());
}

// Rule 8: a GitHub link whose token stopped working needs reauthorization.

#[test]
fn rule8_github_link_with_a_dead_token_needs_reauth() {
    let resolution = run(vec![unauthorized(held(
            SourceKind::GithubLink,
            app_key("github"),
        ))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("github")),
        Status::NeedsReauth
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
    assert_eq!(
        resolution.mcp.permit(&app_key("github")).unwrap_err(),
        PermitRefused::NotUsable(Status::NeedsReauth)
    );
}

// The table, read by source.

#[test]
fn counted_source_table() {
    let connector = connector();
    let counted = |slug: &str| counted_source(&app(slug), &connector);

    assert_eq!(counted("github"), Some(SourceKind::GithubLink));
    assert_eq!(counted("stripe"), Some(SourceKind::ConnectV2));
    assert_eq!(counted("linear"), Some(SourceKind::ConnectV2));
    assert_eq!(counted("figma"), None);
    assert_eq!(counted("notion"), None);
}

#[test]
fn which_sources_can_count_for_what() {
    let linear = app("linear");
    let github = ConnectorId::github();

    assert!(can_count(SourceKind::Native, Sought::Servers));
    assert!(!can_count(SourceKind::Native, Sought::App(&linear)));
    assert!(can_count(SourceKind::ConnectV2, Sought::App(&linear)));
    assert!(!can_count(SourceKind::ConnectV2, Sought::Servers));
    assert!(can_count(SourceKind::GithubLink, Sought::App(&github)));
    assert!(!can_count(SourceKind::GithubLink, Sought::App(&linear)));
    assert!(!can_count(SourceKind::GithubLink, Sought::Servers));
}
