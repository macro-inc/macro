//! The pure decisions over APS answers.

use super::*;

fn aps() -> ApiBase {
    ApiBase::from_override(None).unwrap()
}

fn resource(value: serde_json::Value) -> Resource {
    serde_json::from_value(value).unwrap()
}

fn document(value: serde_json::Value) -> Document {
    serde_json::from_value(value).unwrap()
}

fn attributes(value: serde_json::Value) -> Attributes {
    serde_json::from_value(value).unwrap()
}

fn storage(object: &str) -> StorageObject {
    StorageObject {
        bucket: "wip.dm.prod".into(),
        object: object.into(),
    }
}

#[test]
fn the_file_type_is_its_file_type_lowercased_first() {
    let version = attributes(serde_json::json!({ "fileType": ".STEP" }));

    assert_eq!(
        file_type(&version, Some(&storage("a.stp")), "a.igs"),
        Some("step".into())
    );
}

#[test]
fn without_a_file_type_the_stored_objects_extension_is_used() {
    let version = attributes(serde_json::json!({ "fileType": "" }));

    assert_eq!(
        file_type(&version, Some(&storage("dir/sub/plate.STL")), "plate.igs"),
        Some("stl".into())
    );
}

#[test]
fn a_fusion_design_without_one_is_an_f3d() {
    let version = attributes(serde_json::json!({
        "extension": { "type": "versions:autodesk.fusion360:Design" }
    }));

    assert_eq!(
        file_type(&version, Some(&storage("1b2c-object")), "Gearbox.step"),
        Some("f3d".into())
    );
}

#[test]
fn otherwise_the_names_extension_is_used_or_none() {
    let version = attributes(serde_json::json!({
        "extension": { "type": "versions:autodesk.fusion360:Drawing" }
    }));

    assert_eq!(file_type(&version, None, "Drawing.F2D"), Some("f2d".into()));
    assert_eq!(file_type(&version, Some(&storage("key")), "Notes"), None);
    assert_eq!(file_type(&version, None, ".hidden"), None);
}

fn item(tip: &str) -> Resource {
    resource(serde_json::json!({
        "type": "items",
        "id": "urn:adsk.wipprod:dm.lineage:Item",
        "attributes": { "displayName": "item name" },
        "relationships": { "tip": { "data": { "type": "versions", "id": tip } } },
    }))
}

fn version(id: &str, attributes: serde_json::Value, storage: Option<&str>) -> Resource {
    let mut relationships = serde_json::json!({});
    if let Some(storage) = storage {
        relationships["storage"] =
            serde_json::json!({ "data": { "type": "objects", "id": storage } });
    }
    resource(serde_json::json!({
        "type": "versions",
        "id": id,
        "attributes": attributes,
        "relationships": relationships,
    }))
}

#[test]
fn an_items_file_is_its_tip_version_from_included() {
    let included = [
        version(
            "urn:adsk.wipprod:fs.file:vf.Item?version=1",
            serde_json::json!({ "displayName": "Old.step", "versionNumber": 1 }),
            None,
        ),
        version(
            "urn:adsk.wipprod:fs.file:vf.Item?version=2",
            serde_json::json!({
                "name": "Bracket.step",
                "versionNumber": 2,
                "storageSize": 2048,
            }),
            Some("urn:adsk.objects:os.object:wip.dm.prod/dir/bracket.step"),
        ),
    ];
    let mut warnings = Vec::new();

    let file = latest_file(
        &item("urn:adsk.wipprod:fs.file:vf.Item?version=2"),
        &included,
        &NodeId::Folder("urn:adsk.wipprod:fs.folder:co.F".into()),
        &mut warnings,
    );

    assert_eq!(
        file,
        Some(FusionFile {
            item_id: "urn:adsk.wipprod:dm.lineage:Item".into(),
            folder: NodeId::Folder("urn:adsk.wipprod:fs.folder:co.F".into()),
            version_id: "urn:adsk.wipprod:fs.file:vf.Item?version=2".into(),
            version_number: Some(2),
            name: "Bracket.step".into(),
            file_type: Some("step".into()),
            size: Some(2048),
            storage: Some(storage("dir/bracket.step")),
        })
    );
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_item_whose_tip_is_missing_or_nameless_is_skipped_with_ids_only() {
    let included = [version(
        "urn:adsk.wipprod:fs.file:vf.Item?version=1",
        serde_json::json!({ "displayName": "" }),
        None,
    )];
    let mut warnings = Vec::new();

    let missing = latest_file(
        &item("urn:adsk.wipprod:fs.file:vf.Item?version=9"),
        &included,
        &NodeId::Folder("folder".into()),
        &mut warnings,
    );
    let nameless = latest_file(
        &item("urn:adsk.wipprod:fs.file:vf.Item?version=1"),
        &included,
        &NodeId::Folder("folder".into()),
        &mut warnings,
    );

    assert_eq!(missing, None);
    assert_eq!(nameless, None);
    assert_eq!(
        warnings,
        [
            "Fusion item urn:adsk.wipprod:dm.lineage:Item was skipped: its latest version was not in the answer.",
            "Fusion item urn:adsk.wipprod:dm.lineage:Item was skipped: its latest version urn:adsk.wipprod:fs.file:vf.Item?version=1 has no name.",
        ]
    );
    assert!(
        warnings
            .iter()
            .all(|warning| !warning.contains("item name"))
    );
}

#[test]
fn a_storage_id_that_is_not_an_oss_object_is_no_storage() {
    let included = [version(
        "urn:adsk.wipprod:fs.file:vf.Item?version=1",
        serde_json::json!({ "displayName": "Notes" }),
        Some("urn:adsk.wipprod:fs.file:not-an-object"),
    )];
    let mut warnings = Vec::new();

    let file = latest_file(
        &item("urn:adsk.wipprod:fs.file:vf.Item?version=1"),
        &included,
        &NodeId::Folder("folder".into()),
        &mut warnings,
    )
    .unwrap();

    assert_eq!(file.storage, None);
    assert_eq!(file.file_type, None);
    assert_eq!(
        warnings,
        [
            "Fusion version urn:adsk.wipprod:fs.file:vf.Item?version=1 names storage that is not an OSS object, so it cannot be downloaded."
        ]
    );
}

#[test]
fn hidden_means_hidden_true_only() {
    let hidden = resource(
        serde_json::json!({ "type": "folders", "id": "a", "attributes": { "hidden": true } }),
    );
    let shown = resource(
        serde_json::json!({ "type": "folders", "id": "b", "attributes": { "hidden": false } }),
    );
    let unsaid = resource(serde_json::json!({ "type": "folders", "id": "c" }));

    assert!(hidden.hidden());
    assert!(!shown.hidden());
    assert!(!unsaid.hidden());
}

#[test]
fn a_page_that_repeats_or_links_on_from_nothing_is_refused() {
    let seen = HashSet::from(["a".to_owned(), "b".to_owned()]);
    let repeated = document(serde_json::json!({
        "data": [{ "type": "folders", "id": "a" }, { "type": "items", "id": "b" }],
        "links": { "next": { "href": "/x" } },
    }));
    let empty_with_next = document(serde_json::json!({
        "data": [],
        "links": { "next": { "href": "/x" } },
    }));
    let empty_last = document(serde_json::json!({ "data": [] }));
    let partly_new = document(serde_json::json!({
        "data": [{ "type": "folders", "id": "a" }, { "type": "items", "id": "c" }],
    }));

    assert_eq!(
        check_page(&repeated, &seen, "repeated"),
        Err(FusionError::Decode("repeated"))
    );
    assert_eq!(
        check_page(&empty_with_next, &seen, "empty"),
        Err(FusionError::Decode("empty"))
    );
    assert_eq!(check_page(&empty_last, &seen, "x"), Ok(()));
    assert_eq!(check_page(&partly_new, &seen, "x"), Ok(()));
}

#[test]
fn a_projects_next_link_resolves_against_the_base() {
    for href in [
        "/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1",
        "project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1",
        "https://developer.api.autodesk.com/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1",
    ] {
        assert_eq!(
            next_projects_page(href, &aps()).unwrap().as_str(),
            "https://developer.api.autodesk.com/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1",
            "{href}"
        );
    }

    let mock = ApiBase::parse("http://127.0.0.1:4010").unwrap();
    assert_eq!(
        next_projects_page("/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1", &mock)
            .unwrap()
            .as_str(),
        "http://127.0.0.1:4010/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1"
    );
}

#[test]
fn a_projects_next_link_off_the_base_or_listing_is_refused() {
    let with_credentials = [
        "https://name:secret",
        "developer.api.autodesk.com/project/v1/hubs/a.hub/projects",
    ]
    .join("@");
    for href in [
        "https://elsewhere.example/project/v1/hubs/a.hub/projects?page%5Bnumber%5D=1",
        "http://developer.api.autodesk.com/project/v1/hubs/a.hub/projects",
        "https://developer.api.autodesk.com:8443/project/v1/hubs/a.hub/projects",
        "//elsewhere.example/project/v1/hubs/a.hub/projects",
        with_credentials.as_str(),
        "/oss/v2/buckets/b/objects/o/signeds3download",
        "/project/v1/hubs/a.hub/projects/b.project/topFolders",
    ] {
        assert!(next_projects_page(href, &aps()).is_err(), "{href}");
    }
}

#[test]
fn an_empty_display_name_falls_back_to_the_name() {
    let named = |display: &str, name: &str| {
        resource(serde_json::json!({
            "type": "versions",
            "id": "urn:adsk.wipprod:fs.file:vf.Item?version=1",
            "attributes": { "displayName": display, "name": name },
        }))
    };

    assert_eq!(named("", "Bracket.step").name(), Some("Bracket.step"));
    assert_eq!(named("Bracket", "Bracket.step").name(), Some("Bracket"));
    assert_eq!(named("", "").name(), None);
}

#[test]
fn a_projects_root_folder_is_read_from_its_relationships() {
    let project = resource(serde_json::json!({
        "type": "projects",
        "id": "a.project",
        "attributes": { "name": "Project" },
        "relationships": {
            "rootFolder": { "data": { "type": "folders", "id": "urn:root" } }
        }
    }));
    assert_eq!(project.root_folder(), Some("urn:root"));

    let rootless = resource(serde_json::json!({ "type": "projects", "id": "a.project" }));
    assert_eq!(rootless.root_folder(), None);
}

#[test]
fn a_top_folder_that_is_the_projects_root_is_the_project() {
    // A Fusion Team project lists its root, named like the project, as its
    // one top folder: it is the project, not a folder inside it.
    assert_eq!(
        top_node("a.project", Some("urn:root"), "urn:root"),
        NodeId::Project("a.project".into())
    );
    // Any other top folder (a BIM 360 or ACC project's "Project Files") is a
    // folder of its own, and so is every top folder when no root is given.
    assert_eq!(
        top_node("a.project", Some("urn:root"), "urn:files"),
        NodeId::Folder("urn:files".into())
    );
    assert_eq!(
        top_node("a.project", None, "urn:root"),
        NodeId::Folder("urn:root".into())
    );
}
