use super::*;
use crate::fake::{FakeMacroConnectEnabledFlag, FakeOverlays};
use connectors_core::catalog::Overlays;
use connectors_core::models::ServerUrl;
use macro_user_id::cowlike::CowLike as _;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

/// `notion` is overlaid; the snapshot holds Notion too, Gmail, Zoom and
/// Slack under its alias.
fn offline() -> OfflineAppDirectory<FakeOverlays, FakeMacroConnectEnabledFlag> {
    let overlays = FakeOverlays(Overlays::new([(
        app("notion"),
        ServerUrl::parse("https://mcp.notion.com/mcp").unwrap(),
    )]));
    let shipped = ShippedMetadata::parse(
        r#"{"notion": {"name": "Notion", "description": "Docs.", "icon_url": null, "categories": ["Productivity"]}}"#,
    )
    .unwrap();
    let native = Arc::new(NativeAppDirectory::new(
        overlays,
        FakeMacroConnectEnabledFlag(Default::default()),
        None,
        Arc::new(shipped),
    ));
    let snapshot = ShippedMetadata::parse(
        r#"{
            "zoom": {"name": "Zoom", "description": "Video meetings.", "icon_url": "https://zoom.example/icon.png", "categories": ["Communication"]},
            "gmail": {"name": "Gmail", "description": "Email.", "icon_url": null, "categories": ["Communication"]},
            "notion": {"name": "Notion (hosted)", "description": null, "icon_url": null, "categories": []},
            "slack_v2": {"name": "Slack", "description": "Team chat.", "icon_url": null, "categories": ["Communication"]}
        }"#,
    )
    .unwrap();

    OfflineAppDirectory::new(native, &snapshot)
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[test]
fn the_stored_snapshot_parses_and_names_no_native_only_app() {
    let snapshot = ShippedMetadata::pipedream_snapshot().unwrap();

    assert!(snapshot.apps().count() > 1000);
    assert!(snapshot.get(&app("gmail")).is_some());
    // The app the hosted directory hid is not in it either.
    assert!(snapshot.get(&app("linkedin")).is_none());
}

#[tokio::test]
async fn connectable_apps_come_first_then_the_snapshot_greyed_out() {
    let page = offline().search(&user(), None, None, 20).await.unwrap();

    assert_eq!(
        ids(&page),
        vec!["github", "notion", "gmail", "slack", "zoom"]
    );
    let availability: Vec<_> = page.apps.iter().map(|app| app.availability).collect();
    assert_eq!(
        availability,
        vec![
            Availability::Available,
            Availability::Available,
            Availability::TemporarilyUnavailable,
            Availability::TemporarilyUnavailable,
            Availability::TemporarilyUnavailable,
        ]
    );
    // Native wins for an app both list.
    assert_eq!(page.apps[1].name, "Notion");
    let zoom = &page.apps[4];
    assert_eq!(
        zoom.icon_url.as_deref(),
        Some("https://zoom.example/icon.png")
    );
    assert_eq!(zoom.categories, vec!["Communication".to_owned()]);
}

#[tokio::test]
async fn search_and_paging_cover_both_parts() {
    let offline = offline();

    let found = offline.search(&user(), Some("zo"), None, 20).await.unwrap();
    let first = offline.search(&user(), None, None, 2).await.unwrap();
    let second = offline
        .search(&user(), None, first.next_cursor.as_deref(), 2)
        .await
        .unwrap();

    assert_eq!(ids(&found), vec!["zoom"]);
    assert_eq!(ids(&first), vec!["github", "notion"]);
    assert_eq!(ids(&second), vec!["gmail", "slack"]);
}

#[tokio::test]
async fn lookups_and_the_unavailable_set_go_by_the_same_rule() {
    let offline = offline();

    let notion = offline
        .retrieve(&user(), &app("notion"))
        .await
        .unwrap()
        .unwrap();
    let gmail = offline
        .retrieve(&user(), &app("gmail"))
        .await
        .unwrap()
        .unwrap();
    let missing = offline.retrieve(&user(), &app("figma")).await.unwrap();
    let unavailable = offline.unavailable(&user()).await.unwrap();

    assert!(notion.availability.is_available());
    assert_eq!(gmail.availability, Availability::TemporarilyUnavailable);
    assert_eq!(missing, None);
    assert_eq!(
        unavailable.into_iter().collect::<Vec<_>>(),
        vec![app("gmail"), app("slack"), app("zoom")]
    );
    assert!(
        offline
            .tools(&user(), &app("gmail"))
            .await
            .unwrap()
            .is_empty()
    );
}
