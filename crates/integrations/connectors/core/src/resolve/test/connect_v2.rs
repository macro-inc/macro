//! The rules with `connect-v2` on, one named case per table cell: the
//! connector service and Macro's own OAuth apps (the GitHub link) are the
//! only app sources; servers added by URL still count.

use super::*;

/// The connector serves Slack, Linear and Stripe (an overlaid app), Linear
/// with an API.
pub(super) fn connector() -> ConnectorSupport {
    ConnectorSupport::new([
        (app("slack"), Surfaces::new(true, false)),
        (app("linear"), Surfaces::new(true, true)),
        (app("stripe"), Surfaces::new(true, false)),
    ])
}

fn run_on(connections: Vec<SourceConnection<NoSession>>) -> Resolution<NoSession> {
    resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &connector(),
        &NangoApps::default(),
        connections,
    )
}

fn connected_through(resolution: &Resolution<NoSession>, key: &ConnectorKey) -> Option<String> {
    handle_name(resolution, key)
}

#[test]
fn github_counts_the_account_link() {
    let resolution = run_on(vec![
        held(SourceKind::GithubLink, app_key("github")),
        held(SourceKind::ConnectV2, app_key("github")),
        held(SourceKind::Pipedream, app_key("github")),
    ]);

    assert_eq!(
        connected_through(&resolution, &app_key("github")).as_deref(),
        Some("GithubLink")
    );
}

#[test]
fn an_app_the_connector_serves_counts_the_connector() {
    let resolution = run_on(vec![
        held(SourceKind::Pipedream, app_key("linear")),
        held(SourceKind::ConnectV2, app_key("linear")),
    ]);

    assert_eq!(
        connected_through(&resolution, &app_key("linear")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn slack_comes_through_the_connector() {
    let resolution = run_on(vec![held(SourceKind::ConnectV2, app_key("slack_v2"))]);

    assert_eq!(resolution.mcp.status(&app_key("slack")), Status::Connected);
    assert_eq!(
        connected_through(&resolution, &app_key("slack")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn a_pipedream_connection_never_counts() {
    // Asana is not served by the connector, Linear is: Pipedream counts for
    // neither.
    let resolution = run_on(vec![
        held(SourceKind::Pipedream, app_key("asana")),
        held(SourceKind::Pipedream, app_key("linear")),
    ]);

    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NotConnected
    );
    assert!(resolution.api.is_empty());
}

#[test]
fn a_native_overlay_never_counts() {
    // Figma is overlaid and not served by the connector; Stripe is overlaid
    // and served by it.
    let resolution = run_on(vec![
        held(SourceKind::Native, server_key(FIGMA_SERVER)),
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
    ]);

    assert_eq!(
        resolution.mcp.status(&app_key("figma")),
        Status::NotConnected
    );
    assert_eq!(
        resolution.mcp.status(&app_key("stripe")),
        Status::NotConnected
    );
    assert_eq!(resolution.mcp.handles().count(), 0);
}

#[test]
fn an_overlaid_app_the_connector_serves_counts_the_connector() {
    let resolution = run_on(vec![
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
        held(SourceKind::ConnectV2, app_key("stripe")),
    ]);

    assert_eq!(
        connected_through(&resolution, &app_key("stripe")).as_deref(),
        Some("ConnectV2")
    );
}

#[test]
fn a_connector_connection_to_an_app_it_no_longer_serves_is_not_connected() {
    let resolution = run_on(vec![held(SourceKind::ConnectV2, app_key("asana"))]);

    assert_eq!(
        resolution.mcp.status(&app_key("asana")),
        Status::NotConnected
    );
}

#[test]
fn a_server_added_by_url_still_counts() {
    let url = "https://tools.example.com/mcp";
    let resolution = run_on(vec![held(SourceKind::Native, server_key(url))]);

    assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
}

#[test]
fn api_comes_from_the_connector_where_its_catalog_lists_one() {
    let resolution = run_on(vec![
        held(SourceKind::ConnectV2, app_key("linear")),
        held(SourceKind::ConnectV2, app_key("slack")),
    ]);

    let apps: Vec<_> = resolution
        .api
        .iter()
        .map(|handle| handle.app().as_str().to_owned())
        .collect();
    assert_eq!(apps, ["linear"]);
}

#[test]
fn a_disabled_connector_connection_does_not_fall_back() {
    let resolution = run_on(vec![
        disabled(held(SourceKind::ConnectV2, app_key("linear"))),
        held(SourceKind::Pipedream, app_key("linear")),
    ]);

    assert_eq!(resolution.mcp.status(&app_key("linear")), Status::Disabled);
}

#[test]
fn a_dead_connector_grant_needs_reauth() {
    let resolution = run_on(vec![unauthorized(held(
        SourceKind::ConnectV2,
        app_key("linear"),
    ))]);

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NeedsReauth
    );
}

#[test]
fn flag_off_the_connector_never_counts() {
    let resolution = resolve(
        &user(),
        ConnectV2Flag::Off,
        &overlays(),
        &connector(),
        &NangoApps::default(),
        vec![held(SourceKind::ConnectV2, app_key("linear"))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NotConnected
    );
}

#[test]
fn which_sources_each_flag_reads() {
    for source in [SourceKind::Native, SourceKind::GithubLink] {
        assert!(reads(source, ConnectV2Flag::Off));
        assert!(reads(source, ConnectV2Flag::On));
    }
    assert!(reads(SourceKind::Pipedream, ConnectV2Flag::Off));
    assert!(!reads(SourceKind::Pipedream, ConnectV2Flag::On));
    assert!(!reads(SourceKind::ConnectV2, ConnectV2Flag::Off));
    assert!(reads(SourceKind::ConnectV2, ConnectV2Flag::On));
    assert!(!reads(SourceKind::Nango, ConnectV2Flag::Off));
    assert!(reads(SourceKind::Nango, ConnectV2Flag::On));
}

#[test]
fn nango_counts_for_apps_only() {
    assert!(can_count(SourceKind::Nango, Sought::App(&app("slack"))));
    assert!(!can_count(SourceKind::Nango, Sought::Servers));
}

#[test]
fn a_failed_flag_read_is_off() {
    assert_eq!(
        ConnectV2Flag::from_read(Err(rootcause::report!("down"))),
        ConnectV2Flag::Off
    );
    assert_eq!(ConnectV2Flag::from_read(Ok(true)), ConnectV2Flag::On);
}

#[test]
fn counted_source_table() {
    let overlays = overlays();
    let connector = connector();
    let nango = super::nango::nango();
    let on =
        |slug: &str| counted_source(&app(slug), ConnectV2Flag::On, &overlays, &connector, &nango);
    let off = |slug: &str| {
        counted_source(
            &app(slug),
            ConnectV2Flag::Off,
            &overlays,
            &connector,
            &nango,
        )
    };

    assert_eq!(off("github"), Some(SourceKind::GithubLink));
    assert_eq!(on("github"), Some(SourceKind::GithubLink));
    assert_eq!(off("stripe"), Some(SourceKind::Native));
    assert_eq!(on("stripe"), Some(SourceKind::ConnectV2));
    assert_eq!(off("figma"), Some(SourceKind::Native));
    assert_eq!(on("figma"), None);
    assert_eq!(off("linear"), Some(SourceKind::Pipedream));
    assert_eq!(on("linear"), Some(SourceKind::ConnectV2));
    assert_eq!(off("asana"), Some(SourceKind::Pipedream));
    assert_eq!(on("asana"), None);
    // Nango over the connector, under it where it serves the app, and alone
    // where it doesn't.
    assert_eq!(off("slack"), Some(SourceKind::Pipedream));
    assert_eq!(on("slack"), Some(SourceKind::Nango));
    assert_eq!(on("hubspot"), Some(SourceKind::Nango));
    assert_eq!(off("microsoft_teams"), Some(SourceKind::Pipedream));
    assert_eq!(on("microsoft_teams"), Some(SourceKind::Nango));
}
