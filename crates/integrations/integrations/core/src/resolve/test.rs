//! The rules, one named case per table row, over neutral sources (`alpha`,
//! `beta`, `gamma`, `servers`), plus properties over random inputs.

use super::*;
use crate::models::{PermitRefused, Selection};
use crate::serving::ServingStatus;
use crate::serving::fixture::CatalogFixture;
use crate::test_support::*;
use std::sync::Arc;

mod properties;

/// One connection held by `source`.
fn at(source: SourceId, connection: SourceConnection<NoSession>) -> Held<NoSession> {
    Held { source, connection }
}

fn run(table: &CatalogTable, connections: Vec<Held<NoSession>>) -> Resolution<NoSession> {
    resolve(&user(), &Actor::User, table, connections)
}

/// The connection whose handle is offered for `key`, by name.
fn handle_name(resolution: &Resolution<NoSession>, key: &ConnectorKey) -> Option<String> {
    resolution
        .mcp
        .handles()
        .find(|handle| handle.key() == key)
        .map(|handle| handle.name().to_owned())
}

/// `one` served on alpha, deprecating on beta, deprecated on gamma.
fn three_rows() -> CatalogTable {
    CatalogFixture::default()
        .serving("one", ALPHA, "one-a")
        .deprecating("one", BETA, "one-b")
        .deprecated("one", GAMMA, "one-c")
        .build()
}

/// Each row of the table: a connection held at a source to its source app
/// counts through that source's row, whatever the row's status; a
/// deprecated row needs reauth.
#[test]
fn a_connection_counts_through_its_own_sources_row_whatever_its_status() {
    let table = three_rows();
    let cases = [
        (ALPHA, "one-a", Status::Connected),
        (BETA, "one-b", Status::Connected),
        (GAMMA, "one-c", Status::NeedsReauth),
    ];
    for (source, held_app, status) in cases {
        let resolution = run(
            &table,
            vec![at(source, connection("held", app_key("one"), &[held_app]))],
        );
        assert_eq!(
            resolution.mcp.status(&app_key("one")),
            status,
            "{source} {held_app}"
        );
        assert_eq!(
            resolution
                .through
                .get(&app_key("one"))
                .map(|through| through.source),
            Some(source)
        );
    }
}

/// A connection counts as the integration its source app backs, not the
/// key the source stored it under.
#[test]
fn the_source_app_decides_the_integration_not_the_stored_key() {
    let table = CatalogFixture::default()
        .serving("two", ALPHA, "legacy-two")
        .build();
    let resolution = run(
        &table,
        vec![at(
            ALPHA,
            connection("held", app_key("legacy"), &["legacy-two"]),
        )],
    );

    assert_eq!(resolution.mcp.status(&app_key("two")), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&app_key("legacy")),
        Status::NotConnected
    );
}

/// A connection whose source apps have no row on its source counts for
/// nothing (drift), even where another source has the app.
#[test]
fn a_connection_with_no_row_counts_for_nothing() {
    let table = three_rows();
    let cases = [
        // The app has rows, but not this source's app.
        at(ALPHA, connection("stray", app_key("one"), &["one-b"])),
        // The source holds no row of it at all.
        at(SERVERS, connection("stray", app_key("one"), &["one-a"])),
        // No source apps reported.
        at(ALPHA, connection("stray", app_key("one"), &[])),
    ];
    for held in cases {
        let resolution = run(&table, vec![held]);
        assert_eq!(resolution.mcp.status(&app_key("one")), Status::NotConnected);
        assert!(resolution.through.is_empty());
    }
}

/// A server with no row behind any of its source apps is a server added by
/// URL; one whose source app a row backs is that app.
#[test]
fn a_server_is_a_url_server_unless_a_row_backs_it() {
    let table = CatalogFixture::default()
        .serving("vendor", SERVERS, "vendor")
        .build();
    let url = "https://mcp.example.com/mcp";
    let cases = [
        (
            connection("vendor", server_key(url), &["vendor"]),
            app_key("vendor"),
        ),
        (server_connection("mine", url), server_key(url)),
        (
            connection("unknown", server_key(url), &["not-a-row"]),
            server_key(url),
        ),
    ];
    for (held, counted_as) in cases {
        let resolution = run(&table, vec![at(SERVERS, held)]);
        assert_eq!(resolution.mcp.status(&counted_as), Status::Connected);
        assert_eq!(resolution.through.len(), 1);
    }
}

/// One connection at an address several rows back counts for each app,
/// and is advertised once.
#[test]
fn a_shared_address_counts_for_every_app_there_and_is_advertised_once() {
    let table = CatalogFixture::default()
        .serving("one", SERVERS, "one")
        .serving("two", SERVERS, "two")
        .build();
    let resolution = run(
        &table,
        vec![at(
            SERVERS,
            connection(
                "shared",
                server_key("https://shared.example.com/mcp"),
                &["one", "two"],
            ),
        )],
    );

    assert_eq!(resolution.mcp.status(&app_key("one")), Status::Connected);
    assert_eq!(resolution.mcp.status(&app_key("two")), Status::Connected);
    assert_eq!(resolution.mcp.destinations().len(), 1);
}

/// Grants and switches, as statuses.
#[test]
fn status_follows_the_switch_the_grant_and_the_row() {
    let table = three_rows();
    let url = "https://mcp.example.com/mcp";
    let cases: Vec<(&str, Held<NoSession>, ConnectorKey, Status)> = vec![
        (
            "disabled",
            at(
                ALPHA,
                SourceConnection {
                    enabled: false,
                    ..connection("held", app_key("one"), &["one-a"])
                },
            ),
            app_key("one"),
            Status::Disabled,
        ),
        (
            "dead grant",
            at(
                ALPHA,
                SourceConnection {
                    grant: GrantState::Dead,
                    ..connection("held", app_key("one"), &["one-a"])
                },
            ),
            app_key("one"),
            Status::NeedsReauth,
        ),
        (
            "an app with no grant",
            at(
                ALPHA,
                SourceConnection {
                    grant: GrantState::Missing,
                    ..connection("held", app_key("one"), &["one-a"])
                },
            ),
            app_key("one"),
            Status::NeedsReauth,
        ),
        (
            "needs a scope",
            at(
                ALPHA,
                SourceConnection {
                    grant: GrantState::NeedsScope,
                    ..connection("held", app_key("one"), &["one-a"])
                },
            ),
            app_key("one"),
            Status::Connected,
        ),
        (
            "a server with no grant",
            at(SERVERS, server_connection("mine", url)),
            server_key(url),
            Status::Connected,
        ),
        (
            "a server whose grant is dead",
            at(
                SERVERS,
                SourceConnection {
                    grant: GrantState::Dead,
                    ..server_connection("mine", url)
                },
            ),
            server_key(url),
            Status::NeedsReauth,
        ),
        (
            "disabled through a deprecated row",
            at(
                GAMMA,
                SourceConnection {
                    enabled: false,
                    ..connection("held", app_key("one"), &["one-c"])
                },
            ),
            app_key("one"),
            Status::Disabled,
        ),
    ];
    for (case, held, key, status) in cases {
        let resolution = run(&table, vec![held]);
        assert_eq!(resolution.mcp.status(&key), status, "{case}");
        assert_eq!(
            resolution.mcp.handles().any(|handle| *handle.key() == key),
            status == Status::Connected,
            "{case}"
        );
    }
}

/// A deprecated source makes every row on it must-reconnect.
#[test]
fn a_deprecated_source_needs_reauth_whatever_its_rows_say() {
    let table = CatalogFixture::default()
        .source(BETA, ServingStatus::Deprecated, Some("gone"))
        .serving("one", ALPHA, "one-a")
        .deprecating("one", BETA, "one-b")
        .build();
    let resolution = run(
        &table,
        vec![at(BETA, connection("held", app_key("one"), &["one-b"]))],
    );

    assert_eq!(resolution.mcp.status(&app_key("one")), Status::NeedsReauth);
}

/// Ties: the serving row's connection first, then the most usable, then by
/// source and connection id; never the input's order.
#[test]
fn ties_go_to_the_serving_row_then_the_most_usable_then_the_id() {
    let table = three_rows();
    let serving = || at(ALPHA, connection("serving", app_key("one"), &["one-a"]));
    let older = || at(BETA, connection("older", app_key("one"), &["one-b"]));
    let cases: Vec<(&str, Vec<Held<NoSession>>, &str)> = vec![
        (
            "serving beats deprecating",
            vec![older(), serving()],
            "serving",
        ),
        (
            "a disabled serving connection still wins over another source",
            vec![
                older(),
                at(
                    ALPHA,
                    SourceConnection {
                        enabled: false,
                        ..connection("serving", app_key("one"), &["one-a"])
                    },
                ),
            ],
            "",
        ),
        (
            "the usable one of two on one row",
            vec![
                at(
                    ALPHA,
                    SourceConnection {
                        grant: GrantState::Dead,
                        ..connection("a-dead", app_key("one"), &["one-a"])
                    },
                ),
                at(ALPHA, connection("b-working", app_key("one"), &["one-a"])),
            ],
            "b-working",
        ),
        (
            "the lower id of two equal ones",
            vec![
                at(ALPHA, connection("b", app_key("one"), &["one-a"])),
                at(ALPHA, connection("a", app_key("one"), &["one-a"])),
            ],
            "a",
        ),
    ];
    for (case, connections, winner) in cases {
        let mut reversed = connections.clone();
        reversed.reverse();
        for input in [connections, reversed] {
            let resolution = run(&table, input);
            assert_eq!(
                handle_name(&resolution, &app_key("one")).unwrap_or_default(),
                winner,
                "{case}"
            );
        }
    }
}

/// API access comes from the counted connection only, for an app; an
/// endpoint of another integration gets its parent's.
#[test]
fn api_access_comes_from_the_counted_connection_or_the_parent() {
    let table = CatalogFixture::default()
        .serving("suite", ALPHA, "suite")
        .serving("suite_files", ALPHA, "suite/files")
        .part_of("suite")
        .serving("solo", BETA, "solo")
        .build();
    let url = "https://mcp.example.com/mcp";
    let resolution = run(
        &table,
        vec![
            at(ALPHA, connection("suite", app_key("suite"), &["suite"])),
            at(
                SERVERS,
                SourceConnection {
                    api: Some(Arc::new(Undialed { identity: None })),
                    ..server_connection("mine", url)
                },
            ),
        ],
    );

    let suite = api_access(resolution.api.clone(), &app("suite"), None);
    assert_eq!(suite.map(|handle| handle.app().clone()), Some(app("suite")));
    let files = api_access(
        resolution.api.clone(),
        &app("suite_files"),
        table.part_of(&app("suite_files")),
    );
    assert_eq!(files.map(|handle| handle.app().clone()), Some(app("suite")));
    assert!(api_access(resolution.api.clone(), &app("solo"), None).is_none());
    // A server added by URL never gives API access.
    assert_eq!(resolution.api.len(), 1);
}

/// Connecting a product connects its parent, so a product with no
/// connection of its own stands where the parent's connection at its source
/// does: connected with it, and named after it. A parent held at another
/// source does not serve the product, and nothing else changes: the
/// product gets no handle of its own.
#[test]
fn a_product_stands_with_its_parents_connection_at_its_source() {
    let table = CatalogFixture::default()
        .serving("suite", ALPHA, "suite")
        .serving("suite_files", ALPHA, "suite/files")
        .part_of("suite")
        .serving("other", ALPHA, "other")
        .deprecating("other", BETA, "other-b")
        .serving("other_files", BETA, "other/files")
        .part_of("other")
        .build();
    let resolution = run(
        &table,
        vec![
            at(ALPHA, connection("Suite", app_key("suite"), &["suite"])),
            at(ALPHA, connection("Other", app_key("other"), &["other"])),
        ],
    );
    let files = ConnectorKey::App(app("suite_files"));

    assert_eq!(resolution.mcp.status(&files), Status::Connected);
    assert_eq!(resolution.mcp.connected_name(&files), Some("Suite"));
    assert!(handle_name(&resolution, &files).is_none());
    let other_files = ConnectorKey::App(app("other_files"));
    assert_eq!(resolution.mcp.status(&other_files), Status::NotConnected);
    assert_eq!(resolution.mcp.connected_name(&other_files), None);

    let off = run(
        &table,
        vec![at(
            ALPHA,
            SourceConnection {
                enabled: false,
                ..connection("Suite", app_key("suite"), &["suite"])
            },
        )],
    );
    assert_eq!(off.mcp.status(&files), Status::Disabled);
    assert_eq!(off.mcp.connected_name(&files), None);
}

/// Every handle records its calls as made by the actor resolution was
/// asked for.
#[test]
fn handles_carry_the_actor() {
    let table = three_rows();
    let actor = Actor::Import {
        job: "job-1".to_owned(),
    };
    let resolution = resolve(
        &user(),
        &actor,
        &table,
        vec![at(ALPHA, connection("held", app_key("one"), &["one-a"]))],
    );

    assert!(
        resolution
            .mcp
            .handles()
            .all(|handle| *handle.actor() == actor)
    );
    assert!(resolution.api.iter().all(|handle| *handle.actor() == actor));
}

/// Scope: selected apps reach only those apps; an unconnected selected app
/// is advertised and asks to connect; scoping again only narrows.
#[test]
fn a_selection_is_a_permission() {
    let table = CatalogFixture::default()
        .serving("one", ALPHA, "one")
        .serving("two", ALPHA, "two")
        .serving("three", ALPHA, "three")
        .build();
    let url = "https://mcp.example.com/mcp";
    let resolution = run(
        &table,
        vec![
            at(ALPHA, app_connection("one", &["one"])),
            at(ALPHA, app_connection("two", &["two"])),
            at(SERVERS, server_connection("mine", url)),
        ],
    );
    let scoped = resolution
        .mcp
        .scoped(&Selection::Apps(vec![app("one"), app("three")]));

    assert!(scoped.permit(&app_key("one")).is_ok());
    assert_eq!(
        scoped.permit(&app_key("two")).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped.permit(&server_key(url)).unwrap_err(),
        PermitRefused::OutOfScope
    );
    assert_eq!(
        scoped.permit(&app_key("three")).unwrap_err(),
        PermitRefused::NotUsable(Status::NotConnected)
    );
    assert!(
        !scoped
            .permit_unconnected(&app_key("three"))
            .unwrap()
            .is_connected()
    );
    assert_eq!(
        scoped.destinations(),
        vec![app_key("one"), app_key("three")]
    );

    let narrower = scoped.scoped(&Selection::Apps(vec![app("two"), app("three")]));
    assert_eq!(narrower.destinations(), vec![app_key("three")]);
    assert_eq!(resolution.mcp.scoped(&Selection::All).handles().count(), 3);
}
