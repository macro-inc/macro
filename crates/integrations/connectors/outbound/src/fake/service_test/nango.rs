//! The services with Nango configured: it counts only for users on
//! `connect-v2` and `nango`, never for Slack (the connector, above it,
//! serves it) and over Composio for Microsoft Teams; with either flag off
//! its rows are never read.

use super::*;

fn opened(step: ConnectStep) -> String {
    match step {
        ConnectStep::OpenUrl(url) => url.query().unwrap_or_default().to_owned(),
        ConnectStep::EmbeddedDialog { .. } | ConnectStep::NangoConnect { .. } => {
            panic!("fake sources open URLs")
        }
    }
}

#[tokio::test]
async fn flag_on_connecting_microsoft_teams_goes_through_nango() {
    let world = World::new().nango_flagged(&user());

    let step = world
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();

    assert_eq!(opened(step), "source=Nango&key=microsoft_teams");
}

/// Nango has an integration for Slack, which the connector serves: the
/// connector is above Nango, so its Slack stays connected, connecting goes
/// there, and a Nango Slack row is a duplicate that never counts.
#[tokio::test]
async fn the_connector_keeps_slack_over_nango() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("slack")))
        .nango_flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("slack")),
        Some(Status::Connected)
    );

    let step = world
        .connectors()
        .start_connect(&user(), &app_key("slack"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(step), "source=ConnectV2&key=slack");

    let duplicate = World::new()
        .holding(row(SourceKind::Nango, app_key("slack")))
        .nango_flagged(&user());
    let listing = duplicate.connectors().list(&user()).await.unwrap();
    assert_ne!(
        status_in(&listing, &app_key("slack")),
        Some(Status::Connected)
    );
}

#[tokio::test]
async fn removing_everything_removes_nango_rows() {
    let agent = MacroUserIdStr::parse_from_str("macro|teammate@agents.macro.invalid").unwrap();
    let world = World::new()
        .holding(FakeRow::new(
            agent.clone(),
            SourceKind::Nango,
            app_key("microsoft_teams"),
            true,
        ))
        .holding(FakeRow::new(
            agent.clone(),
            SourceKind::Pipedream,
            app_key("notion"),
            true,
        ));
    let account = AgentAccount::new(agent).unwrap();

    let closed = world.connectors().remove_all(&account).await;

    assert!(closed.failure.is_none());
    assert!(closed.removed.contains(&app_key("microsoft_teams")));
    assert!(world.rows().is_empty());
}

#[tokio::test]
async fn flag_off_never_reads_nango_and_leaves_its_rows() {
    let world = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .source_down(SourceKind::Nango);

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("notion")),
        Some(Status::Connected)
    );
    assert_eq!(status_in(&listing, &app_key("microsoft_teams")), None);

    world
        .connectors()
        .remove(&user(), &app_key("notion"))
        .await
        .unwrap();
    let nango: Vec<_> = world
        .rows()
        .into_iter()
        .filter(|row| row.source == SourceKind::Nango)
        .collect();
    assert_eq!(nango.len(), 1);
}

#[tokio::test]
async fn flag_on_nango_counts_with_its_api() {
    let world = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .nango_flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("microsoft_teams"))
        .await
        .unwrap();

    assert!(api.is_some());
}

/// With `connect-v2` on and `nango` off, Nango is never read: Slack is the
/// connector's, and Microsoft Teams, which only Nango serves, isn't offered.
#[tokio::test]
async fn nango_off_never_reads_nango_and_leaves_its_rows() {
    let world = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .holding(row(SourceKind::Nango, app_key("slack")))
        .holding(row(SourceKind::ConnectV2, app_key("slack")))
        .source_down(SourceKind::Nango)
        .flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("slack")),
        Some(Status::Connected)
    );
    assert_eq!(status_in(&listing, &app_key("microsoft_teams")), None);

    let nango: Vec<_> = world
        .rows()
        .into_iter()
        .filter(|row| row.source == SourceKind::Nango)
        .collect();
    assert_eq!(nango.len(), 2);
}

#[tokio::test]
async fn nango_off_connects_slack_through_the_connector_and_refuses_teams() {
    let world = World::new().flagged(&user());

    let slack = world
        .connectors()
        .start_connect(&user(), &app_key("slack"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(slack), "source=ConnectV2&key=slack");

    let teams = world
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await;
    assert!(teams.is_err());
}

/// Tool calls and imports reach an app through its API handle: with `nango`
/// off a Nango connection gives none, and the connector's Slack is used.
#[tokio::test]
async fn nango_off_api_access_skips_nango() {
    let world = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .flagged(&user());

    let teams = world
        .connectors()
        .connection(&user(), &app("microsoft_teams"))
        .await
        .unwrap();
    assert!(teams.is_none());

    // A background import finds its users through the holders.
    let holders = world
        .connectors()
        .holders(&app("microsoft_teams"))
        .await
        .unwrap();
    assert!(holders.is_empty());
}

/// MCP tools for chat and agents: a Nango connection gives no tools with
/// `nango` off, and gives them with it on.
#[tokio::test]
async fn nango_flag_decides_whether_its_mcp_connection_counts() {
    let off = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .flagged(&user());
    let on = World::new()
        .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
        .nango_flagged(&user());

    let names = |world: World| async move {
        world
            .connectors()
            .connections(&user())
            .await
            .unwrap()
            .handles()
            .map(|handle| handle.key().clone())
            .collect::<Vec<_>>()
    };

    assert!(!names(off).await.contains(&app_key("microsoft_teams")));
    assert!(names(on).await.contains(&app_key("microsoft_teams")));
}
