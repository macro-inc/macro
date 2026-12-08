//! Section 2's rules, one named case per table cell and numbered rule, plus
//! two properties over random inputs.

use super::*;
use crate::catalog::{ConnectSupport, Overlays};
use crate::models::{
    ApiRequest, ApiResponse, PermitRefused, Selection, ServerUrl, Surfaces, Upstream,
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

/// Connect serves GitHub, Stripe and Granola for MCP only, and Linear and
/// Jira for MCP and API. It does not serve Figma, Confluence or Asana.
fn connect() -> ConnectSupport {
    ConnectSupport::new([
        (app("github"), Surfaces::new(true, false)),
        (app("stripe"), Surfaces::new(true, false)),
        (app("granola"), Surfaces::new(true, false)),
        (app("linear"), Surfaces::new(true, true)),
        (app("jira"), Surfaces::new(true, true)),
        (app("slack"), Surfaces::new(true, true)),
    ])
}

/// A connection `source` holds, enabled and authorized, providing MCP and,
/// where the source can, an API. Its name says which source it came from.
fn held(source: SourceKind, key: ConnectorKey) -> SourceConnection<NoSession> {
    let api: Option<Arc<dyn ApiConnection>> = match source {
        SourceKind::Connect => Some(Arc::new(Undialed)),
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

fn run(
    macro_connect_enabled: MacroConnectEnabledFlag,
    connections: Vec<SourceConnection<NoSession>>,
) -> Resolution<NoSession> {
    resolve(
        &user(),
        macro_connect_enabled,
        &overlays(),
        &connect(),
        connections,
    )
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
        held(SourceKind::Connect, key),
    ]
}

// The table: GitHub.

#[test]
fn github_macro_connect_off_counts_the_account_link() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        every_source(app_key("github")),
    );

    assert_eq!(resolution.mcp.status(&app_key("github")), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &app_key("github")).as_deref(),
        Some("GithubLink")
    );
}

#[test]
fn github_macro_connect_on_still_counts_the_account_link() {
    let resolution = run(MacroConnectEnabledFlag::On, every_source(app_key("github")));

    assert_eq!(
        handle_name(&resolution, &app_key("github")).as_deref(),
        Some("GithubLink")
    );
}

#[test]
fn github_macro_connect_on_with_only_the_link_is_connected() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::GithubLink, app_key("github"))],
    );

    assert_eq!(resolution.mcp.status(&app_key("github")), Status::Connected);
    assert_eq!(resolution.mcp.handles().count(), 1);
}

#[test]
fn github_macro_connect_on_connect_does_not_serve_it_counts_the_link() {
    let connections = every_source(app_key("github"));
    let resolution = resolve(
        &user(),
        MacroConnectEnabledFlag::On,
        &overlays(),
        &ConnectSupport::default(),
        connections,
    );

    assert_eq!(
        handle_name(&resolution, &app_key("github")).as_deref(),
        Some("GithubLink")
    );
}

// The table: an overlaid app.

#[test]
fn overlaid_app_native_row_without_a_grant_needs_reauth() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![without_a_grant(held(
            SourceKind::Native,
            server_key(STRIPE_SERVER),
        ))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("stripe")),
        Status::NeedsReauth
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// The table: any other catalog app.

#[test]
fn url_server_counts_its_own_row_whatever_the_flag() {
    let url = "https://tools.example.com/mcp";
    for macro_connect_enabled in [MacroConnectEnabledFlag::Off, MacroConnectEnabledFlag::On] {
        let resolution = run(
            macro_connect_enabled,
            vec![held(SourceKind::Native, server_key(url))],
        );

        assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
        assert_eq!(
            handle_name(&resolution, &server_key(url)).as_deref(),
            Some("Native")
        );
    }
}

#[test]
fn url_server_without_a_grant_is_usable() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![without_a_grant(held(SourceKind::Native, server_key(url)))],
    );

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
}

/// A server whose grant is known dead is not dialed anonymously: the
/// proxy would refuse it, so it needs signing in again.
#[test]
fn url_server_whose_grant_is_dead_needs_reauth() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![unauthorized(held(SourceKind::Native, server_key(url)))],
    );

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::NeedsReauth);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

// Rule 1: any other source is ignored.

#[test]
fn rule1_flagged_users_connect_connection_to_an_overlaid_app_is_not_used() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Connect, app_key("stripe"))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("stripe")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(STRIPE_SERVER)),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

#[test]
fn rule1_unflagged_users_connect_connection_is_not_used() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![held(SourceKind::Connect, app_key("linear"))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
    assert!(resolution.api.is_empty());
}

#[test]
fn rule4_an_overlay_under_the_alias_is_the_app() {
    let overlays = Overlays::new([(
        app("slack_v2"),
        ServerUrl::parse("https://mcp.slack.com/mcp").unwrap(),
    )]);
    let resolution = resolve(
        &user(),
        MacroConnectEnabledFlag::Off,
        &overlays,
        &connect(),
        vec![held(
            SourceKind::Native,
            server_key("https://mcp.slack.com/mcp"),
        )],
    );

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
}

/// Slack is overlaid but the connector takes it over: with the flag on its
/// Connect connection counts and the native row does not; with the flag off
/// the native row counts as today.
#[test]
fn slack_moves_to_connect_with_the_flag_on_and_stays_native_off() {
    let overlays = Overlays::new([(
        app("slack"),
        ServerUrl::parse("https://mcp.slack.com/mcp").unwrap(),
    )]);
    let connections = vec![
        held(SourceKind::Native, server_key("https://mcp.slack.com/mcp")),
        held(SourceKind::Connect, app_key("slack")),
    ];

    let on = resolve(
        &user(),
        MacroConnectEnabledFlag::On,
        &overlays,
        &connect(),
        connections.clone(),
    );
    assert_eq!(
        handle_name(&on, &app_key("slack")).as_deref(),
        Some("Connect")
    );

    let off = resolve(
        &user(),
        MacroConnectEnabledFlag::Off,
        &overlays,
        &connect(),
        connections,
    );
    assert_eq!(
        handle_name(&off, &app_key("slack")).as_deref(),
        Some("Native")
    );
}

// Rule 5: a native row is an app only at that app's overlay URL.

#[test]
fn rule5_native_row_at_the_overlay_url_is_the_app() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![held(
            SourceKind::Native,
            server_key("https://MCP.stripe.com/"),
        )],
    );

    assert_eq!(resolution.mcp.status(&app_key("stripe")), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&server_key(STRIPE_SERVER)),
        Status::NotConnected
    );
}

#[test]
fn rule5_native_row_alone_does_not_connect_an_app_that_is_not_overlaid() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![held(
            SourceKind::Native,
            server_key("https://mcp.notion.com/mcp"),
        )],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("notion")),
        Status::NotConnected
    );
}

#[test]
fn rule5_native_row_on_another_path_of_the_overlay_host_is_a_url_server() {
    let other_path = "https://mcp.stripe.com/beta";
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![held(SourceKind::Native, server_key(other_path))],
    );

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
fn shared_overlay_address_row_counts_for_every_app_there() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![held(SourceKind::Native, server_key(ATLASSIAN_SERVER))],
    );

    assert_eq!(resolution.mcp.status(&app_key("jira")), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&app_key("confluence")),
        Status::Connected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(ATLASSIAN_SERVER)),
        Status::NotConnected
    );
    let keys: Vec<_> = resolution
        .mcp
        .handles()
        .map(|handle| handle.key().clone())
        .collect();
    assert_eq!(keys, vec![app_key("confluence"), app_key("jira")]);
}

#[test]
fn shared_overlay_address_row_counts_for_every_app_there_even_when_connect_serves_one() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Native, server_key(ATLASSIAN_SERVER))],
    );

    assert_eq!(resolution.mcp.status(&app_key("jira")), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&app_key("confluence")),
        Status::Connected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(ATLASSIAN_SERVER)),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.resolved().len(), 2);
}

#[test]
fn shared_overlay_address_row_counts_when_connect_serves_every_app_there() {
    let connect = ConnectSupport::new([
        (app("jira"), Surfaces::new(true, true)),
        (app("slack"), Surfaces::new(true, true)),
        (app("confluence"), Surfaces::new(true, false)),
    ]);
    let resolution = resolve(
        &user(),
        MacroConnectEnabledFlag::On,
        &overlays(),
        &connect,
        vec![held(SourceKind::Native, server_key(ATLASSIAN_SERVER))],
    );

    assert_eq!(resolution.mcp.status(&app_key("jira")), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&app_key("confluence")),
        Status::Connected
    );
}

// Rule 6: API access comes from the counted connection.

#[test]
fn rule6_connect_provides_an_api_only_where_its_catalog_lists_one() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            held(SourceKind::Connect, app_key("linear")),
            held(SourceKind::Connect, app_key("granola")),
        ],
    );

    let apps: Vec<_> = resolution
        .api
        .iter()
        .map(|handle| handle.app().clone())
        .collect();
    assert_eq!(apps, vec![app("linear")]);
    assert_eq!(
        resolution.mcp.status(&app_key("granola")),
        Status::Connected
    );
}

#[test]
fn rule6_native_and_the_github_link_never_provide_an_api() {
    let mut native = held(SourceKind::Native, server_key(STRIPE_SERVER));
    native.api = Some(Arc::new(Undialed));
    let mut link = held(SourceKind::GithubLink, app_key("github"));
    link.api = Some(Arc::new(Undialed));

    let resolution = run(MacroConnectEnabledFlag::Off, vec![native, link]);

    assert_eq!(resolution.mcp.handles().count(), 2);
    assert!(resolution.api.is_empty());
}

#[test]
fn rule8_github_link_with_a_dead_token_needs_reauth() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![unauthorized(held(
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

// Rule 9: a failed flag read counts as flag off.

#[test]
fn connector_apps_require_both_rollout_and_catalog_support() {
    for (flag, slug, expected) in [
        (MacroConnectEnabledFlag::Off, "linear", Status::NotConnected),
        (MacroConnectEnabledFlag::On, "linear", Status::Connected),
        (MacroConnectEnabledFlag::On, "asana", Status::NotConnected),
    ] {
        let resolution = run(flag, vec![held(SourceKind::Connect, app_key(slug))]);
        assert_eq!(resolution.mcp.status(&app_key(slug)), expected);
        assert_eq!(
            resolution.mcp.resolved().len(),
            usize::from(expected == Status::Connected)
        );
    }
}

#[test]
fn aliases_resolve_once_and_prefer_a_usable_connection() {
    let mut off = disabled(held(SourceKind::Connect, app_key("slack")));
    off.source_id = "slack".into();
    let mut on = held(SourceKind::Connect, app_key("slack_v2"));
    on.source_id = "slack_v2".into();
    let resolution = run(MacroConnectEnabledFlag::On, vec![off, on]);
    assert_eq!(resolution.mcp.resolved().len(), 1);
    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
    assert_eq!(resolution.api.len(), 1);
}

#[test]
fn an_overlaid_app_ignores_a_disabled_connect_row() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            disabled(held(SourceKind::Connect, app_key("stripe"))),
            held(SourceKind::Native, server_key(STRIPE_SERVER)),
        ],
    );
    assert_eq!(resolution.mcp.status(&app_key("stripe")), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &app_key("stripe")).as_deref(),
        Some("Native")
    );
}

#[test]
fn overlaid_app_macro_connect_off_counts_native() {
    let resolution = run(
        MacroConnectEnabledFlag::Off,
        vec![
            held(SourceKind::Native, server_key(STRIPE_SERVER)),
            held(SourceKind::Connect, app_key("stripe")),
        ],
    );

    assert_eq!(
        handle_name(&resolution, &app_key("stripe")).as_deref(),
        Some("Native")
    );
    assert_eq!(resolution.mcp.resolved().len(), 1);
}

#[test]
fn overlaid_app_macro_connect_on_connect_serves_it_still_counts_native() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            held(SourceKind::Native, server_key(STRIPE_SERVER)),
            held(SourceKind::Connect, app_key("stripe")),
        ],
    );

    assert_eq!(
        handle_name(&resolution, &app_key("stripe")).as_deref(),
        Some("Native")
    );
    assert_eq!(resolution.mcp.resolved().len(), 1);
}

#[test]
fn overlaid_app_macro_connect_on_connect_does_not_serve_it_counts_native() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Native, server_key(FIGMA_SERVER))],
    );

    assert_eq!(
        handle_name(&resolution, &app_key("figma")).as_deref(),
        Some("Native")
    );
}

#[test]
fn rule3_two_connections_to_one_app_give_one_answer() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            held(SourceKind::Connect, app_key("slack_v2")),
            held(SourceKind::Connect, app_key("slack")),
            held(
                SourceKind::Native,
                server_key("https://tools.example.com/mcp"),
            ),
            held(
                SourceKind::Native,
                server_key("https://tools.example.com/mcp/"),
            ),
        ],
    );

    assert_eq!(resolution.mcp.resolved().len(), 2);
    assert_eq!(resolution.mcp.handles().count(), 2);
    assert_eq!(resolution.api.len(), 1);
}

#[test]
fn rule3_the_usable_connection_wins() {
    let mut usable = held(SourceKind::Connect, app_key("slack"));
    usable.source_id = "slack_v2".to_owned();
    usable.name = "usable".to_owned();
    let mut off = disabled(held(SourceKind::Connect, app_key("slack")));
    off.source_id = "slack".to_owned();

    for connections in [
        vec![usable.clone(), off.clone()],
        vec![off.clone(), usable.clone()],
    ] {
        let resolution = run(MacroConnectEnabledFlag::On, connections);

        assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
        assert_eq!(
            handle_name(&resolution, &app_key("slack")).as_deref(),
            Some("usable")
        );
    }
}

#[test]
fn rule4_slack_v2_is_slack() {
    assert_eq!(app("slack_v2"), app("slack"));

    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Connect, app_key("slack_v2"))],
    );

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
}

#[test]
fn rule7_selected_apps_reach_only_those_apps() {
    let url = "https://tools.example.com/mcp";
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            held(SourceKind::Connect, app_key("linear")),
            held(SourceKind::Connect, app_key("slack")),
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
        scoped.permit(&app_key("slack")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped.permit(&server_key(url)).unwrap_err(),
        PermitRefused::OutOfScope
    );
}

#[test]
fn rule7_selected_app_not_connected_is_advertised_and_asks_to_connect() {
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Connect, app_key("linear"))],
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
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![held(SourceKind::Connect, app_key("linear"))],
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
    let resolution = run(
        MacroConnectEnabledFlag::On,
        vec![
            held(SourceKind::Connect, app_key("linear")),
            held(SourceKind::Connect, app_key("slack")),
        ],
    );
    let scoped = resolution
        .mcp
        .scoped(&Selection::Apps(vec![app("linear")]))
        .scoped(&Selection::All)
        .scoped(&Selection::Apps(vec![app("linear"), app("slack")]));

    assert_eq!(
        scoped.permit(&app_key("slack")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert!(scoped.permit(&app_key("linear")).is_ok());
}
