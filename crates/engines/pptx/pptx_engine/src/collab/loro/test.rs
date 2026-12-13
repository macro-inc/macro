use super::*;
use crate::collab::{Layout, assets};
use crate::edit::EditOp;
use crate::model::presentation::Presentation;
use crate::test_support::{deck_with_media, fonts, text_box};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use opc_core::{AssetDescriptor, AssetError, AssetStore, BlobRef, ContentType, Sha256Hex};
use std::collections::HashMap;

const PNG_1X1: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const PICTURE: &str = r#"<p:pic><p:nvPicPr><p:cNvPr id="9" name="Picture 1"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId10"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#;

#[derive(Default)]
struct MemoryStore {
    blobs: HashMap<BlobRef, Vec<u8>>,
}

impl AssetStore for MemoryStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &ContentType,
    ) -> std::result::Result<AssetDescriptor, AssetError> {
        let sha256 = Sha256Hex::digest(bytes);
        let blob_ref = BlobRef::from_document_sha256(&sha256);
        self.blobs.insert(blob_ref.clone(), bytes.to_vec());
        Ok(AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len: bytes.len() as u64,
        })
    }

    fn get_asset(
        &self,
        blob_ref: &BlobRef,
        _: &Sha256Hex,
    ) -> std::result::Result<Vec<u8>, AssetError> {
        self.blobs
            .get(blob_ref)
            .cloned()
            .ok_or_else(|| AssetError::NotFound(blob_ref.clone()))
    }
}

fn para(text: &str) -> String {
    format!("<a:p><a:r><a:rPr lang=\"en-US\" sz=\"2000\"/><a:t>{text}</a:t></a:r></a:p>")
}

fn deck_bytes() -> Vec<u8> {
    let png = STANDARD.decode(PNG_1X1).unwrap();
    let shapes = format!(
        "{}{PICTURE}",
        text_box(2, 0, 0, 3_000_000, 500_000, &para("Title"))
    );
    deck_with_media(&[&shapes], &[("old.png", &png)])
}

/// A room seeded from a file the way the server imports it.
fn seeded_room(store: &mut MemoryStore) -> LoroDoc {
    let entries = assets::import_package(&deck_bytes(), store).unwrap();
    let doc = LoroDoc::new();
    write_entries(&doc, &entries).unwrap();
    doc.commit();
    doc
}

fn first_text(pres: &mut Presentation) -> String {
    pres.outline().unwrap().slides[0].shapes[0].paragraphs[0]
        .text
        .clone()
}

#[test]
fn an_imported_room_is_current_and_reads_back() {
    let mut store = MemoryStore::default();
    let doc = seeded_room(&mut store);
    assert!(is_current(&doc));
    assert_eq!(format(&doc), Some(3));
    let entries = read_entries(&doc).unwrap();
    let descriptor = entries
        .get(container::OPC_ASSETS, "/ppt/media/old.png")
        .unwrap();
    assert!(!assets::is_pending(descriptor));
    assert_eq!(store.blobs.len(), 1);
    assert!(!entries.texts.is_empty(), "format 3 shares text bodies");

    let raw = assets::resolve(&entries, &store, |_| true).unwrap();
    let mut pres = Presentation::from_entries_with_raw_assets(entries.clone(), 2, &raw).unwrap();
    assert_eq!(first_text(&mut pres), "Title");
    assert_eq!(
        pres.pkg.read("/ppt/media/old.png").unwrap().into_owned(),
        STANDARD.decode(PNG_1X1).unwrap()
    );

    let file = assets::export_package(&entries, &store).unwrap();
    let mut exported = Presentation::open(file).unwrap();
    assert_eq!(first_text(&mut exported), "Title");
    assert!(exported.integrity_problems().unwrap().is_empty());
}

#[test]
fn engine_edits_written_to_the_room_merge_with_concurrent_ones() {
    let mut store = MemoryStore::default();
    let doc = seeded_room(&mut store);
    let peer = LoroDoc::new();
    peer.import(&doc.export(::loro::ExportMode::Snapshot).unwrap())
        .unwrap();

    // The server types at the start of the title while a peer types at its
    // end, both against the same state.
    let mut pres = Presentation::from_entries(read_entries(&doc).unwrap(), 2).unwrap();
    pres.apply(
        &[serde_json::from_value::<EditOp>(serde_json::json!({
            "op": "insertText", "slide": 256, "shape": 2,
            "at": { "paragraph": 0, "offset": 0 }, "text": "My "
        }))
        .unwrap()],
        fonts(),
    )
    .unwrap();
    let changes = pres.collab_changes().unwrap();
    assert!(
        changes.iter().any(|c| matches!(
            c,
            CollabChange::Text(TextChange {
                edit: TextEdit::Update { .. },
                ..
            })
        )),
        "typing is a text delta: {changes:?}"
    );
    write_changes(&doc, &changes).unwrap();
    doc.commit();

    let mut other = Presentation::from_entries(read_entries(&peer).unwrap(), 3).unwrap();
    other
        .apply(
            &[serde_json::from_value::<EditOp>(serde_json::json!({
                "op": "insertText", "slide": 256, "shape": 2,
                "at": { "paragraph": 0, "offset": 5 }, "text": "!"
            }))
            .unwrap()],
            fonts(),
        )
        .unwrap();
    write_changes(&peer, &other.collab_changes().unwrap()).unwrap();
    peer.commit();

    doc.import(&peer.export(::loro::ExportMode::all_updates()).unwrap())
        .unwrap();
    let mut merged = Presentation::from_entries(read_entries(&doc).unwrap(), 4).unwrap();
    assert_eq!(first_text(&mut merged), "My Title!");
}

#[test]
fn a_pending_asset_is_never_written() {
    let doc = LoroDoc::new();
    let pending = CollabChange::from(super::super::EntryChange {
        container: container::OPC_ASSETS.to_owned(),
        key: "/ppt/media/a.png".to_owned(),
        value: Some(assets::encode_pending(b"png")),
    });
    assert!(write_changes(&doc, &[pending]).is_err());
    assert!(doc.get_map(container::OPC_ASSETS).is_empty());
}

#[test]
fn an_older_room_migrates_to_format_three_in_place() {
    // A format-1 room with its picture inline, as older editors seeded it.
    let mut seeding = Presentation::open(deck_bytes()).unwrap();
    seeding.enable_collab_with(1, Layout::Shapes);
    let doc = LoroDoc::new();
    write_changes(&doc, &seeding.collab_changes().unwrap()).unwrap();
    doc.commit();
    assert_eq!(format(&doc), Some(1));
    assert!(has_inline_binaries(&doc));
    assert!(!is_current(&doc));

    let entries = read_entries(&doc).unwrap();
    let changes = assets::migration_changes(entries.clone()).unwrap();
    let pending = assets::pending_assets(&entries, &changes);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].part, "/ppt/media/old.png");
    assert_eq!(pending[0].content_type.media_type(), "image/png");

    let mut store = MemoryStore::default();
    let changes = assets::offload(changes, &entries, &mut store).unwrap();
    write_changes(&doc, &changes).unwrap();
    doc.commit();
    assert!(is_current(&doc));
    let migrated = read_entries(&doc).unwrap();
    assert!(!migrated.texts.is_empty(), "text bodies moved to rich text");
    assert!(
        assets::migration_changes(migrated.clone())
            .unwrap()
            .is_empty()
    );

    let raw = assets::resolve(&migrated, &store, |_| true).unwrap();
    let mut pres = Presentation::from_entries_with_raw_assets(migrated, 2, &raw).unwrap();
    assert_eq!(first_text(&mut pres), "Title");
    assert_eq!(
        pres.pkg.read("/ppt/media/old.png").unwrap().into_owned(),
        STANDARD.decode(PNG_1X1).unwrap()
    );
}
