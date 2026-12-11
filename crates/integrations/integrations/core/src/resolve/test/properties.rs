//! Properties over random catalogs and connections: the checked assertions
//! of the integrations data model, one property each.

use super::*;
use proptest::prelude::*;

const APPS: &[&str] = &["one", "two", "three", "four", "five"];
const SOURCES: &[SourceId] = &[ALPHA, BETA, GAMMA, SERVERS];
const URLS: &[&str] = &[
    "https://one.example.com/mcp",
    "https://one.example.com/mcp/",
    "https://tools.example.com/mcp",
];
const GRANTS: &[GrantState] = &[
    GrantState::Working,
    GrantState::NeedsScope,
    GrantState::Missing,
    GrantState::Dead,
];
const STATUSES: &[ServingStatus] = &[
    ServingStatus::Healthy,
    ServingStatus::Degraded,
    ServingStatus::Deprecating,
    ServingStatus::Deprecated,
];

/// A source's own id for `app`.
fn source_app_of(app: &str, source: SourceId) -> String {
    format!("{app}-{source}")
}

/// Any catalog: each app has a row on some sources, at most one of them
/// serving, and each source may be in any status.
fn any_table() -> impl Strategy<Value = CatalogTable> {
    let per_app = (
        proptest::collection::vec(any::<bool>(), SOURCES.len()),
        proptest::option::of(0..SOURCES.len()),
        proptest::collection::vec(2..STATUSES.len(), SOURCES.len()),
    );
    (
        proptest::collection::vec(per_app, APPS.len()),
        proptest::collection::vec(0..STATUSES.len(), SOURCES.len()),
    )
        .prop_map(|(apps, source_statuses)| {
            let mut fixture = CatalogFixture::default();
            for (source, status) in SOURCES.iter().zip(source_statuses) {
                fixture = fixture.source(*source, STATUSES[status], None);
            }
            for (app, (present, serving, statuses)) in APPS.iter().zip(apps) {
                for (index, source) in SOURCES.iter().enumerate() {
                    let status = match serving == Some(index) {
                        true => ServingStatus::Healthy,
                        false if present[index] => STATUSES[statuses[index]],
                        false => continue,
                    };
                    fixture = fixture.row(app, *source, &source_app_of(app, *source), status);
                }
            }
            fixture.build()
        })
}

/// Any connection a source could report. `index` keeps ids distinct.
fn any_connection(index: usize) -> impl Strategy<Value = Held<NoSession>> {
    (
        0..SOURCES.len(),
        0..APPS.len(),
        any::<bool>(),
        0..GRANTS.len(),
        any::<bool>(),
        0..URLS.len(),
    )
        .prop_map(move |(source, target, enabled, grant, api, url)| {
            let source = SOURCES[source];
            let app = APPS[target];
            let name = format!("{index:03}");
            let connection = match (source == SERVERS, target % 2 == 0) {
                (true, true) => server_connection(&name, URLS[url]),
                _ => connection(&name, app_key(app), &[&source_app_of(app, source)]),
            };
            let api: Option<Arc<dyn ApiConnection>> =
                api.then(|| Arc::new(Undialed { identity: None }) as _);
            Held {
                source,
                connection: SourceConnection {
                    enabled,
                    grant: GRANTS[grant],
                    api,
                    ..connection
                },
            }
        })
}

fn any_connections() -> impl Strategy<Value = Vec<Held<NoSession>>> {
    (0..12usize).prop_flat_map(|count| (0..count).map(any_connection).collect::<Vec<_>>())
}

fn any_selection() -> impl Strategy<Value = Selection> {
    prop_oneof![
        Just(Selection::All),
        proptest::sample::subsequence(APPS, 0..=APPS.len())
            .prop_map(|slugs| Selection::Apps(slugs.into_iter().map(app).collect())),
    ]
}

use crate::source::ApiConnection;

/// The input a handle's MCP connection came from.
fn mcp_input<'a>(
    inputs: &'a [Held<NoSession>],
    handle: &McpHandle<NoSession>,
) -> &'a Held<NoSession> {
    inputs
        .iter()
        .find(|input| {
            input
                .connection
                .mcp
                .as_ref()
                .is_some_and(|mcp| Arc::ptr_eq(mcp, handle.connection()))
        })
        .unwrap()
}

/// The input an API handle came from.
fn api_input<'a>(inputs: &'a [Held<NoSession>], handle: &ApiHandle) -> &'a Held<NoSession> {
    inputs
        .iter()
        .find(|input| {
            input
                .connection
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
    /// same however the sources' connections are ordered.
    #[test]
    fn one_answer_per_app(
        table in any_table(),
        (connections, shuffled) in any_connections()
            .prop_flat_map(|connections| (Just(connections.clone()), Just(connections).prop_shuffle())),
    ) {
        let resolution = run(&table, connections);
        let reordered = run(&table, shuffled);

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

    /// StatusMatchesUse: a handle (MCP or API) exists only when connected.
    #[test]
    fn status_matches_use(table in any_table(), connections in any_connections()) {
        let resolution = run(&table, connections);

        for resolved in resolution.mcp.resolved() {
            prop_assert_eq!(resolved.status == Status::Connected, resolved.mcp.is_some());
        }
        for handle in &resolution.api {
            let key = ConnectorKey::App(handle.app().clone());
            prop_assert_eq!(resolution.mcp.status(&key), Status::Connected);
        }
    }

    /// ResolveThroughTheOwnRow: an app's handle comes from a connection
    /// whose own source has a row backing one of its source apps, and that
    /// row is not deprecated; a server's from a connection no row backs.
    #[test]
    fn handles_count_only_through_their_own_sources_row(
        table in any_table(),
        connections in any_connections(),
    ) {
        let resolution = run(&table, connections.clone());

        for handle in resolution.mcp.handles() {
            let input = mcp_input(&connections, handle);
            let rows: Vec<&IntegrationRow> = input
                .connection
                .apps
                .iter()
                .filter_map(|app| table.row_of_source_app(input.source, app))
                .collect();
            match app_of(handle.key()) {
                Some(app) => {
                    let row = rows.iter().find(|row| row.integration == *app);
                    prop_assert!(row.is_some_and(|row| !table.must_reconnect(row)));
                }
                None => prop_assert!(rows.is_empty()),
            }
        }
    }

    /// ServingFirst: where the user holds a connection through an app's
    /// serving row, that is the one the app resolves through.
    #[test]
    fn the_serving_rows_connection_wins(table in any_table(), connections in any_connections()) {
        let resolution = run(&table, connections.clone());

        for app in APPS.iter().map(|slug| self::app(slug)) {
            let Some(serving) = table.serving(&app) else { continue };
            let held_there = connections.iter().any(|input| {
                input.source == serving.source
                    && input.connection.apps.contains(&serving.source_app)
            });
            if held_there {
                let through = resolution.through.get(&ConnectorKey::App(app.clone()));
                prop_assert_eq!(through.map(|through| through.source), Some(serving.source));
            }
        }
    }

    /// DisabledIsNeverUsed: nothing usable comes from a disabled connection.
    #[test]
    fn disabled_is_never_used(table in any_table(), connections in any_connections()) {
        let resolution = run(&table, connections.clone());

        for handle in resolution.mcp.handles() {
            prop_assert!(mcp_input(&connections, handle).connection.enabled);
        }
        for handle in &resolution.api {
            prop_assert!(api_input(&connections, handle).connection.enabled);
        }
    }

    /// ApiUsesTheSameConnection: API access for an app comes from the
    /// connection its MCP handle comes from, exactly when that connection
    /// has an API.
    #[test]
    fn api_comes_from_the_counted_connection(table in any_table(), connections in any_connections()) {
        let resolution = run(&table, connections.clone());

        for handle in resolution.mcp.handles() {
            let Some(app) = app_of(handle.key()) else { continue };
            let input = mcp_input(&connections, handle);
            let api = resolution.api.iter().find(|api| api.app() == app);

            prop_assert_eq!(api.is_some(), input.connection.api.is_some());
            if let Some(api) = api {
                prop_assert!(std::ptr::eq(api_input(&connections, api), input));
            }
        }
    }

    /// SelectedListIsAPermission and AgentsNeverExceedTheirOwner: a scoped
    /// answer reaches only listed apps, never a URL server under a list, and
    /// never more than its owner has.
    #[test]
    fn selection_is_a_permission(
        table in any_table(),
        connections in any_connections(),
        selection in any_selection(),
    ) {
        let resolution = run(&table, connections);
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
}
