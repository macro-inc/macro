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
        &ComposioApps::default(),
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
fn a_native_overlay_never_counts_for_its_app() {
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
}

/// A connection made straight to a vendor's own server stays: it is a
/// server added by URL, listed, with its tools, whether or not the
/// connector serves the app.
#[test]
fn a_direct_connection_to_an_overlay_server_is_kept_as_a_server_by_url() {
    let resolution = run_on(vec![
        held(SourceKind::Native, server_key(FIGMA_SERVER)),
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
        held(SourceKind::Native, server_key(ATLASSIAN_SERVER)),
    ]);

    for url in [FIGMA_SERVER, STRIPE_SERVER, ATLASSIAN_SERVER] {
        assert_eq!(resolution.mcp.status(&server_key(url)), Status::Connected);
        assert_eq!(
            connected_through(&resolution, &server_key(url)).as_deref(),
            Some("Native")
        );
    }
    assert_eq!(resolution.mcp.resolved().len(), 3);
    assert_eq!(resolution.mcp.handles().count(), 3);
    assert!(resolution.api.is_empty());
}

/// Kept as a server by URL, a direct connection without a grant is still
/// dialed, as any server by URL is; one whose grant is dead needs signing
/// in again.
#[test]
fn a_kept_direct_connection_follows_the_server_by_url_grant_rules() {
    let resolution = run_on(vec![
        without_a_grant(held(SourceKind::Native, server_key(STRIPE_SERVER))),
        unauthorized(held(SourceKind::Native, server_key(FIGMA_SERVER))),
    ]);

    assert_eq!(
        resolution.mcp.status(&server_key(STRIPE_SERVER)),
        Status::Connected
    );
    assert_eq!(
        resolution.mcp.status(&server_key(FIGMA_SERVER)),
        Status::NeedsReauth
    );
}

/// The kept direct connection does not stand in for the app: a new connect
/// of the app goes to the connector, and once made, both are listed.
#[test]
fn a_kept_direct_connection_leaves_the_app_to_the_connector() {
    assert_eq!(
        counted_source(
            &app("stripe"),
            ConnectV2Flag::On,
            &overlays(),
            &connector(),
            &NangoApps::default(),
            &ComposioApps::default(),
        ),
        Some(SourceKind::ConnectV2)
    );

    let resolution = run_on(vec![
        held(SourceKind::Native, server_key(STRIPE_SERVER)),
        held(SourceKind::ConnectV2, app_key("stripe")),
    ]);

    assert_eq!(
        connected_through(&resolution, &app_key("stripe")).as_deref(),
        Some("ConnectV2")
    );
    assert_eq!(
        connected_through(&resolution, &server_key(STRIPE_SERVER)).as_deref(),
        Some("Native")
    );
}

/// Flag off, the same row is the app (rule 5), never also a server.
#[test]
fn identify_under_reads_overlays_only_with_the_flag_off() {
    let row = held(SourceKind::Native, server_key(ATLASSIAN_SERVER));

    let mut off = identify_under(ConnectV2Flag::Off, &row, &overlays());
    off.sort();
    assert_eq!(off, [app_key("confluence"), app_key("jira")]);
    assert_eq!(
        identify_under(ConnectV2Flag::On, &row, &overlays()),
        [server_key(ATLASSIAN_SERVER)]
    );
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
        &ComposioApps::default(),
        vec![held(SourceKind::ConnectV2, app_key("linear"))],
    );

    assert_eq!(
        resolution.mcp.status(&app_key("linear")),
        Status::NotConnected
    );
}

#[test]
fn which_sources_each_flag_reads() {
    let rollout = |connect_v2: bool, nango: bool| {
        Rollout::from_read(Ok(RolloutFlags {
            connect_v2,
            nango,
            composio: false,
        }))
    };
    let (off, on, both) = (
        rollout(false, false),
        rollout(true, false),
        rollout(true, true),
    );
    for source in [SourceKind::Native, SourceKind::GithubLink] {
        assert!(reads(source, off));
        assert!(reads(source, on));
        assert!(reads(source, both));
    }
    assert!(reads(SourceKind::Pipedream, off));
    assert!(!reads(SourceKind::Pipedream, on));
    assert!(!reads(SourceKind::ConnectV2, off));
    assert!(reads(SourceKind::ConnectV2, on));
    assert!(!reads(SourceKind::Nango, off));
    assert!(!reads(SourceKind::Nango, on));
    assert!(!reads(SourceKind::Nango, rollout(false, true)));
    assert!(reads(SourceKind::Nango, both));
}

#[test]
fn nango_counts_for_apps_only() {
    assert!(can_count(SourceKind::Nango, Sought::App(&app("slack"))));
    assert!(!can_count(SourceKind::Nango, Sought::Servers));
}

#[test]
fn a_failed_flag_read_is_off() {
    let failed = Rollout::from_read(Err(rootcause::report!("down")));
    assert_eq!(failed.flag, ConnectV2Flag::Off);
    assert_eq!(failed.nango, NangoFlag::Off);

    let on = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: true,
        nango: true,
        composio: false,
    }));
    assert_eq!(on.flag, ConnectV2Flag::On);
    assert_eq!(on.nango, NangoFlag::On);
}

#[test]
fn nango_is_off_without_connect_v2() {
    let rollout = Rollout::from_read(Ok(RolloutFlags {
        connect_v2: false,
        nango: true,
        composio: false,
    }));
    assert_eq!(rollout.flag, ConnectV2Flag::Off);
    assert_eq!(rollout.nango, NangoFlag::Off);
}

#[test]
fn counted_source_table() {
    let overlays = overlays();
    let connector = connector();
    let nango = super::nango::nango();
    let composio = ComposioApps::default();
    let on = |slug: &str| {
        counted_source(
            &app(slug),
            ConnectV2Flag::On,
            &overlays,
            &connector,
            &nango,
            &composio,
        )
    };
    let off = |slug: &str| {
        counted_source(
            &app(slug),
            ConnectV2Flag::Off,
            &overlays,
            &connector,
            &nango,
            &composio,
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

// Rule 10: API access to a product of a connector provider (Google Drive,
// Google's `drive`) is the access to that provider.

fn with_google() -> ConnectorSupport {
    ConnectorSupport::new([(app("google"), Surfaces::new(true, true))])
}

fn drive_api(connections: Vec<SourceConnection<NoSession>>) -> Option<ApiHandle> {
    let resolution = resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &with_google(),
        &NangoApps::default(),
        &ComposioApps::default(),
        connections,
    );
    api_access(
        resolution.api,
        &app("google_drive"),
        ConnectV2Flag::On,
        Some(&app("google")),
    )
}

#[test]
fn rule10_drive_api_is_the_connectors_google() {
    let api = drive_api(vec![
        held(SourceKind::Pipedream, app_key("google_drive")),
        held(SourceKind::ConnectV2, app_key("google")),
    ]);

    assert_eq!(api.map(|handle| handle.app().clone()), Some(app("google")));
}

#[test]
fn rule10_pipedreams_google_drive_never_counts() {
    let api = drive_api(vec![held(SourceKind::Pipedream, app_key("google_drive"))]);

    assert!(api.is_none());
}

#[test]
fn rule10_a_disabled_google_gives_no_drive_api() {
    let api = drive_api(vec![disabled(held(
        SourceKind::ConnectV2,
        app_key("google"),
    ))]);

    assert!(api.is_none());
}

#[test]
fn rule10_without_a_provider_there_is_no_drive_api() {
    let resolution = resolve(
        &user(),
        ConnectV2Flag::On,
        &overlays(),
        &with_google(),
        &NangoApps::default(),
        &ComposioApps::default(),
        vec![held(SourceKind::ConnectV2, app_key("google"))],
    );

    assert!(
        api_access(
            resolution.api,
            &app("google_drive"),
            ConnectV2Flag::On,
            None
        )
        .is_none()
    );
}

#[test]
fn rule10_a_connect_to_drive_is_to_the_connectors_google() {
    let connected = connect_app(
        &app("google_drive"),
        ConnectV2Flag::On,
        false,
        Some(&app("google")),
    );

    assert_eq!(connected, app("google"));
}

#[test]
fn rule10_an_app_the_connector_serves_is_connected_as_itself() {
    // Served as its own provider, or a product of none.
    assert_eq!(
        connect_app(&app("linear"), ConnectV2Flag::On, true, None),
        app("linear")
    );
    assert_eq!(
        connect_app(&app("asana"), ConnectV2Flag::On, false, None),
        app("asana")
    );
}
