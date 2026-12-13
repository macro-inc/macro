use super::*;
use ::loro::ExportMode;

const NDA: &[u8] = include_bytes!("../../../tests/fixtures/mutual-nda.docx");
const DOCX_FIXTURES: [&[u8]; 4] = [
    NDA,
    include_bytes!("../../../tests/fixtures/complex-msa.docx"),
    include_bytes!("../../../tests/fixtures/simple_test.docx"),
    include_bytes!("../../../tests/fixtures/upgraded-from-doc.docx"),
];
/// Written by the web editor's own code (`scripts/loro_fixtures.ts`): the
/// NDA seeded by `writeCollabState`, then edited by a second peer.
const WEB_NDA: &[u8] = include_bytes!("../../../tests/fixtures/loro/nda.loro");
/// The web's `readCollabState` of [`WEB_NDA`], parts by length.
const WEB_NDA_STATE: &str = include_str!("../../../tests/fixtures/loro/nda.json");
/// The web's `sharedParagraphTexts` of [`WEB_NDA`].
const WEB_NDA_TEXTS: &str = include_str!("../../../tests/fixtures/loro/nda-texts.json");
/// A first-format document the web wrote, and its `readV1State`.
const WEB_V1: &[u8] = include_bytes!("../../../tests/fixtures/loro/v1.loro");
const WEB_V1_STATE: &str = include_str!("../../../tests/fixtures/loro/v1.json");

fn import(snapshot: &[u8]) -> LoroDoc {
    let doc = LoroDoc::new();
    doc.import(snapshot).unwrap();
    doc
}

fn by_id(mut state: CollabState) -> CollabState {
    state.blocks.sort_by(|a, b| a.id.cmp(&b.id));
    state
}

fn text(doc: &LoroDoc, id: &str) -> LoroText {
    let Some(ValueOrContainer::Container(block)) = doc.get_map(container::BLOCKS).get(id) else {
        panic!("block {id} is missing");
    };
    let Some(ValueOrContainer::Container(text)) = block.into_map().unwrap().get("t") else {
        panic!("block {id} has no text");
    };
    text.into_text().unwrap()
}

/// The web's reading, each part given by its length in UTF-16 units.
#[derive(serde::Deserialize)]
struct WebRead {
    parts: BTreeMap<String, usize>,
    types: BTreeMap<String, String>,
    rels: BTreeMap<String, String>,
    blocks: Vec<BlockRecord>,
}

#[test]
fn reads_what_the_web_editor_reads() {
    let web: WebRead = serde_json::from_str(WEB_NDA_STATE).unwrap();
    let read = read_state(&import(WEB_NDA));

    let part_lengths: BTreeMap<String, usize> = read
        .parts
        .iter()
        .map(|(name, value)| (name.clone(), value.encode_utf16().count()))
        .collect();
    assert_eq!(part_lengths, web.parts);
    assert_eq!(read.types, web.types);
    assert_eq!(read.rels, web.rels);
    let mut blocks = read.blocks.clone();
    blocks.sort_by(|a, b| a.id.cmp(&b.id));
    let mut web_blocks = web.blocks;
    web_blocks.sort_by(|a, b| a.id.cmp(&b.id));
    assert_eq!(blocks, web_blocks);
    assert_eq!(
        read.paragraph_texts(),
        serde_json::from_str::<Vec<String>>(WEB_NDA_TEXTS).unwrap()
    );
}

#[test]
fn blocks_come_parents_first() {
    let read = read_state(&import(WEB_NDA));
    let mut seen = std::collections::HashSet::new();
    assert!(read.blocks.iter().any(|block| !block.p.is_empty()));
    for block in &read.blocks {
        assert!(
            block.p.is_empty() || seen.contains(block.p.as_str()),
            "{} comes before its parent {}",
            block.id.as_str(),
            block.p
        );
        seen.insert(block.id.as_str().to_owned());
    }
}

#[test]
fn the_live_document_saves_with_its_edits() {
    let state = shared_state(&import(WEB_NDA)).unwrap().unwrap();
    let saved = Document::from_collab_state(&state, 0)
        .unwrap()
        .save()
        .unwrap();

    let texts = Document::open(saved.clone())
        .unwrap()
        .collab_state()
        .unwrap()
        .paragraph_texts();
    let edited = texts
        .iter()
        .position(|text| text.starts_with("Edited in Macro: "))
        .expect("the typed text is in the saved file");
    assert_eq!(texts[edited + 1], "A paragraph added in Macro.");
    assert_eq!(texts, state.paragraph_texts());

    let again = Document::from_collab_state(&state, 0)
        .unwrap()
        .save()
        .unwrap();
    assert_eq!(saved, again, "the same state saves to the same bytes");
}

#[test]
fn reads_the_first_format_as_the_web_editor_does() {
    let doc = import(WEB_V1);

    assert_eq!(
        serde_json::to_value(read_v1_state(&doc)).unwrap(),
        serde_json::from_str::<serde_json::Value>(WEB_V1_STATE).unwrap()
    );
    assert_eq!(
        shared_state(&doc).unwrap().unwrap().paragraph_texts(),
        ["First in order.", "Second, typed last."]
    );
}

#[test]
fn an_unseeded_room_has_no_document() {
    assert_eq!(shared_state(&LoroDoc::new()).unwrap(), None);
}

#[test]
fn reads_back_what_it_writes() {
    for docx in DOCX_FIXTURES {
        let state = Document::open(docx.to_vec())
            .unwrap()
            .collab_state()
            .unwrap();
        let doc = LoroDoc::new();
        write_state(&doc, &state).unwrap();
        let stored = import(&doc.export(ExportMode::Snapshot).unwrap());

        assert_eq!(format_version(&stored), Some(f64::from(FORMAT_VERSION)));
        assert_eq!(by_id(read_state(&stored)), by_id(state));
    }
}

#[test]
fn the_seed_holds_the_engine_state_the_editor_seeds() {
    let state = Document::open(NDA.to_vec())
        .unwrap()
        .collab_state()
        .unwrap();
    let doc = LoroDoc::new();
    write_state(&doc, &state).unwrap();

    assert_eq!(
        doc.get_map(container::META)
            .get("formatVersion")
            .unwrap()
            .into_value()
            .unwrap(),
        LoroValue::Double(f64::from(FORMAT_VERSION))
    );
    assert_eq!(doc.get_map(container::PARTS).len(), state.parts.len());
    assert_eq!(doc.get_map(container::RELS).len(), state.rels.len());
    assert_eq!(doc.get_map(container::TYPES).len(), state.types.len());
    assert_eq!(doc.get_map(container::BLOCKS).len(), state.blocks.len());
    let paragraphs: Vec<_> = state.blocks.iter().filter(|b| b.k == "p").collect();
    assert!(!paragraphs.is_empty());
    for record in paragraphs {
        let stored: Vec<(String, serde_json::Value)> = text(&doc, record.id.as_str())
            .to_delta()
            .into_iter()
            .map(|op| match op {
                TextDelta::Insert { insert, attributes } => (
                    insert,
                    serde_json::to_value(attributes.unwrap_or_default()).unwrap(),
                ),
                other => panic!("a seed only inserts, got {other:?}"),
            })
            .collect();
        let engine: Vec<(String, serde_json::Value)> = record
            .t
            .iter()
            .flatten()
            .map(|op| match op {
                DeltaOp::Insert { insert, attributes } => {
                    (insert.clone(), serde_json::to_value(attributes).unwrap())
                }
                other => panic!("the engine seeds only inserts, got {other:?}"),
            })
            .collect();
        assert_eq!(stored, engine);
    }
}

#[test]
fn formatting_never_grows_over_text_typed_after_it() {
    let state = Document::open(NDA.to_vec())
        .unwrap()
        .collab_state()
        .unwrap();
    // The end of the first formatted span: its paragraph and character offset.
    let (id, end) = state
        .blocks
        .iter()
        .find_map(|block| {
            let mut offset = 0;
            for op in block.t.iter().flatten() {
                let DeltaOp::Insert { insert, attributes } = op else {
                    continue;
                };
                offset += insert.chars().count();
                if !attributes.is_empty() {
                    return Some((block.id.as_str().to_owned(), offset));
                }
            }
            None
        })
        .expect("the fixture has formatted text");
    let seeded = LoroDoc::new();
    write_state(&seeded, &state).unwrap();
    let doc = import(&seeded.export(ExportMode::Snapshot).unwrap());
    // A peer that never configured text styles, so only the stored marks decide.
    let typed = text(&doc, &id);
    typed.insert(end, "\u{2063}").unwrap();
    let typed_op = typed
        .to_delta()
        .into_iter()
        .find(|op| matches!(op, TextDelta::Insert { insert, .. } if insert.contains('\u{2063}')))
        .unwrap();
    assert!(matches!(
        typed_op,
        TextDelta::Insert {
            attributes: None,
            ..
        }
    ));
}

#[test]
fn paragraphs_carry_the_ids_peers_gave_them() {
    let read = read_state(&import(WEB_NDA));
    let paragraphs = read.paragraphs();

    let added = paragraphs
        .iter()
        .find(|paragraph| paragraph.id.as_str() == "fixture-added")
        .expect("the second peer's paragraph is read");
    assert_eq!(added.text, "A paragraph added in Macro.");
    assert_eq!(
        paragraphs
            .iter()
            .map(|paragraph| paragraph.text.clone())
            .collect::<Vec<_>>(),
        read.paragraph_texts()
    );
}

#[test]
fn deeply_nested_blocks_still_come_after_their_parents() {
    // A chain 80 blocks deep whose ids sort deepest first.
    let blocks: Vec<BlockRecord> = (0..80)
        .map(|level| BlockRecord {
            id: BlockId::new(&format!("{:03}", 200 - level)),
            k: "sdt".to_owned(),
            p: if level == 0 {
                String::new()
            } else {
                format!("{:03}", 201 - level)
            },
            o: "a".to_owned(),
            a: String::new(),
            x: String::new(),
            t: None,
        })
        .collect();
    let doc = LoroDoc::new();
    write_state(
        &doc,
        &CollabState {
            blocks,
            ..CollabState::default()
        },
    )
    .unwrap();

    let read = read_state(&doc);

    let mut seen = std::collections::HashSet::new();
    assert_eq!(read.blocks.len(), 80);
    for block in &read.blocks {
        assert!(
            block.p.is_empty() || seen.contains(block.p.as_str()),
            "{} comes before its parent {}",
            block.id.as_str(),
            block.p
        );
        seen.insert(block.id.as_str().to_owned());
    }
}

struct TestAssetStore {
    blobs: HashMap<opc_core::BlobRef, Vec<u8>>,
}

impl opc_core::AssetStore for TestAssetStore {
    fn put_asset(
        &mut self,
        bytes: &[u8],
        content_type: &opc_core::ContentType,
    ) -> std::result::Result<opc_core::AssetDescriptor, opc_core::AssetError> {
        let sha256 = opc_core::Sha256Hex::digest(bytes);
        let blob_ref = opc_core::BlobRef::parse(&format!("doc:{sha256}")).unwrap();
        self.blobs.insert(blob_ref.clone(), bytes.to_vec());
        Ok(opc_core::AssetDescriptor {
            blob_ref,
            sha256,
            content_type: content_type.clone(),
            byte_len: bytes.len() as u64,
        })
    }

    fn get_asset(
        &self,
        blob_ref: &opc_core::BlobRef,
        expected_sha256: &opc_core::Sha256Hex,
    ) -> std::result::Result<Vec<u8>, opc_core::AssetError> {
        let bytes = self
            .blobs
            .get(blob_ref)
            .ok_or_else(|| opc_core::AssetError::NotFound(blob_ref.clone()))?;
        let actual = opc_core::Sha256Hex::digest(bytes);
        if actual != *expected_sha256 {
            return Err(opc_core::AssetError::HashMismatch {
                blob_ref: blob_ref.clone(),
                expected: expected_sha256.clone(),
                actual,
            });
        }
        Ok(bytes.clone())
    }
}

#[test]
fn v3_state_offloads_binaries_into_opc_assets_without_b64() {
    let mut store = TestAssetStore {
        blobs: HashMap::new(),
    };
    let doc = Document::open(NDA.to_vec()).unwrap();
    let state = doc.collab_state_with_assets(&mut store).unwrap();
    assert!(
        state.parts.values().all(|v| !v.starts_with("b64:")),
        "wordParts must never contain b64: entries in v3"
    );

    let loro = LoroDoc::new();
    write_state_with_assets(&loro, &state).unwrap();
    assert_eq!(format_version(&loro), Some(f64::from(FORMAT_VERSION)));
    assert!(!has_legacy_b64_parts(&loro));

    let read = read_state_with_assets(&loro).unwrap();
    assert_eq!(read.assets, state.assets);
    let reopened = Document::from_collab_state_with_assets(&read, 0, &store).unwrap();
    let saved = reopened.save().unwrap();
    let reparsed = Document::open(saved).unwrap();
    assert_eq!(
        reparsed.collab_state().unwrap().paragraph_texts(),
        state.paragraph_texts()
    );
}
