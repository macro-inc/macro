//! The rules for Nango Cloud with `connect-v2` on: Nango follows the shared
//! source order (Macro's own, the connector, Nango, Composio), so an app it
//! serves goes to Nango only where the connector doesn't serve it. With the
//! flag off Nango is never read.

use super::connect_v2::connector;
use super::*;

/// Nango has integrations for Slack, HubSpot, Microsoft Teams and Linear.
/// The connector serves Slack, Linear and Stripe.
pub(super) fn nango() -> NangoApps {
    NangoApps::new(
        ["slack", "hubspot", "microsoft_teams", "linear"]
            .into_iter()
            .map(app),
    )
}

fn run_on(connections: Vec<SourceConnection<NoSession>>) -> Resolution<NoSession> {
    resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &connector(),
        &nango(),
        &ComposioApps::default(),
        connections,
    )
}

/// The connector is above Nango: a Slack connection through Nango is a
/// duplicate and never counts.
#[test]
fn the_connector_counts_over_nango_for_slack() {
    let resolution = run_on(vec![
        held(SourceKind::ConnectV2, app_key("slack")),
        held(SourceKind::Nango, app_key("slack")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("slack")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn a_nango_connection_to_an_app_the_connector_serves_is_not_connected() {
    let resolution = run_on(vec![held(SourceKind::Nango, app_key("slack"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("slack")),
        Status::NotConnected
    );
    assert_eq!(handle_name(&resolution, &app_key("slack")), None);
}

#[test]
fn the_connector_counts_where_both_serve_the_app() {
    let resolution = run_on(vec![
        held(SourceKind::Nango, app_key("linear")),
        held(SourceKind::ConnectV2, app_key("linear")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("linear")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn nango_counts_for_an_app_the_connector_does_not_serve() {
    let resolution = run_on(vec![
        held(SourceKind::Nango, app_key("microsoft_teams")),
        held(SourceKind::Nango, app_key("hubspot")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("microsoft_teams")).as_deref(),
        Some("Nango")
    );
    assert_eq!(
        handle_name(&resolution, &app_key("hubspot")).as_deref(),
        Some("Nango")
    );
}

#[test]
fn a_nango_connection_to_an_app_nango_no_longer_serves_is_not_connected() {
    let resolution = run_on(vec![held(SourceKind::Nango, app_key("asana"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NotConnected
    );
    assert!(resolution.api.is_empty());
}

#[test]
fn nango_never_counts_with_the_flag_off() {
    let off = |connections| {
        resolve(
            &user(),
            ConnectV2Flag::Off,
            &overlays(),
            &connector(),
            &nango(),
            &ComposioApps::default(),
            connections,
        )
    };

    let both = off(vec![
        held(SourceKind::Nango, app_key("microsoft_teams")),
        held(SourceKind::Pipedream, app_key("microsoft_teams")),
    ]);
    let only_nango = off(vec![held(SourceKind::Nango, app_key("microsoft_teams"))]);

    assert_eq!(
        handle_name(&both, &app_key("microsoft_teams")).as_deref(),
        Some("Pipedream")
    );
    assert_eq!(
        only_nango.mcp.status(&app_key("microsoft_teams")),
        Status::NotConnected
    );
}

/// With `connect-v2` on and `nango` off the rules see no Nango apps: Teams,
/// which only Nango serves, is nothing.
#[test]
fn nango_off_serves_nothing_through_nango() {
    let rollout = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: true,
        nango: false,
        composio: false,
    }));
    let nango = rollout.nango_apps(&Arc::new(nango()));
    let resolution = resolve(
        &user(),
        rollout.flag,
        &overlays(),
        &connector(),
        &nango,
        &ComposioApps::default(),
        vec![
            held(SourceKind::ConnectV2, app_key("slack")),
            held(SourceKind::Nango, app_key("slack")),
            held(SourceKind::Nango, app_key("microsoft_teams")),
        ],
    );

    assert_eq!(
        handle_name(&resolution, &app_key("slack")).as_deref(),
        Some("ConnectV2")
    );
    assert_eq!(
        resolution.mcp.status(&app_key("microsoft_teams")),
        Status::NotConnected
    );
    assert_eq!(
        counted_source(
            &app("microsoft_teams"),
            rollout.flag,
            &overlays(),
            &connector(),
            &nango,
            &ComposioApps::default(),
        ),
        None
    );
}

#[test]
fn api_comes_from_nango() {
    let resolution = run_on(vec![held(SourceKind::Nango, app_key("hubspot"))]);

    let apps: Vec<_> = resolution
        .api
        .iter()
        .map(|handle| handle.app().as_str().to_owned())
        .collect();
    assert_eq!(apps, ["hubspot"]);
}

#[test]
fn a_disabled_nango_connection_is_disabled() {
    let resolution = run_on(vec![disabled(held(SourceKind::Nango, app_key("hubspot")))]);

    assert_eq!(resolution.mcp.status(&app_key("hubspot")), Status::Disabled);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

/// `slack_v2` is `slack` (rule 4): where the connector doesn't serve Slack,
/// a Nango `slack_v2` row counts for it.
#[test]
fn slack_v2_through_nango_is_slack() {
    let resolution = resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &ConnectorSupport::default(),
        &nango(),
        &ComposioApps::default(),
        vec![held(SourceKind::Nango, app_key("slack_v2"))],
    );

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
    assert_eq!(
        handle_name(&resolution, &app_key("slack")).as_deref(),
        Some("Nango")
    );
}

#[test]
fn a_url_server_still_counts_beside_nango() {
    let url = "https://tools.example.com/mcp";
    let resolution = run_on(vec![
        held(SourceKind::Nango, app_key("hubspot")),
        held(SourceKind::Native, server_key(url)),
    ]);

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
    assert_eq!(
        resolution.mcp.status(&app_key("hubspot")),
        Status::Connected
    );
}
