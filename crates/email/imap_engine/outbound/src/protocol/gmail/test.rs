use super::*;
#[test]
fn custom_labels_use_modified_utf7_and_preserve_system_labels() {
    let labels =
        std::collections::BTreeSet::from(["Envoyés".into(), "A&B".into(), "\\Inbox".into()]);
    assert_eq!(
        wire_labels(&labels).unwrap(),
        r#""A&-B" "Envoy&AOk-s" "\\Inbox""#
    );
}

#[test]
fn the_localized_starred_folder_follows_the_starred_label() {
    let folder = |id: &str, role| Folder {
        sync_enabled: true,
        id: FolderId::from(id),
        parent_id: None,
        name: id.into(),
        role,
        has_children: false,
        total_items: None,
    };
    let catalog = [
        (
            folder("all", FolderRole::Archive),
            "[Google Mail]/Alle Nachrichten".to_owned(),
        ),
        (
            folder("starred", FolderRole::Other),
            "[Google Mail]/Markiert".to_owned(),
        ),
        (folder("work", FolderRole::Other), "Work".to_owned()),
    ];
    let plan = Plan::new(
        &catalog,
        "[Google Mail]/Alle Nachrichten".into(),
        Some("[Google Mail]/Markiert"),
    );
    assert_eq!(plan.label("starred").as_deref(), Some("\\Starred"));
    assert_eq!(plan.label("work").as_deref(), Some("Work"));
}
