//! Properties over random inputs: the checked assertions of the integrations
//! data model, one property each.

use super::*;
use proptest::prelude::*;

const APPS: &[&str] = &[
    "github",
    "stripe",
    "figma",
    "jira",
    "confluence",
    "linear",
    "slack",
    "slack_v2",
    "granola",
    "asana",
];
const SERVERS: &[&str] = &[
    STRIPE_SERVER,
    "https://mcp.stripe.com/",
    FIGMA_SERVER,
    ATLASSIAN_SERVER,
    "https://mcp.linear.app/mcp",
    "https://tools.example.com/mcp",
];
const GRANTS: &[GrantState] = &[GrantState::Working, GrantState::Missing, GrantState::Dead];

const SOURCES: &[SourceKind] = &[
    SourceKind::Native,
    SourceKind::GithubLink,
    SourceKind::ConnectV2,
];

/// Any connection a source could report. Native rows are servers and every
/// other source names an app. Every connection provides MCP and the
/// connector's always an API; native and link rows sometimes offer one, to
/// check the resolver decides. `index` keeps ids distinct.
fn any_connection(index: usize) -> impl Strategy<Value = SourceConnection<NoSession>> {
    (
        0..SOURCES.len(),
        0..APPS.len().max(SERVERS.len()),
        any::<bool>(),
        0..GRANTS.len(),
        any::<bool>(),
    )
        .prop_map(move |(source, target, enabled, grant, api)| {
            let source = SOURCES[source];
            let key = match source {
                SourceKind::Native => server_key(SERVERS[target % SERVERS.len()]),
                _ => app_key(APPS[target % APPS.len()]),
            };
            let api = api || source == SourceKind::ConnectV2;
            let api: Option<Arc<dyn ApiConnection>> = api.then(|| Arc::new(Undialed) as _);
            SourceConnection {
                source,
                key,
                source_id: format!("{index:03}"),
                name: format!("connection {index}"),
                enabled,
                grant: GRANTS[grant],
                mcp: Some(Arc::new(Undialed)),
                api,
            }
        })
}

fn any_connections() -> impl Strategy<Value = Vec<SourceConnection<NoSession>>> {
    (0..12usize).prop_flat_map(|count| (0..count).map(any_connection).collect::<Vec<_>>())
}

fn any_selection() -> impl Strategy<Value = Selection> {
    prop_oneof![
        Just(Selection::All),
        proptest::sample::subsequence(APPS, 0..=APPS.len())
            .prop_map(|slugs| Selection::Apps(slugs.into_iter().map(app).collect())),
    ]
}

/// The source the model designates for `app`, written out independently of
/// the resolver: `None` for an app nothing serves.
fn designated(app: &ConnectorId, connector: &ConnectorSupport) -> Option<SourceKind> {
    if app.as_str() == "github" {
        Some(SourceKind::GithubLink)
    } else if connector.surfaces(app).is_some() {
        Some(SourceKind::ConnectV2)
    } else {
        None
    }
}

/// Which apps the connector serves, and of those which with an API.
fn any_connector_support() -> impl Strategy<Value = ConnectorSupport> {
    proptest::collection::vec((any::<bool>(), any::<bool>()), APPS.len()).prop_map(|served| {
        ConnectorSupport::new(
            APPS.iter()
                .zip(served)
                .filter(|(_, (serves, _))| *serves)
                .map(|(slug, (_, api))| (app(slug), Surfaces::new(true, api))),
        )
    })
}

/// The input connection a handle's MCP connection came from.
fn mcp_input<'a>(
    inputs: &'a [SourceConnection<NoSession>],
    handle: &McpHandle<NoSession>,
) -> &'a SourceConnection<NoSession> {
    inputs
        .iter()
        .find(|input| {
            input
                .mcp
                .as_ref()
                .is_some_and(|mcp| Arc::ptr_eq(mcp, handle.connection()))
        })
        .unwrap()
}

/// The input connection an API handle came from.
fn api_input<'a>(
    inputs: &'a [SourceConnection<NoSession>],
    handle: &ApiHandle,
) -> &'a SourceConnection<NoSession> {
    inputs
        .iter()
        .find(|input| {
            input
                .api
                .as_ref()
                .is_some_and(|api| Arc::ptr_eq(api, handle.connection()))
        })
        .unwrap()
}

fn app_of(key: &ConnectorKey) -> Option<&ConnectorId> {
    match key {
        ConnectorKey::App(app) => Some(app),
        ConnectorKey::Server(_) => None,
    }
}

/// Everything the answer says, in a form two answers can be compared by.
fn summary(resolution: &Resolution<NoSession>) -> Vec<(ConnectorKey, String, Status, bool)> {
    resolution
        .mcp
        .resolved()
        .iter()
        .map(|resolved| {
            (
                resolved.key.clone(),
                resolved.name.clone(),
                resolved.status,
                resolved.mcp.is_some(),
            )
        })
        .collect()
}

proptest! {
    /// OneConnectionPerApp: each app and server gets exactly one answer, the
    /// same however the sources' rows are ordered.
    #[test]
    fn one_answer_per_app(
        (connections, shuffled) in any_connections()
            .prop_flat_map(|connections| (Just(connections.clone()), Just(connections).prop_shuffle())),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections);
        let reordered = resolve(&user(), &overlays(), &connector, shuffled);

        let mut keys: Vec<_> = resolution.mcp.resolved().iter().map(|r| r.key.clone()).collect();
        let count = keys.len();
        keys.dedup();
        prop_assert_eq!(keys.len(), count);

        let mut api_apps: Vec<_> = resolution.api.iter().map(|handle| handle.app().clone()).collect();
        let api_count = api_apps.len();
        api_apps.sort();
        api_apps.dedup();
        prop_assert_eq!(api_apps.len(), api_count);

        prop_assert_eq!(summary(&resolution), summary(&reordered));
    }

    /// StatusMatchesUse, and a handle (MCP or API) exists only when connected.
    #[test]
    fn status_matches_use(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections);

        for resolved in resolution.mcp.resolved() {
            prop_assert_eq!(resolved.status == Status::Connected, resolved.mcp.is_some());
        }
        for handle in resolution.mcp.handles() {
            prop_assert_eq!(resolution.mcp.status(handle.key()), Status::Connected);
        }
        for handle in &resolution.api {
            let key = ConnectorKey::App(handle.app().clone());
            prop_assert_eq!(resolution.mcp.status(&key), Status::Connected);
        }
    }

    /// OnlyTheConnectorAndMacrosOwnApps: every app handle comes from the
    /// source the table designates (the connector where it serves the app,
    /// the GitHub link for GitHub; never a native overlay), and every URL
    /// server from a native row.
    #[test]
    fn handles_come_only_from_the_designated_source(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections.clone());

        for handle in resolution.mcp.handles() {
            let source = mcp_input(&connections, handle).source;
            match app_of(handle.key()) {
                Some(app) => prop_assert_eq!(Some(source), designated(app, &connector)),
                None => prop_assert_eq!(source, SourceKind::Native),
            }
        }
    }

    /// DisabledIsNeverUsed: nothing usable comes from a disabled connection.
    #[test]
    fn disabled_is_never_used(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections.clone());

        for handle in resolution.mcp.handles() {
            prop_assert!(mcp_input(&connections, handle).enabled);
        }
        for handle in &resolution.api {
            prop_assert!(api_input(&connections, handle).enabled);
        }
    }

    /// ConnectingOnceIsEnough, ApiUsesTheSameConnection and
    /// NativeAndLinkNeverGiveApi: API access comes exactly when the counted
    /// connection's source has an API for the app, and from that connection.
    #[test]
    fn api_comes_from_the_counted_connection(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections.clone());

        for handle in resolution.mcp.handles() {
            let Some(app) = app_of(handle.key()) else { continue };
            let input = mcp_input(&connections, handle);
            let source_has_api = designated(app, &connector) == Some(SourceKind::ConnectV2)
                && connector.surfaces(app).is_some_and(|surfaces| surfaces.api());
            let api = resolution.api.iter().find(|api| api.app() == app);

            prop_assert_eq!(api.is_some(), source_has_api && input.api.is_some());
            if let Some(api) = api {
                prop_assert!(std::ptr::eq(api_input(&connections, api), input));
            }
        }
        for handle in &resolution.api {
            let source = api_input(&connections, handle).source;
            prop_assert_eq!(source, SourceKind::ConnectV2);
        }
    }

    /// UrlServersAreNeverAnApp: a native row only ever counts as a URL
    /// server, and a row at an overlay server never does.
    #[test]
    fn url_servers_are_never_an_app(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let overlays = overlays();
        let resolution = resolve(&user(), &overlays, &connector, connections.clone());

        for handle in resolution.mcp.handles() {
            let input = mcp_input(&connections, handle);
            let ConnectorKey::Server(url) = &input.key else { continue };
            let overlaid_here: Vec<_> = overlays.apps_at(url).collect();
            prop_assert!(app_of(handle.key()).is_none());
            prop_assert!(overlaid_here.is_empty());
        }
    }

    /// SelectedListIsAPermission and AgentsNeverExceedTheirOwner: a scoped
    /// answer reaches only listed apps, never a URL server under a list, and
    /// never more than its owner has.
    #[test]
    fn selection_is_a_permission(
        connections in any_connections(),
        connector in any_connector_support(),
        selection in any_selection(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections);
        let scoped = resolution.mcp.scoped(&selection);

        let owners: Vec<_> = resolution.mcp.handles().map(|handle| handle.key().clone()).collect();
        for handle in scoped.handles() {
            prop_assert!(owners.contains(handle.key()));
            prop_assert!(scoped.permit(handle.key()).is_ok());
            if let Selection::Apps(apps) = &selection {
                prop_assert!(app_of(handle.key()).is_some_and(|app| apps.contains(app)));
            }
        }
        if let Selection::Apps(_) = &selection {
            for key in owners.iter().filter(|key| app_of(key).is_none()) {
                prop_assert_eq!(scoped.permit(key).unwrap_err(), PermitRefused::OutOfScope);
            }
        }
    }

    /// OnlyTheOwnersConnections: every API handle is the user's own. An MCP
    /// handle carries no user; it is only ever in its owner's answer.
    #[test]
    fn only_the_owners_connections(
        connections in any_connections(),
        connector in any_connector_support(),
    ) {
        let resolution = resolve(&user(), &overlays(), &connector, connections);

        for handle in &resolution.api {
            prop_assert_eq!(handle.user(), &user());
        }
    }
}
