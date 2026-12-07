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
    SourceKind::ConnectorService,
];

/// Any connection a source could report. Native rows are servers and every
/// other source names an app. As in the model, every connection provides
/// MCP; service, native and link rows sometimes offer an API, to check the
/// resolver decides. `index` keeps ids distinct.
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
            let api: Option<Arc<dyn ApiConnection>> = api.then(|| Arc::new(Undialed) as _);
            SourceConnection {
                source,
                key,
                source_id: format!("{index:03}"),
                name: format!("connection {index}"),
                account_label: None,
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

/// Which apps the connector service lists, and of those which with an API.
fn any_service_support() -> impl Strategy<Value = Vec<(ConnectorId, Surfaces)>> {
    proptest::collection::vec((any::<bool>(), any::<bool>()), APPS.len()).prop_map(|served| {
        APPS.iter()
            .zip(served)
            .filter(|(_, (serves, _))| *serves)
            .map(|(slug, (_, api))| (app(slug), Surfaces::new(true, api)))
            .collect()
    })
}

fn any_service_flag() -> impl Strategy<Value = ConnectorServiceFlag> {
    prop_oneof![
        Just(ConnectorServiceFlag::On),
        Just(ConnectorServiceFlag::Off)
    ]
}

fn any_selection() -> impl Strategy<Value = Selection> {
    prop_oneof![
        Just(Selection::All),
        proptest::sample::subsequence(APPS, 0..=APPS.len())
            .prop_map(|slugs| Selection::Apps(slugs.into_iter().map(app).collect())),
    ]
}

/// The source the model designates for `app`, written out independently of
/// the resolver; `None` when no source serves it.
fn designated(
    service_flag: ConnectorServiceFlag,
    service: &ServiceSupport,
    app: &ConnectorId,
) -> Option<SourceKind> {
    if service_flag == ConnectorServiceFlag::On && service.surfaces(app).is_some() {
        Some(SourceKind::ConnectorService)
    } else if app.as_str() == "github" {
        Some(SourceKind::GithubLink)
    } else if overlays().is_overlaid(app) {
        Some(SourceKind::Native)
    } else {
        None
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
        service_flag in any_service_flag(),
        service in any_service_support(),
        (connections, shuffled) in any_connections()
            .prop_flat_map(|connections| (Just(connections.clone()), Just(connections).prop_shuffle())),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections);
        let reordered = resolve(&user(), service_flag, &overlays(), &service, shuffled);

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
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections);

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

    /// FlaggedUsersUseOnlyTheService and UnflaggedUsersNeverUseTheService:
    /// every app handle comes from the source the table designates, and
    /// every URL server from a native row.
    #[test]
    fn handles_come_only_from_the_designated_source(
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections.clone());

        for handle in resolution.mcp.handles() {
            let source = mcp_input(&connections, handle).source;
            match app_of(handle.key()) {
                Some(app) => prop_assert_eq!(Some(source), designated(service_flag, &service, app)),
                None => prop_assert_eq!(source, SourceKind::Native),
            }
            if service_flag == ConnectorServiceFlag::Off {
                prop_assert_ne!(source, SourceKind::ConnectorService);
            }
        }
    }

    /// OldConnectionsDoNotCount: a flagged user holding no service connection
    /// to an app the service lists is not connected to it, whatever else they
    /// hold.
    #[test]
    fn old_connections_do_not_count(
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), ConnectorServiceFlag::On, &overlays(), &service, connections.clone());

        for slug in APPS {
            let app = app(slug);
            let held_through_service = connections.iter().any(|input| {
                input.source == SourceKind::ConnectorService && input.key == ConnectorKey::App(app.clone())
            });
            if service.surfaces(&app).is_some() && !held_through_service {
                prop_assert_eq!(resolution.mcp.status(&ConnectorKey::App(app)), Status::NotConnected);
            }
        }
    }

    /// DisabledIsNeverUsed: nothing usable comes from a disabled connection.
    #[test]
    fn disabled_is_never_used(
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections.clone());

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
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections.clone());

        for handle in resolution.mcp.handles() {
            let Some(app) = app_of(handle.key()) else { continue };
            let input = mcp_input(&connections, handle);
            let source_has_api = match designated(service_flag, &service, app) {
                Some(SourceKind::ConnectorService) => service.surfaces(app).is_some_and(|surfaces| surfaces.api()),
                Some(SourceKind::Native | SourceKind::GithubLink) | None => false,
            };
            let api = resolution.api.iter().find(|api| api.app() == app);

            prop_assert_eq!(api.is_some(), source_has_api && input.api.is_some());
            if let Some(api) = api {
                prop_assert!(std::ptr::eq(api_input(&connections, api), input));
            }
        }
        for handle in &resolution.api {
            let source = api_input(&connections, handle).source;
            prop_assert_eq!(source, SourceKind::ConnectorService);
        }
    }

    /// UrlServersAreNeverAnApp: a native row counts as an app only at that
    /// app's overlay server, and a row at an overlay server is never also a
    /// URL server.
    #[test]
    fn url_servers_are_never_an_app(
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let overlays = overlays();
        let resolution = resolve(&user(), service_flag, &overlays, &service, connections.clone());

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
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
        selection in any_selection(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections);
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
        service_flag in any_service_flag(),
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), service_flag, &overlays(), &service, connections);

        for handle in &resolution.api {
            prop_assert_eq!(handle.user(), &user());
        }
    }

    /// NoHostedSourceWithoutTheFlag: with the flag off, an app that is
    /// neither overlaid nor GitHub has no counted connection, whatever the
    /// user holds: it is not available.
    #[test]
    fn flag_off_leaves_other_catalog_apps_unconnected(
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let overlays = overlays();
        let resolution = resolve(&user(), ConnectorServiceFlag::Off, &overlays, &service, connections);

        for slug in APPS {
            let app = app(slug);
            if app == ConnectorId::github() || overlays.is_overlaid(&app) {
                continue;
            }
            let key = ConnectorKey::App(app.clone());
            prop_assert_eq!(resolution.mcp.status(&key), Status::NotConnected);
            prop_assert!(resolution.api.iter().all(|api| api.app() != &app));
        }
    }

    /// TheServiceWinsWhereListed: with the flag on, the handle for an app the
    /// service lists is the user's service connection, whatever else they
    /// hold for it (the GitHub link, an overlay's native row).
    #[test]
    fn flag_on_the_service_wins_where_listed(
        service in any_service_support(),
        connections in any_connections(),
    ) {
        let service = ServiceSupport::new(service);
        let resolution = resolve(&user(), ConnectorServiceFlag::On, &overlays(), &service, connections.clone());

        for handle in resolution.mcp.handles() {
            let Some(app) = app_of(handle.key()) else { continue };
            if service.surfaces(app).is_some() {
                prop_assert_eq!(mcp_input(&connections, handle).source, SourceKind::ConnectorService);
            }
        }
        for slug in APPS {
            let app = app(slug);
            let usable_through_service = connections.iter().any(|input| {
                input.source == SourceKind::ConnectorService
                    && input.key == ConnectorKey::App(app.clone())
                    && input.enabled
                    && input.grant == GrantState::Working
            });
            if service.surfaces(&app).is_some() && usable_through_service {
                prop_assert_eq!(resolution.mcp.status(&ConnectorKey::App(app)), Status::Connected);
            }
        }
    }
}
