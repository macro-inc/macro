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
    SourceKind::Pipedream,
];

/// Any connection a source could report. Native rows are servers and every
/// other source names an app. As in the model, every connection provides
/// MCP and Pipedream always an API; native and link rows sometimes offer
/// one, to check the resolver decides. `index` keeps ids distinct.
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
            let api = api || source == SourceKind::Pipedream;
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

/// The source the model designates for `app` with `connect-v2` off, written
/// out independently of the resolver. Nango never is.
fn designated(app: &ConnectorId) -> SourceKind {
    if app.as_str() == "github" {
        SourceKind::GithubLink
    } else if overlays().is_overlaid(app) {
        SourceKind::Native
    } else {
        SourceKind::Pipedream
    }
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
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections);
        let reordered = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), shuffled);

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
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections);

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

    /// OverlaidAppsNeverUsePipedream: every app handle comes from the source
    /// the table designates, and every URL server from a native row.
    #[test]
    fn handles_come_only_from_the_designated_source(
        connections in any_connections(),
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections.clone());

        for handle in resolution.mcp.handles() {
            let source = mcp_input(&connections, handle).source;
            match app_of(handle.key()) {
                Some(app) => prop_assert_eq!(source, designated(app)),
                None => prop_assert_eq!(source, SourceKind::Native),
            }
        }
    }

    /// DisabledIsNeverUsed: nothing usable comes from a disabled connection.
    #[test]
    fn disabled_is_never_used(
        connections in any_connections(),
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections.clone());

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
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections.clone());

        for handle in resolution.mcp.handles() {
            let Some(app) = app_of(handle.key()) else { continue };
            let input = mcp_input(&connections, handle);
            let source_has_api = designated(app) == SourceKind::Pipedream;
            let api = resolution.api.iter().find(|api| api.app() == app);

            prop_assert_eq!(api.is_some(), source_has_api && input.api.is_some());
            if let Some(api) = api {
                prop_assert!(std::ptr::eq(api_input(&connections, api), input));
            }
        }
        for handle in &resolution.api {
            let source = api_input(&connections, handle).source;
            prop_assert!(source == SourceKind::Pipedream);
        }
    }

    /// UrlServersAreNeverAnApp: a native row counts as an app only at that
    /// app's overlay server, and a row at an overlay server is never also a
    /// URL server.
    #[test]
    fn url_servers_are_never_an_app(
        connections in any_connections(),
    ) {
        let overlays = overlays();
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays, &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections.clone());

        for handle in resolution.mcp.handles() {
            let input = mcp_input(&connections, handle);
            let ConnectorKey::Server(url) = &input.key else { continue };
            let overlaid_here: Vec<_> = overlays.apps_at(url).collect();
            match app_of(handle.key()) {
                Some(app) => prop_assert!(overlaid_here.contains(&app)),
                None => prop_assert!(overlaid_here.is_empty()),
            }
        }
    }

    /// SelectedListIsAPermission and AgentsNeverExceedTheirOwner: a scoped
    /// answer reaches only listed apps, never a URL server under a list, and
    /// never more than its owner has.
    #[test]
    fn selection_is_a_permission(
        connections in any_connections(),
        selection in any_selection(),
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections);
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
    ) {
        let resolution = resolve(&user(), ConnectV2Flag::Off, &overlays(), &ConnectorSupport::default(), &NangoApps::default(), &ComposioApps::default(), connections);

        for handle in &resolution.api {
            prop_assert_eq!(handle.user(), &user());
        }
    }
}

/// The source the model designates for `app` with `connect-v2` on, written
/// out independently of the resolver: the GitHub link for GitHub; Nango where
/// it is over the connector; the connector where it serves the app; Nango
/// where it is under it; Composio where it serves the app; nothing
/// otherwise.
fn designated_on(
    app: &ConnectorId,
    connector: &ConnectorSupport,
    nango: &NangoApps,
    composio: &ComposioApps,
) -> Option<SourceKind> {
    let precedence = nango.precedence(app);
    let composio = composio.serves(app);
    if app.as_str() == "github" {
        Some(SourceKind::GithubLink)
    } else if precedence == Some(NangoPrecedence::OverConnector) {
        Some(SourceKind::Nango)
    } else if connector.surfaces(app).is_some() {
        Some(SourceKind::ConnectV2)
    } else if precedence == Some(NangoPrecedence::UnderConnector) {
        Some(SourceKind::Nango)
    } else if composio {
        Some(SourceKind::Composio)
    } else {
        None
    }
}

/// Any connection, the connector's, Nango's and Composio's included.
fn any_connection_with_the_connector(
    index: usize,
) -> impl Strategy<Value = SourceConnection<NoSession>> {
    (any_connection(index), 0..4u8, 0..APPS.len()).prop_map(|(connection, source, target)| {
        let source = match source {
            0 => return connection,
            1 => SourceKind::ConnectV2,
            2 => SourceKind::Nango,
            _ => SourceKind::Composio,
        };
        SourceConnection {
            source,
            key: app_key(APPS[target]),
            ..connection
        }
    })
}

fn any_connections_with_the_connector() -> impl Strategy<Value = Vec<SourceConnection<NoSession>>> {
    (0..12usize).prop_flat_map(|count| {
        (0..count)
            .map(any_connection_with_the_connector)
            .collect::<Vec<_>>()
    })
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

/// Which apps Nango serves, and how each stands to the connector.
fn any_nango_apps() -> impl Strategy<Value = NangoApps> {
    proptest::collection::vec(0..3u8, APPS.len()).prop_map(|served| {
        NangoApps::new(
            APPS.iter()
                .zip(served)
                .filter_map(|(slug, precedence)| match precedence {
                    0 => None,
                    1 => Some((app(slug), NangoPrecedence::OverConnector)),
                    _ => Some((app(slug), NangoPrecedence::UnderConnector)),
                }),
        )
    })
}

/// Which apps Composio serves.
fn any_composio_apps() -> impl Strategy<Value = ComposioApps> {
    proptest::collection::vec(any::<bool>(), APPS.len()).prop_map(|served| {
        ComposioApps::new(
            APPS.iter()
                .zip(served)
                .filter_map(|(slug, serves)| serves.then(|| app(slug))),
        )
    })
}

/// Everything the answer says, API handles included.
fn full_summary(
    resolution: &Resolution<NoSession>,
) -> (Vec<(ConnectorKey, String, Status, bool)>, Vec<ConnectorId>) {
    (
        summary(resolution),
        resolution
            .api
            .iter()
            .map(|handle| handle.app().clone())
            .collect(),
    )
}

proptest! {
    /// With `connect-v2` off the answer is the one from before the flag:
    /// whatever the connector, Nango or Composio holds or serves changes
    /// nothing.
    #[test]
    fn flag_off_ignores_the_connector(
        connections in any_connections_with_the_connector(),
        connector in any_connector_support(),
        nango in any_nango_apps(),
        composio in any_composio_apps(),
    ) {
        let without: Vec<_> = connections
            .iter()
            .filter(|connection| {
                !matches!(
                    connection.source,
                    SourceKind::ConnectV2 | SourceKind::Nango | SourceKind::Composio
                )
            })
            .cloned()
            .collect();

        let flagged_off = resolve(&user(), ConnectV2Flag::Off, &overlays(), &connector, &nango, &composio, connections);
        let before_the_flag = resolve(
            &user(),
            ConnectV2Flag::Off,
            &overlays(),
            &ConnectorSupport::default(),
            &NangoApps::default(),
            &ComposioApps::default(),
            without,
        );

        prop_assert_eq!(full_summary(&flagged_off), full_summary(&before_the_flag));
    }

    /// With `connect-v2` on, an app counts only through the connector, Nango,
    /// Composio (each where the model designates it) or the GitHub link (GitHub
    /// alone): never Pipedream, never a native overlay. Servers by URL still
    /// count, and a native row at an overlay's address is one.
    #[test]
    fn flag_on_counts_only_the_connector_nango_and_macros_own_apps(
        connections in any_connections_with_the_connector(),
        connector in any_connector_support(),
        nango in any_nango_apps(),
        composio in any_composio_apps(),
    ) {
        let inputs = connections.clone();
        let resolution = resolve(&user(), ConnectV2Flag::On, &overlays(), &connector, &nango, &composio, connections);

        for handle in resolution.mcp.handles() {
            let input = mcp_input(&inputs, handle);
            match handle.key() {
                ConnectorKey::App(app) => {
                    prop_assert_eq!(Some(input.source), designated_on(app, &connector, &nango, &composio));
                }
                ConnectorKey::Server(_) => prop_assert_eq!(input.source, SourceKind::Native),
            }
        }
        for handle in &resolution.api {
            let input = api_input(&inputs, handle);
            let app = handle.app();
            prop_assert_eq!(Some(input.source), designated_on(app, &connector, &nango, &composio));
            match input.source {
                SourceKind::ConnectV2 => prop_assert!(
                    connector.surfaces(app).is_some_and(|surfaces| surfaces.api())
                ),
                SourceKind::Nango | SourceKind::Composio => {}
                other => prop_assert!(false, "API from {other:?}"),
            }
        }
    }
}
