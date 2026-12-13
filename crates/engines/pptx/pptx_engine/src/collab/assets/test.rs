use super::*;
use crate::collab::{CollabChange, Entries, EntryChange, Layout, container};
use crate::edit::EditOp;
use crate::model::presentation::Presentation;
use crate::test_support::{deck_with_media, fonts};
use std::collections::BTreeMap;

const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const PICTURE: &str = r#"<p:pic><p:nvPicPr><p:cNvPr id="2" name="Picture 1"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId10"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#;

fn png() -> Vec<u8> {
    STANDARD.decode(PNG_1X1).unwrap()
}

/// A one-picture deck seeded into format-3 entries.
fn seeded() -> (Entries, Vec<CollabChange>) {
    let mut seeding =
        Presentation::open(deck_with_media(&[PICTURE], &[("old.png", &png())])).unwrap();
    seeding.enable_collab_with(1, Layout::Assets);
    let changes = seeding.collab_changes().unwrap();
    (Entries::from_changes(&changes).unwrap(), changes)
}

fn opc_asset_changes(changes: &[CollabChange]) -> Vec<&EntryChange> {
    changes
        .iter()
        .filter_map(CollabChange::entry)
        .filter(|c| c.container == container::OPC_ASSETS)
        .collect()
}

#[test]
fn binary_parts_match_the_asset_service() {
    assert!(is_binary_part(
        "/ppt/media/image1.png",
        "image/png",
        b"\x89PNG"
    ));
    assert!(is_binary_part(
        "/PPT/Media/clip.MP4",
        "application/xml",
        b"<x/>"
    ));
    assert!(is_binary_part(
        "/ppt/fonts/font1.fntdata",
        "application/x-fontdata",
        b"x"
    ));
    assert!(is_binary_part(
        "/ppt/embeddings/oleObject1.bin",
        "application/vnd.openxmlformats-officedocument.oleObject",
        b"x"
    ));
    assert!(is_binary_part(
        "/docProps/thumbnail.jpeg",
        "image/jpeg",
        b"x"
    ));
    assert!(is_binary_part(
        "/ppt/custom.dat",
        "application/octet-stream",
        b"x"
    ));
    assert!(is_binary_part(
        "/ppt/slides/slide1.xml",
        "application/xml",
        &[0xff, 0xfe]
    ));
    assert!(!is_binary_part(
        "/ppt/slides/slide1.xml",
        "application/vnd.openxmlformats-officedocument.presentationml.slide+xml",
        b"<p:sld/>"
    ));
    assert!(!is_binary_part(
        "/ppt/drawings/vmlDrawing1.vml",
        "application/vnd.openxmlformats-officedocument.vmlDrawing",
        b"<xml/>"
    ));
    assert!(!is_binary_part(
        "/ppt/slides/_rels/slide1.xml.rels",
        "application/vnd.openxmlformats-package.relationships+xml",
        b"<Relationships/>"
    ));
    assert!(!is_binary_part("/[Content_Types].xml", "", b"<Types/>"));
}

#[test]
fn format_three_offers_binaries_as_pending_assets_not_parts() {
    let (entries, changes) = seeded();
    assert_eq!(entries.get(container::META, "format"), Some("3"));
    assert!(
        entries
            .map(container::PARTS)
            .values()
            .all(|value| !value.starts_with(PENDING_ASSET_PREFIX)),
        "no binary part is inline"
    );
    assert_eq!(entries.get(container::PARTS, "/ppt/media/old.png"), None);
    let pending = opc_asset_changes(&changes);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].key, "/ppt/media/old.png");
    assert_eq!(
        decode_pending(pending[0].value.as_deref().unwrap()),
        Some(png())
    );
    assert_eq!(
        entries.content_type_of("/ppt/media/old.png"),
        Some("image/png")
    );
}

#[test]
fn an_unhydrated_asset_is_never_reported_deleted() {
    let (mut entries, _) = seeded();
    // As stored: a descriptor, which this engine cannot fetch itself.
    entries.set(
        container::OPC_ASSETS,
        "/ppt/media/old.png",
        Some("{\"sha256\":\"x\"}".into()),
    );
    let mut pres = Presentation::from_entries(entries, 2).unwrap();
    assert!(pres.pkg.part_identity("/ppt/media/old.png").is_none());
    pres.apply(
        &[EditOp::DeleteShape {
            slide: 256,
            shape: 2,
        }],
        fonts(),
    )
    .unwrap();
    let changes = pres.collab_changes().unwrap();
    assert!(opc_asset_changes(&changes).is_empty(), "{changes:?}");
}

#[test]
fn hydrating_and_dropping_an_asset_is_not_a_local_change() {
    let (mut entries, _) = seeded();
    entries.set(
        container::OPC_ASSETS,
        "/ppt/media/old.png",
        Some("{\"sha256\":\"x\"}".into()),
    );
    let mut pres = Presentation::from_entries(entries, 2).unwrap();
    pres.register_asset("ppt/media/old.png", png());
    assert_eq!(
        pres.pkg.read("/ppt/media/old.png").unwrap().into_owned(),
        png()
    );
    assert!(pres.collab_changes().unwrap().is_empty());
    pres.remove_asset("/ppt/media/old.png");
    assert!(pres.pkg.part_identity("/ppt/media/old.png").is_none());
    assert!(pres.collab_changes().unwrap().is_empty());
}

#[test]
fn a_replaced_image_is_a_pending_asset_another_engine_can_read() {
    let (entries, _) = seeded();
    let raw = BTreeMap::from([("/ppt/media/old.png".to_owned(), png())]);
    let mut a = Presentation::from_entries_with_raw_assets(entries.clone(), 2, &raw).unwrap();
    let mut b = Presentation::from_entries_with_raw_assets(entries, 3, &raw).unwrap();
    let mut other = png();
    other.extend_from_slice(b"trailing bytes make a different file");
    a.apply(
        &[EditOp::ReplaceImage {
            slide: 256,
            shape: 2,
            data: STANDARD.encode(&other),
        }],
        fonts(),
    )
    .unwrap();
    let changes = a.collab_changes().unwrap();
    let pending = opc_asset_changes(&changes);
    let added: Vec<&&EntryChange> = pending.iter().filter(|c| c.value.is_some()).collect();
    assert_eq!(added.len(), 1, "{pending:?}");
    assert_eq!(
        decode_pending(added[0].value.as_deref().unwrap()),
        Some(other.clone())
    );
    assert!(
        changes
            .iter()
            .filter_map(CollabChange::entry)
            .filter(|c| c.container == container::PARTS)
            .all(|c| c
                .value
                .as_deref()
                .is_none_or(|v| !v.starts_with(PENDING_ASSET_PREFIX)))
    );

    b.apply_collab_changes(&changes).unwrap();
    assert_eq!(b.pkg.read(&added[0].key).unwrap().into_owned(), other);
}

#[test]
fn inline_binaries_of_an_older_format_read_back() {
    let mut seeding =
        Presentation::open(deck_with_media(&[PICTURE], &[("old.png", &png())])).unwrap();
    seeding.enable_collab_with(1, Layout::Text);
    let entries = Entries::from_changes(&seeding.collab_changes().unwrap()).unwrap();
    assert!(
        entries
            .get(container::PARTS, "/ppt/media/old.png")
            .is_some_and(|v| v.starts_with(PENDING_ASSET_PREFIX))
    );
    let pres = Presentation::from_entries(entries, 2).unwrap();
    assert_eq!(
        pres.pkg.read("/ppt/media/old.png").unwrap().into_owned(),
        png()
    );
}

#[test]
fn pending_values_round_trip() {
    let value = encode_pending(b"\x00\x01binary");
    assert!(is_pending(&value));
    assert_eq!(decode_pending(&value), Some(b"\x00\x01binary".to_vec()));
    assert_eq!(decode_pending("{\"blob_ref\":\"x\"}"), None);
    assert_eq!(part_name("ppt/media/a.png"), "/ppt/media/a.png");
}

#[test]
fn mixed_case_rels_paths_preserve_slides_on_assemble() {
    let (mut entries, _) = seeded();
    // Move /ppt/_rels/presentation.xml.rels and /_rels/.rels to mixed case as ECMA-376 allows.
    let remapped: BTreeMap<String, String> = entries
        .map(container::RELS)
        .iter()
        .map(|(k, v)| {
            let k = k.replace("/_rels/.rels|", "/_RELS/.RELS|").replace(
                "/ppt/_rels/presentation.xml.rels|",
                "/ppt/_rels/Presentation.xml.rels|",
            );
            (k, v.clone())
        })
        .collect();
    entries.maps.insert(container::RELS.to_owned(), remapped);
    let raw = BTreeMap::from([("/ppt/media/old.png".to_owned(), png())]);
    let pres = Presentation::from_entries_with_raw_assets(entries, 7, &raw).unwrap();
    assert_eq!(pres.slides().len(), 1);
}

#[test]
fn duplicate_slide_and_clipboard_preserve_unhydrated_video_opc_asset_relationships() {
    let video_pic = r#"<p:pic><p:nvPicPr><p:cNvPr id="2" name="Video 1"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId20"/></p:nvPr></p:nvPicPr><p:blipFill><a:blip r:embed="rId10"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#;
    let mut seeding =
        Presentation::open(deck_with_media(&[video_pic], &[("old.png", &png())])).unwrap();
    seeding.enable_collab_with(1, Layout::Assets);
    let mut entries = Entries::from_changes(&seeding.collab_changes().unwrap()).unwrap();
    // Add an unhydrated video part in `opcAssets` and relate it from slide 1.
    entries.set(
        container::OPC_ASSETS,
        "/ppt/media/clip.mp4",
        Some(
            r#"{"blob_ref":"doc:abc","sha256":"abc","content_type":"video/mp4","byte_len":4}"#
                .into(),
        ),
    );
    entries.set(container::TYPES, "default|mp4", Some("video/mp4".into()));
    entries.set(
        container::RELS,
        "/ppt/slides/_rels/slide1.xml.rels|rId20",
        Some(
            r#"<Relationship Id="rId20" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/video" Target="../media/clip.mp4"/>"#
                .into(),
        ),
    );
    // Open with only the image hydrated; clip.mp4 is intentionally absent from `pkg`.
    let raw = BTreeMap::from([("/ppt/media/old.png".to_owned(), png())]);
    let mut pres = Presentation::from_entries_with_raw_assets(entries, 11, &raw).unwrap();
    assert!(!pres.pkg.has_part("/ppt/media/clip.mp4"));

    // Duplicate slide 1: the duplicated slide's `.rels` must keep the shared video link.
    let slide_id = pres.slides()[0].id;
    pres.apply(&[EditOp::DuplicateSlide { slide: slide_id }], fonts())
        .unwrap();
    let dup_part = pres.slides()[1].part.clone();
    let dup_rels = pres.part_rels(&dup_part).unwrap();
    assert!(
        dup_rels
            .iter()
            .any(|r| r.rel_type.ends_with("/video") && dup_rels.resolve(r) == "/ppt/media/clip.mp4"),
        "duplicated slide dropped unhydrated video relationship: {dup_rels:?}"
    );

    // Same-deck clipboard copy & paste of slide 1 must also keep the video link.
    let copied = pres.copy_slides(&[slide_id]).unwrap();
    pres.apply(
        &[EditOp::PasteSlides {
            payload: serde_json::to_string(&copied).unwrap(),
            after: None,
        }],
        fonts(),
    )
    .unwrap();
    let pasted_part = pres.slides()[2].part.clone();
    let pasted_rels = pres.part_rels(&pasted_part).unwrap();
    assert!(
        pasted_rels
            .iter()
            .any(|r| r.rel_type.ends_with("/video")
                && pasted_rels.resolve(r) == "/ppt/media/clip.mp4"),
        "pasted slide dropped unhydrated video relationship: {pasted_rels:?}"
    );
}

#[test]
fn assemble_normalizes_opc_assets_key_without_leading_slash() {
    let (mut entries, _) = seeded();
    let val = entries
        .map(container::OPC_ASSETS)
        .get("/ppt/media/old.png")
        .unwrap()
        .clone();
    entries.set(container::OPC_ASSETS, "/ppt/media/old.png", None);
    entries.set(container::OPC_ASSETS, "ppt/media/old.png", Some(val));
    let raw = BTreeMap::from([("/ppt/media/old.png".to_owned(), png())]);
    let pres = Presentation::from_entries_with_raw_assets(entries, 13, &raw).unwrap();
    assert_eq!(
        pres.pkg.read("/ppt/media/old.png").unwrap().into_owned(),
        png()
    );
}
