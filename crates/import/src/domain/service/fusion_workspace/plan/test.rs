use import_fusion::domain::{NodeId, StorageObject};

use super::*;

fn hub(id: &str, name: &str) -> Folder {
    Folder {
        id: NodeId::Hub(id.into()),
        parent: None,
        name: name.into(),
    }
}

fn project(id: &str, hub: &str, name: &str) -> Folder {
    Folder {
        id: NodeId::Project(id.into()),
        parent: Some(NodeId::Hub(hub.into())),
        name: name.into(),
    }
}

fn folder(id: &str, parent: NodeId, name: &str) -> Folder {
    Folder {
        id: NodeId::Folder(id.into()),
        parent: Some(parent),
        name: name.into(),
    }
}

fn file(item: &str, folder: &str, name: &str, file_type: Option<&str>) -> FusionFile {
    FusionFile {
        item_id: item.into(),
        folder: NodeId::Folder(folder.into()),
        version_id: format!("{item}?version=1"),
        version_number: Some(1),
        name: name.into(),
        file_type: file_type.map(Into::into),
        size: Some(1_024),
        storage: Some(StorageObject {
            bucket: "wip.dm.prod".into(),
            object: format!("{item}.bin"),
        }),
    }
}

/// A hub with one project, whose top folder holds a design, a drawing with
/// no stored file, an unsupported file and a subfolder with a STEP file,
/// plus an empty folder.
fn inventory() -> Inventory {
    Inventory {
        folders: vec![
            hub("a.hub", "Synthetic hub"),
            project("a.project", "a.hub", "Bracket project"),
            folder(
                "urn:top",
                NodeId::Project("a.project".into()),
                "Project Files",
            ),
            folder("urn:sub", NodeId::Folder("urn:top".into()), "Exports"),
            folder("urn:empty", NodeId::Folder("urn:top".into()), "Empty"),
        ],
        files: vec![
            file("urn:design", "urn:top", "Bracket", Some("f3d")),
            FusionFile {
                storage: None,
                ..file("urn:drawing", "urn:top", "Bracket drawing", Some("f2d"))
            },
            file("urn:odd", "urn:top", "notes.xyz", Some("xyz")),
            file("urn:step", "urn:sub", "Bracket.step", Some("step")),
        ],
        warnings: Vec::new(),
    }
}

fn metas(rows: &[PlanRow]) -> Vec<(String, FusionMeta)> {
    rows.iter()
        .map(|row| {
            (
                row.foreign_id.clone(),
                serde_json::from_value(row.metadata.clone()).unwrap(),
            )
        })
        .collect()
}

fn find<'a>(metas: &'a [(String, FusionMeta)], key: &str) -> &'a FusionMeta {
    &metas.iter().find(|(found, _)| found == key).unwrap().1
}

#[test]
fn a_file_is_copied_as_the_macro_file_type_its_extension_names() {
    assert_eq!(
        file_verdict(&file("i", "f", "Bracket", Some("f3d"))),
        Ok(FileType::F3d)
    );
    assert_eq!(
        file_verdict(&file("i", "f", "a.STEP", Some("STEP"))),
        Ok(FileType::Step)
    );
    assert_eq!(
        file_verdict(&file("i", "f", "a.pdf", Some("pdf"))),
        Ok(FileType::Pdf)
    );
}

#[test]
fn a_file_macro_cannot_hold_is_left_in_fusion_with_its_reason() {
    assert_eq!(
        file_verdict(&FusionFile {
            storage: None,
            ..file("i", "f", "drawing", Some("f2d"))
        }),
        Err(Skipped::NoStorage)
    );
    for file_type in [None, Some("xyz"), Some("md"), Some("")] {
        assert_eq!(
            file_verdict(&file("i", "f", "a", file_type)),
            Err(Skipped::Unsupported),
            "{file_type:?}"
        );
    }
    assert_eq!(
        file_verdict(&FusionFile {
            size: Some(MAX_DOWNLOAD_BYTES + 1),
            ..file("i", "f", "big", Some("f3d"))
        }),
        Err(Skipped::TooLarge)
    );
    // Exactly the cap still downloads; no size is checked while downloading.
    for size in [Some(MAX_DOWNLOAD_BYTES), None] {
        assert_eq!(
            file_verdict(&FusionFile {
                size,
                ..file("i", "f", "a", Some("f3d"))
            }),
            Ok(FileType::F3d)
        );
    }
}

#[test]
fn a_document_name_drops_only_its_own_extension() {
    assert_eq!(document_name("Bracket", FileType::F3d), "Bracket");
    assert_eq!(document_name("Bracket.step", FileType::Step), "Bracket");
    assert_eq!(document_name("Bracket.STEP ", FileType::Step), "Bracket");
    assert_eq!(document_name("v1.2 bracket", FileType::F3d), "v1.2 bracket");
    assert_eq!(document_name("part.igs", FileType::Step), "part.igs");
    assert_eq!(document_name(".step", FileType::Step), ".step");
    assert_eq!(document_name("  ", FileType::Step), "Untitled.step");
}

#[test]
fn the_plan_mirrors_the_tree_with_folders_before_what_sits_in_them() {
    let rows = rows(&inventory(), NotionSharing::Personal, false).unwrap();
    let keys: Vec<(ImportKind, &str, Option<&str>)> = rows
        .iter()
        .map(|row| {
            (
                row.kind,
                row.foreign_id.as_str(),
                row.parent_foreign_id.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        [
            (ImportKind::FusionFolder, "hub:a.hub", None),
            (
                ImportKind::FusionFolder,
                "project:a.project",
                Some("hub:a.hub")
            ),
            (
                ImportKind::FusionFolder,
                "urn:top",
                Some("project:a.project")
            ),
            (ImportKind::FusionFolder, "urn:sub", Some("urn:top")),
            (ImportKind::FusionFolder, "urn:empty", Some("urn:top")),
            (ImportKind::FusionFile, "urn:design", Some("urn:top")),
            (ImportKind::FusionFile, "urn:drawing", Some("urn:top")),
            (ImportKind::FusionFile, "urn:odd", Some("urn:top")),
            (ImportKind::FusionFile, "urn:step", Some("urn:sub")),
        ]
    );
    let metas = metas(&rows);
    assert_eq!(find(&metas, "hub:a.hub").depth, 0);
    assert_eq!(find(&metas, "urn:sub").depth, 3);
    assert_eq!(find(&metas, "urn:step").depth, 4);
    assert_eq!(
        find(&metas, "urn:sub").plan.path,
        ["Synthetic hub", "Bracket project", "Project Files"]
    );
    assert_eq!(
        find(&metas, "urn:step").plan.path,
        [
            "Synthetic hub",
            "Bracket project",
            "Project Files",
            "Exports"
        ]
    );
    assert_eq!(find(&metas, "urn:step").parent.as_deref(), Some("urn:sub"));
    assert_eq!(find(&metas, "urn:step").title, "Bracket.step");
}

#[test]
fn files_macro_can_open_are_copied_and_the_rest_are_left_out_with_a_reason() {
    let metas = metas(&rows(&inventory(), NotionSharing::Personal, false).unwrap());
    let decision = |key: &str| {
        let plan = &find(&metas, key).plan;
        (plan.decision, plan.reason.clone())
    };
    assert_eq!(decision("urn:design"), (Some(NotionDecision::Copy), None));
    assert_eq!(decision("urn:step"), (Some(NotionDecision::Copy), None));
    assert_eq!(
        decision("urn:drawing"),
        (
            Some(NotionDecision::Skip),
            Some(Skipped::NoStorage.reason().to_owned())
        )
    );
    assert_eq!(
        decision("urn:odd"),
        (
            Some(NotionDecision::Skip),
            Some(Skipped::Unsupported.reason().to_owned())
        )
    );
    // Every folder above a copied file is copied; one holding none is not.
    for key in ["hub:a.hub", "project:a.project", "urn:top", "urn:sub"] {
        assert_eq!(decision(key).0, Some(NotionDecision::Copy), "{key}");
    }
    assert_eq!(decision("urn:empty").0, Some(NotionDecision::Skip));
}

#[test]
fn a_tree_with_nothing_to_copy_plans_every_folder_left_out() {
    let mut tree = inventory();
    tree.files.retain(|file| file.item_id == "urn:odd");
    let metas = metas(&rows(&tree, NotionSharing::Team, true).unwrap());
    assert!(
        metas
            .iter()
            .all(|(_, meta)| meta.plan.decision == Some(NotionDecision::Skip))
    );
}

#[test]
fn the_whole_plan_takes_one_sharing() {
    for (sharing, team, shared) in [
        (NotionSharing::Team, true, true),
        (NotionSharing::Ai, true, true),
        (NotionSharing::Personal, true, false),
        (NotionSharing::Team, false, false),
    ] {
        let metas = metas(&rows(&inventory(), sharing, team).unwrap());
        assert!(
            metas
                .iter()
                .all(|(_, meta)| meta.plan.shared == shared && !meta.plan.shareable),
            "{sharing:?} {team}"
        );
    }
}

#[test]
fn a_node_read_twice_or_out_of_its_tree_is_planned_once_at_the_top() {
    let mut tree = inventory();
    tree.folders.push(hub("a.hub", "Synthetic hub again"));
    tree.folders.push(folder(
        "urn:orphan",
        NodeId::Folder("urn:unread".into()),
        "Orphan",
    ));
    tree.files
        .push(file("urn:design", "urn:sub", "Bracket again", Some("f3d")));
    tree.files
        .push(file("urn:lost", "urn:unread", "Lost", Some("f3d")));
    let rows = rows(&tree, NotionSharing::Personal, false).unwrap();
    let count = |key: &str| rows.iter().filter(|row| row.foreign_id == key).count();
    assert_eq!(count("hub:a.hub"), 1);
    assert_eq!(count("urn:design"), 1);
    // A file in a folder that was not read is not planned.
    assert_eq!(count("urn:lost"), 0);
    let orphan = rows
        .iter()
        .find(|row| row.foreign_id == "urn:orphan")
        .unwrap();
    assert_eq!(orphan.parent_foreign_id, None);
    let metas = metas(&rows);
    assert_eq!(find(&metas, "urn:orphan").depth, 0);
    assert_eq!(find(&metas, "urn:design").title, "Bracket");
}

#[test]
fn hubs_and_projects_with_the_same_id_are_separate_folders() {
    let tree = Inventory {
        folders: vec![hub("b.1", "Hub"), project("b.1", "b.1", "Project")],
        ..Inventory::default()
    };
    let rows = rows(&tree, NotionSharing::Personal, false).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].parent_foreign_id.as_deref(), Some("hub:b.1"));
}

fn copy(key: &str, status: ImportStatus) -> ImportEntity {
    let now = chrono::Utc::now();
    ImportEntity {
        id: uuid::Uuid::now_v7(),
        user_id: "macro|teammate@example.com".into(),
        team_id: Some(uuid::Uuid::now_v7()),
        source: crate::domain::models::ImportSource::Fusion,
        kind: ImportKind::FusionFile,
        foreign_id: key.into(),
        parent_id: None,
        review_id: None,
        status,
        initiator: crate::domain::models::Initiator::Chat,
        metadata: serde_json::json!({}),
        entity_id: Some(uuid::Uuid::now_v7().to_string()),
        entity_type: Some("document".into()),
        last_error: None,
        waiting_on: None,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn a_shared_plan_links_what_a_teammate_already_imported() {
    let copies = [
        copy("urn:design", ImportStatus::Imported),
        copy("urn:step", ImportStatus::Importing),
        copy("urn:odd", ImportStatus::Imported),
    ];
    let mut shared = rows(&inventory(), NotionSharing::Team, true).unwrap();
    link_existing(&mut shared, &copies).unwrap();
    let linked_metas = metas(&shared);
    let linked = find(&linked_metas, "urn:design")
        .plan
        .already_imported
        .clone()
        .unwrap();
    assert_eq!(linked.by, "macro|teammate@example.com");
    assert_eq!(linked.entity_type, "document");
    // Still being written: the write waits on it instead.
    assert!(
        find(&linked_metas, "urn:step")
            .plan
            .already_imported
            .is_none()
    );
    // Left out of this plan: nothing to link.
    assert!(
        find(&linked_metas, "urn:odd")
            .plan
            .already_imported
            .is_none()
    );

    let mut personal = rows(&inventory(), NotionSharing::Personal, true).unwrap();
    link_existing(&mut personal, &copies).unwrap();
    assert!(
        metas(&personal)
            .iter()
            .all(|(_, meta)| meta.plan.already_imported.is_none())
    );
}

#[test]
fn a_write_takes_folders_shallowest_first_then_files() {
    let mut metas: Vec<FusionMeta> =
        metas(&rows(&inventory(), NotionSharing::Personal, false).unwrap())
            .into_iter()
            .map(|(_, meta)| meta)
            .rev()
            .collect();
    metas.sort_by_key(write_order);
    let order: Vec<(bool, u32)> = metas.iter().map(write_order).collect();
    assert_eq!(
        order,
        [
            (false, 0),
            (false, 1),
            (false, 2),
            (false, 3),
            (false, 3),
            (true, 3),
            (true, 3),
            (true, 3),
            (true, 4),
        ]
    );
}
