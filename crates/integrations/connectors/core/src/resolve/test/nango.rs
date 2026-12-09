//! The rules for Nango Cloud with `connect-v2` on: an allowlisted app goes to
//! Nango where it is over the connector, or where it is under it and the
//! connector does not serve the app. With the flag off Nango is never read.

use super::connect_v2::connector;
use super::*;
use crate::catalog::NangoPrecedence;

/// Nango serves Slack and HubSpot over the connector, Microsoft Teams and
/// Linear under it. The connector serves Slack, Linear and Stripe.
pub(super) fn nango() -> NangoApps {
    NangoApps::new([
        (app("slack"), NangoPrecedence::OverConnector),
        (app("hubspot"), NangoPrecedence::OverConnector),
        (app("microsoft_teams"), NangoPrecedence::UnderConnector),
        (app("linear"), NangoPrecedence::UnderConnector),
    ])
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

#[test]
fn nango_over_the_connector_counts_for_slack() {
    let resolution = run_on(vec![
        held(SourceKind::ConnectV2, app_key("slack")),
        held(SourceKind::Nango, app_key("slack")),
    ]);

    assert_eq!(
        handle_name(&resolution, &app_key("slack")).as_deref(),
        Some("Nango")
    );
}

#[test]
fn a_connector_connection_to_an_app_nango_serves_over_it_is_not_connected() {
    let resolution = run_on(vec![held(SourceKind::ConnectV2, app_key("slack"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("slack")),
        Status::NotConnected
    );
    assert_eq!(handle_name(&resolution, &app_key("slack")), None);
}

#[test]
fn the_connector_counts_where_nango_is_under_it() {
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
fn nango_counts_for_an_allowlisted_app_the_connector_does_not_serve() {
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
fn a_nango_connection_to_an_app_off_the_allowlist_is_not_connected() {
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

/// With `connect-v2` on and `nango` off the rules see no allowlist: Slack
/// is the connector's again, and Teams, which only Nango serves, is nothing.
#[test]
fn nango_off_gives_its_apps_back_to_the_connector() {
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
fn a_disabled_nango_connection_does_not_fall_back_to_the_connector() {
    let resolution = run_on(vec![
        disabled(held(SourceKind::Nango, app_key("slack"))),
        held(SourceKind::ConnectV2, app_key("slack")),
    ]);

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Disabled);
    assert_eq!(resolution.mcp.handles().count(), 0);
}

#[test]
fn slack_v2_through_nango_is_slack() {
    let resolution = run_on(vec![held(SourceKind::Nango, app_key("slack_v2"))]);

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
