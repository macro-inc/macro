//! The services with Composio configured: it counts only for users on
//! `connect-v2` and `composio`, and only for an app no source above it
//! serves for that user (Notion, Asana; never Slack, which the connector
//! serves; Microsoft Teams unless the user is on `nango` too); with either
//! flag off its rows are never read.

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
async fn flag_on_connecting_asana_and_notion_goes_through_composio() {
    let world = World::new().composio_flagged(&user());

    for slug in ["asana", "notion"] {
        let step = world
            .connectors()
            .start_connect(&user(), &app_key(slug), ConnectingFor::Themselves)
            .await
            .unwrap();
        assert_eq!(opened(step), format!("source=Composio&key={slug}"));
    }
}

/// Composio has an auth config for Slack, which Nango and the connector
/// serve: the connector, highest, counts for a user on any flags.
/// Composio's (and Nango's) duplicate never does.
#[tokio::test]
async fn the_sources_above_composio_keep_slack() {
    let both = World::new().all_flagged(&user());
    let composio_only = World::new().composio_flagged(&user());

    let step = both
        .connectors()
        .start_connect(&user(), &app_key("slack"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(step), "source=ConnectV2&key=slack");

    let step = composio_only
        .connectors()
        .start_connect(&user(), &app_key("slack"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(step), "source=ConnectV2&key=slack");
}

#[tokio::test]
async fn flag_on_composio_counts_with_its_api() {
    let world = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .composio_flagged(&user());

    let api = world
        .connectors()
        .connection(&user(), &app("asana"))
        .await
        .unwrap();

    assert!(api.is_some());
}

#[tokio::test]
async fn a_dead_composio_grant_lists_as_needing_reauth() {
    let mut dead = row(SourceKind::Composio, app_key("asana"));
    dead.grant = GrantState::Dead;
    let world = World::new().holding(dead).composio_flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();

    assert_eq!(
        status_in(&listing, &app_key("asana")),
        Some(Status::NeedsReauth)
    );
}

/// With `connect-v2` on and `composio` off, Composio is never read: Notion
/// is the connector's (here unserved, so not connected), and Asana isn't
/// offered.
#[tokio::test]
async fn composio_off_never_reads_composio_and_leaves_its_rows() {
    let world = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .holding(row(SourceKind::Composio, app_key("notion")))
        .source_down(SourceKind::Composio)
        .flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(status_in(&listing, &app_key("asana")), None);

    let asana = world
        .connectors()
        .start_connect(&user(), &app_key("asana"), ConnectingFor::Themselves)
        .await;
    assert!(asana.is_err());

    let api = world
        .connectors()
        .connection(&user(), &app("asana"))
        .await
        .unwrap();
    assert!(api.is_none());

    let composio: Vec<_> = world
        .rows()
        .into_iter()
        .filter(|row| row.source == SourceKind::Composio)
        .collect();
    assert_eq!(composio.len(), 2);
}

#[tokio::test]
async fn flag_off_never_reads_composio() {
    let world = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .holding(row(SourceKind::Pipedream, app_key("notion")))
        .source_down(SourceKind::Composio);

    let listing = world.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("notion")),
        Some(Status::Connected)
    );
}

#[tokio::test]
async fn removing_everything_removes_composio_rows() {
    let agent = MacroUserIdStr::parse_from_str("macro|teammate@agents.macro.invalid").unwrap();
    let world = World::new().holding(FakeRow::new(
        agent.clone(),
        SourceKind::Composio,
        app_key("asana"),
        true,
    ));
    let account = AgentAccount::new(agent).unwrap();

    let closed = world.connectors().remove_all(&account).await;

    assert!(closed.failure.is_none());
    assert!(closed.removed.contains(&app_key("asana")));
    assert!(world.rows().is_empty());
}

/// MCP tools for chat and agents: a Composio connection gives no tools with
/// `composio` off, and gives them with it on.
#[tokio::test]
async fn composio_flag_decides_whether_its_mcp_connection_counts() {
    let off = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .flagged(&user());
    let on = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .composio_flagged(&user());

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

    assert!(!names(off).await.contains(&app_key("asana")));
    assert!(names(on).await.contains(&app_key("asana")));
}

/// The two hosted flags are separate: `nango` on and `composio` off lets
/// Nango act and not Composio; `nango` off and `composio` on the reverse.
#[tokio::test]
async fn nango_and_composio_each_follow_their_own_flag() {
    let rows = |world: World| {
        world
            .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
            .holding(row(SourceKind::Composio, app_key("asana")))
    };
    let nango_only = rows(World::new()).nango_flagged(&user());
    let composio_only = rows(World::new()).composio_flagged(&user());

    let listing = nango_only.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("microsoft_teams")),
        Some(Status::Connected)
    );
    assert_eq!(status_in(&listing, &app_key("asana")), None);
    let asana = nango_only
        .connectors()
        .start_connect(&user(), &app_key("asana"), ConnectingFor::Themselves)
        .await;
    assert!(asana.is_err(), "Composio does not act with its flag off");
    let teams = nango_only
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();
    assert_eq!(opened(teams), "source=Nango&key=microsoft_teams");

    let listing = composio_only.connectors().list(&user()).await.unwrap();
    assert_eq!(
        status_in(&listing, &app_key("asana")),
        Some(Status::Connected)
    );
    assert_eq!(status_in(&listing, &app_key("microsoft_teams")), None);
    let teams = composio_only
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();
    assert_eq!(
        opened(teams),
        "source=Composio&key=microsoft_teams",
        "Nango does not act with its flag off; Composio serves Teams too"
    );
    let asana = composio_only
        .connectors()
        .start_connect(&user(), &app_key("asana"), ConnectingFor::Themselves)
        .await
        .unwrap();
    assert_eq!(opened(asana), "source=Composio&key=asana");
}

/// Microsoft Teams is served by Nango and Composio, not the connector. A
/// user on `composio` alone connects it through Composio; a user on both
/// through Nango. Holding both rows with both flags, only Nango's counts.
#[tokio::test]
async fn an_app_nango_and_composio_serve_goes_to_the_users_highest_flagged_source() {
    let composio_only = World::new().composio_flagged(&user());
    let both = World::new().all_flagged(&user());

    let step = composio_only
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();
    assert_eq!(opened(step), "source=Composio&key=microsoft_teams");

    let step = both
        .connectors()
        .start_connect(
            &user(),
            &app_key("microsoft_teams"),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();
    assert_eq!(opened(step), "source=Nango&key=microsoft_teams");

    // Composio's row is dead and Nango's works: whichever counts shows.
    let holding_both = |world: World| {
        let mut dead = row(SourceKind::Composio, app_key("microsoft_teams"));
        dead.grant = GrantState::Dead;
        world
            .holding(row(SourceKind::Nango, app_key("microsoft_teams")))
            .holding(dead)
    };
    let listing = holding_both(World::new())
        .all_flagged(&user())
        .connectors()
        .list(&user())
        .await
        .unwrap();
    assert_eq!(
        status_in(&listing, &app_key("microsoft_teams")),
        Some(Status::Connected),
        "with both flags, Nango's row counts"
    );
    let listing = holding_both(World::new())
        .composio_flagged(&user())
        .connectors()
        .list(&user())
        .await
        .unwrap();
    assert_eq!(
        status_in(&listing, &app_key("microsoft_teams")),
        Some(Status::NeedsReauth),
        "on composio alone, Composio's row counts"
    );
}

#[tokio::test]
async fn composio_is_named_as_who_serves_its_apps() {
    let world = World::new()
        .holding(row(SourceKind::Composio, app_key("asana")))
        .composio_flagged(&user());

    let listing = world.connectors().list(&user()).await.unwrap();
    let served = world
        .connectors()
        .providers(&user(), &[app("notion"), app("slack")])
        .await
        .unwrap();

    assert_eq!(
        provider_in(&listing, &app_key("asana")),
        Some(Provider::Composio)
    );
    assert_eq!(served.get(&app("notion")), Some(&Provider::Composio));
    // The connector stays above Composio for Slack.
    assert_eq!(served.get(&app("slack")), Some(&Provider::Macro));
}
