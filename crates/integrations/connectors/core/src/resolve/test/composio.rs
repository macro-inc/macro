//! The rules for Composio with `connect-v2` on: Composio is last in the
//! shared source order (Macro's own, the connector, Nango, Composio), so it
//! counts only for an app none of the others serves, and no app is served by
//! two sources. With the flag off, or the `composio` flag off, Composio is
//! never read.

use super::connect_v2::connector;
use super::nango::nango;
use super::*;
use crate::catalog::{SOURCE_PRECEDENCE, preferred_source};

/// Composio's enabled auth configs: Asana (no one else serves it), Notion
/// (the connector serves it), Slack and Linear (the connector and Nango both
/// serve them), Microsoft Teams (Nango serves it, the connector doesn't) and
/// GitHub (Macro's own).
fn composio() -> ComposioApps {
    ComposioApps::new(
        [
            "asana",
            "notion",
            "slack",
            "microsoft_teams",
            "linear",
            "github",
        ]
        .into_iter()
        .map(app),
    )
}

/// The connector of the shared tests, plus Notion.
fn connector_with_notion() -> ConnectorSupport {
    ConnectorSupport::new([
        (app("slack"), Surfaces::new(true, false)),
        (app("linear"), Surfaces::new(true, true)),
        (app("stripe"), Surfaces::new(true, false)),
        (app("notion"), Surfaces::new(true, true)),
    ])
}

fn run_on(connections: Vec<SourceConnection<NoSession>>) -> Resolution<NoSession> {
    resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &connector_with_notion(),
        &nango(),
        &composio(),
        connections,
    )
}

fn counted_on(slug: &str) -> Option<SourceKind> {
    counted_source(
        &app(slug),
        ConnectV2Flag::On,
        &overlays(),
        &connector_with_notion(),
        &nango(),
        &composio(),
    )
}

#[test]
fn the_shared_order_puts_composio_last() {
    assert_eq!(
        SOURCE_PRECEDENCE,
        [
            SourceKind::GithubLink,
            SourceKind::ConnectV2,
            SourceKind::Nango,
            SourceKind::Composio,
        ]
    );
    // Each pair: the higher source wins.
    for (index, higher) in SOURCE_PRECEDENCE.iter().enumerate() {
        for lower in &SOURCE_PRECEDENCE[index + 1..] {
            assert_eq!(preferred_source(&[*lower, *higher]), Some(*higher));
            assert_eq!(preferred_source(&[*higher, *lower]), Some(*higher));
        }
        assert_eq!(preferred_source(&[*higher]), Some(*higher));
    }
    assert_eq!(preferred_source(&[]), None);
    assert_eq!(preferred_source(&[SourceKind::Pipedream]), None);
}

/// Composio counts only where no source above it serves the app.
#[test]
fn composio_counts_only_where_nothing_above_it_serves() {
    assert_eq!(counted_on("asana"), Some(SourceKind::Composio));
    assert_eq!(counted_on("notion"), Some(SourceKind::ConnectV2));
    assert_eq!(counted_on("slack"), Some(SourceKind::ConnectV2));
    assert_eq!(counted_on("microsoft_teams"), Some(SourceKind::Nango));
    assert_eq!(counted_on("linear"), Some(SourceKind::ConnectV2));
    assert_eq!(counted_on("github"), Some(SourceKind::GithubLink));
    assert_eq!(counted_on("figma"), None);
}

#[test]
fn a_composio_duplicate_never_counts() {
    let resolution = run_on(vec![
        held(SourceKind::Composio, app_key("notion")),
        held(SourceKind::Composio, app_key("microsoft_teams")),
        held(SourceKind::Composio, app_key("asana")),
        held(SourceKind::Nango, app_key("microsoft_teams")),
    ]);

    assert_eq!(
        resolution.mcp.status(&app_key("notion")),
        Status::NotConnected
    );
    assert_eq!(
        handle_name(&resolution, &app_key("microsoft_teams")).as_deref(),
        Some("Nango")
    );
    assert_eq!(
        handle_name(&resolution, &app_key("asana")).as_deref(),
        Some("Composio")
    );
}

/// Without the connector or Nango serving it, an app Composio serves is
/// Composio's.
#[test]
fn composio_takes_an_app_the_others_stop_serving() {
    assert_eq!(
        counted_source(
            &app("notion"),
            ConnectV2Flag::On,
            &overlays(),
            &connector(),
            &NangoApps::default(),
            &composio(),
        ),
        Some(SourceKind::Composio)
    );
}

#[test]
fn a_composio_connection_to_an_app_composio_no_longer_serves_is_not_connected() {
    let resolution = run_on(vec![held(SourceKind::Composio, app_key("figma"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("figma")),
        Status::NotConnected
    );
    assert!(resolution.api.is_empty());
}

#[test]
fn composio_never_counts_with_the_flag_off() {
    let resolution = resolve(
        &user(),
        ConnectV2Flag::Off,
        &overlays(),
        &connector_with_notion(),
        &nango(),
        &composio(),
        vec![
            held(SourceKind::Composio, app_key("asana")),
            held(SourceKind::Pipedream, app_key("notion")),
            held(SourceKind::Composio, app_key("notion")),
        ],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NotConnected
    );
    assert_eq!(
        handle_name(&resolution, &app_key("notion")).as_deref(),
        Some("Pipedream")
    );
}

/// With `connect-v2` on and `composio` off the rules see no Composio apps:
/// Asana, which only Composio serves, is nothing.
#[test]
fn composio_off_serves_nothing_through_composio() {
    let rollout = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: true,
        nango: false,
        composio: false,
    }));
    let composio = rollout.composio_apps(&Arc::new(composio()));
    let resolution = resolve(
        &user(),
        rollout.flag,
        &overlays(),
        &connector_with_notion(),
        &NangoApps::default(),
        &composio,
        vec![
            held(SourceKind::ConnectV2, app_key("notion")),
            held(SourceKind::Composio, app_key("asana")),
        ],
    );

    assert_eq!(
        handle_name(&resolution, &app_key("notion")).as_deref(),
        Some("ConnectV2")
    );
    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NotConnected
    );
}

#[test]
fn which_sources_the_composio_flag_reads() {
    let rollout = |connect_v2: bool, composio: bool| {
        Rollout::from_read(Ok(RolloutFlags {
            connect_v2,
            nango: false,
            composio,
        }))
    };

    assert!(!reads(SourceKind::Composio, rollout(false, false)));
    assert!(!reads(SourceKind::Composio, rollout(true, false)));
    assert!(!reads(SourceKind::Composio, rollout(false, true)));
    assert!(reads(SourceKind::Composio, rollout(true, true)));
    assert!(!reads(SourceKind::Nango, rollout(true, true)));
}

#[test]
fn composio_is_off_without_connect_v2_or_a_good_read() {
    let without = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: false,
        nango: false,
        composio: true,
    }));
    assert_eq!(without.composio, ComposioFlag::Off);

    let failed = Rollout::from_read(Err(rootcause::report!("down")));
    assert_eq!(failed.composio, ComposioFlag::Off);

    let on = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: true,
        nango: false,
        composio: true,
    }));
    assert_eq!(on.composio, ComposioFlag::On);
}

#[test]
fn composio_counts_for_apps_only() {
    assert!(can_count(SourceKind::Composio, Sought::App(&app("notion"))));
    assert!(!can_count(SourceKind::Composio, Sought::Servers));
}

#[test]
fn api_comes_from_composio() {
    let resolution = run_on(vec![held(SourceKind::Composio, app_key("asana"))]);

    let apps: Vec<_> = resolution
        .api
        .iter()
        .map(|handle| handle.app().as_str().to_owned())
        .collect();
    assert_eq!(apps, ["asana"]);
}

#[test]
fn a_disabled_composio_connection_is_disabled() {
    let resolution = run_on(vec![disabled(held(SourceKind::Composio, app_key("asana")))]);

    assert_eq!(resolution.mcp.status(&app_key("asana")), Status::Disabled);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

#[test]
fn a_dead_composio_connection_needs_reauth() {
    let resolution = run_on(vec![unauthorized(held(
        SourceKind::Composio,
        app_key("asana"),
    ))]);

    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NeedsReauth
    );
    assert!(resolution.api.is_empty());
}

/// Each hosted source follows only its own flag: `nango` on and `composio`
/// off reads and counts Nango only; `nango` off and `composio` on, Composio
/// only.
#[test]
fn nango_and_composio_each_follow_their_own_flag() {
    let configured_nango = Arc::new(nango());
    let configured_composio = Arc::new(composio());
    let run = |nango_on: bool, composio_on: bool| {
        let rollout = Rollout::from_read(Ok(RolloutFlags {
            connect_v2: true,
            nango: nango_on,
            composio: composio_on,
        }));
        let resolution = resolve(
            &user(),
            rollout.flag,
            &overlays(),
            &connector_with_notion(),
            &rollout.nango_apps(&configured_nango),
            &rollout.composio_apps(&configured_composio),
            vec![
                held(SourceKind::Nango, app_key("hubspot")),
                held(SourceKind::Composio, app_key("asana")),
            ],
        );
        (rollout, resolution)
    };

    let (rollout, nango_only) = run(true, false);
    assert!(reads(SourceKind::Nango, rollout));
    assert!(!reads(SourceKind::Composio, rollout));
    assert_eq!(
        nango_only.mcp.status(&app_key("hubspot")),
        Status::Connected
    );
    assert_eq!(
        nango_only.mcp.status(&app_key("asana")),
        Status::NotConnected
    );

    let (rollout, composio_only) = run(false, true);
    assert!(!reads(SourceKind::Nango, rollout));
    assert!(reads(SourceKind::Composio, rollout));
    assert_eq!(
        composio_only.mcp.status(&app_key("asana")),
        Status::Connected
    );
    assert_eq!(
        composio_only.mcp.status(&app_key("hubspot")),
        Status::NotConnected
    );
}
