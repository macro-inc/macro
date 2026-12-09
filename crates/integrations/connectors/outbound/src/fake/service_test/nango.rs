//! The services with Nango configured: it counts only for users on
//! `connect-v2`, over the connector for Slack and alone for Microsoft Teams;
//! with the flag off its rows are never read.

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
    let world = World::new().flagged(&user());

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

#[tokio::test]
async fn slack_held_through_the_connector_is_not_connected_while_nango_is_over_it() {
    let world = World::new()
        .holding(row(SourceKind::ConnectV2, app_key("slack")))
        .flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("slack")),
        Some(Status::NotConnected)
    );

    let step = world
        .connectors()
        .start_connect(&user(), &app_key("slack"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(step), "source=Nango&key=slack");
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
        .flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("microsoft_teams"))
        .await
        .unwrap();

    assert!(api.is_some());
}
