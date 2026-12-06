use connect_registry::{Connector as Served, all_apps};

#[test]
fn every_api_connector_in_the_registry_has_a_server() {
    let ids: Vec<_> = all_apps()
        .unwrap()
        .iter()
        .filter(|app| app.connector == Served::Api)
        .map(|app| app.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "autodesk",
            "google_drive",
            "google_forms",
            "google_meet",
            "google_tasks",
            "highlevel",
            "slack",
            "youtube"
        ]
    );
    for id in ids {
        let server = super::Connector::of(id).unwrap_or_else(|| panic!("{id} has no server"));
        assert!(!server.tools().is_empty(), "{id} serves no tools");
    }
}
