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

/// API access comes from the counted connection only, for an app.
#[test]
fn api_access_comes_from_the_counted_connection() {
    let table = CatalogFixture::default()
        .serving("suite", ALPHA, "suite")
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

    let suite = api_access(resolution.api.clone(), &app("suite"));
    assert_eq!(suite.map(|handle| handle.app().clone()), Some(app("suite")));
    assert!(api_access(resolution.api.clone(), &app("solo")).is_none());
    // A server added by URL never gives API access.
    assert_eq!(resolution.api.len(), 1);
}

/// A legacy product id (`google_drive`) stands where its integration's
/// connection does: connected with it and named after it, with no handle of
/// its own.
#[test]
fn a_legacy_product_id_stands_with_its_integration() {
    let table = CatalogFixture::default()
        .serving("google", ALPHA, "google")
        .build();
    let resolution = run(
        &table,
        vec![at(
            ALPHA,
            connection("Google", app_key("google"), &["google"]),
        )],
    );
    let drive = ConnectorKey::App(app("google_drive"));

    assert_eq!(resolution.mcp.status(&drive), Status::Connected);
    assert_eq!(resolution.mcp.connected_name(&drive), Some("Google"));
    assert!(handle_name(&resolution, &drive).is_none());
    assert_eq!(
        resolution
            .mcp
            .status(&ConnectorKey::App(app("microsoft_excel"))),
        Status::NotConnected
    );
}

/// A connection none of whose source apps has a row any more (a deprecated
/// source's connection to a legacy product, whose rows were deleted) counts
/// for the integration its store records, needing to be made again: it is
/// never dialed, never beats a connection through a row, and does not
/// count when its store records nothing.
#[test]
fn a_connection_whose_rows_are_gone_counts_for_its_integration_as_must_reconnect() {
    let table = CatalogFixture::default()
        .serving("google", ALPHA, "google")
        .deprecated("slack", BETA, "slack_v2")
        .build();
    let orphan = |name: &str| SourceConnection {
        integration: Some(app("google")),
        ..connection(name, app_key("google_drive"), &["google_drive"])
    };

    let alone = run(&table, vec![at(BETA, orphan("Drive"))]);
    let google = app_key("google");
    let resolved = alone
        .mcp
        .resolved()
        .iter()
        .find(|resolved| resolved.key == google)
        .expect("the connection counts for google");
    assert_eq!(resolved.status, Status::NeedsReauth);
    assert!(handle_name(&alone, &google).is_none());
    assert!(alone.api.is_empty());
    let through = alone.through.get(&google).unwrap();
    assert_eq!(through.source, BETA);
    let row = through.row.as_ref().unwrap();
    assert!(table.must_reconnect(row));
    assert_eq!(
        table.notices(row).first().map(|notice| notice.kind),
        Some(crate::serving::NoticeKind::MustReconnect)
    );
    assert_eq!(
        alone.mcp.status(&ConnectorKey::App(app("google_drive"))),
        Status::NeedsReauth
    );

    let beside = run(
        &table,
        vec![
            at(BETA, orphan("Drive")),
            at(ALPHA, connection("Google", app_key("google"), &["google"])),
        ],
    );
    assert_eq!(beside.mcp.status(&google), Status::Connected);
    assert_eq!(handle_name(&beside, &google).as_deref(), Some("Google"));

    let unrecorded = run(
        &table,
        vec![at(
            BETA,
            connection("Drive", app_key("google_drive"), &["google_drive"]),
        )],
    );
    assert!(unrecorded.mcp.resolved().is_empty());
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
