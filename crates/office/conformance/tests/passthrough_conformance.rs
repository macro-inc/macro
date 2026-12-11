//! Integration and property-based conformance tests exercising `opc_core` and
//! `office_conformance` with a reference Loro-backed `PassthroughOpcEngine` on
//! synthetic fixtures, real `.docx` / `.pptx` corpus files, and random multi-peer edits.

use std::collections::BTreeMap;
use std::path::PathBuf;

use loro::{LoroDoc, LoroMap, LoroText, LoroValue, ValueOrContainer};
use office_conformance::{
    CorpusEntry, FakeAssetStore, VisualDiffHook, VisualDiffScore, run_corpus,
    verify_crdt_convergence, verify_multi_peer_convergence, verify_noop_roundtrip,
    verify_surgical_edit,
};
use opc_core::{
    AssetDescriptor, AssetError, AssetStore, ContentType, EditSummary, OfficeEngine, OpcError,
    OpcPackage, PartPath, RawGuard, RelSource, RelType, Relationships, Sha256Hex, XmlFragment,
    extract_binary_part, materialize_binary_part,
};
use proptest::prelude::*;

const XML_KIND: &str = "xml";
const BINARY_KIND: &str = "binary";

/// Reference format-agnostic OPC engine backed by `LoroDoc`, `RawGuard`, and `AssetStore`.
///
/// - XML and `.rels` parts (excluding `[Content_Types].xml`) are stored in a `LoroMap`
///   with a `RawGuard` snapshot plus a collaborative `LoroText` buffer.
/// - Binary parts are offloaded to [`AssetStore`] via [`extract_binary_part`] and
///   re-embedded via [`materialize_binary_part`] with SHA-256 verification.
/// - `[Content_Types].xml` raw bytes are stored so untouched packages emit byte-identical
///   content types, and updated automatically when new parts require overrides.
struct PassthroughOpcEngine;

#[derive(Clone, Debug)]
enum PassthroughEditOp {
    /// Collaboratively inserts `text` into an XML part's `LoroText` at a relative position.
    InsertXmlText {
        path: PartPath,
        pos_ratio: usize,
        text: String,
    },
    /// Replaces an XML part's editable `LoroText` payload directly.
    ReplaceXmlText { path: PartPath, new_xml: String },
    /// Adds or replaces a binary part offloaded through `AssetStore`.
    PutBinaryPart {
        path: PartPath,
        bytes: Vec<u8>,
        content_type: ContentType,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PassthroughProjection {
    parts: BTreeMap<String, String>,
}

fn is_xml_part(path: &PartPath) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("xml") || ext.eq_ignore_ascii_case("rels"))
}

fn read_string_field(map: &LoroMap, key: &str) -> Result<String, OpcError> {
    match map.get(key) {
        Some(ValueOrContainer::Value(LoroValue::String(s))) => Ok(s.to_string()),
        _ => Err(OpcError::MissingPart(format!("missing string field {key}"))),
    }
}

fn read_text_field(map: &LoroMap, key: &str) -> Result<LoroText, OpcError> {
    match map.get(key) {
        Some(ValueOrContainer::Container(loro::Container::Text(text))) => Ok(text),
        _ => Err(OpcError::MissingPart(format!("missing text field {key}"))),
    }
}

impl OfficeEngine for PassthroughOpcEngine {
    type EditOp = PassthroughEditOp;
    type Projection = PassthroughProjection;
    type Error = OpcError;

    fn format_id(&self) -> &'static str {
        "passthrough-opc"
    }

    fn import(
        &self,
        package_bytes: &[u8],
        assets: &mut dyn AssetStore,
    ) -> Result<LoroDoc, Self::Error> {
        let package = OpcPackage::open(package_bytes)?;
        let doc = LoroDoc::new();
        let meta = doc.get_map("meta");
        let ct_bytes = package.read_part(&PartPath::content_types())?;
        meta.insert("content_types_raw", ct_bytes.into_owned())
            .map_err(|e| OpcError::Zip(e.to_string()))?;

        let parts_map = doc.get_map("parts");
        for path in package.part_paths() {
            if path.is_content_types() {
                continue;
            }
            let entry_map = parts_map
                .insert_container(path.as_str(), LoroMap::new())
                .map_err(|e| OpcError::Zip(e.to_string()))?;

            if is_xml_part(path) {
                let raw_bytes = package.read_part(path)?.into_owned();
                if let Ok(fragment) = XmlFragment::from_utf8(raw_bytes.clone()) {
                    let guard = RawGuard::new(fragment.clone(), fragment.as_bytes());
                    let ct = package
                        .content_type_of(path)
                        .ok_or_else(|| OpcError::MissingContentType(path.clone()))?;
                    entry_map
                        .insert("kind", XML_KIND)
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    entry_map
                        .insert("content_type", ct.as_str())
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    entry_map
                        .insert("raw_xml", guard.raw().as_str())
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    entry_map
                        .insert("canonical_hash", guard.canonical_hash().as_str())
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    let body = entry_map
                        .insert_container("body", LoroText::new())
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    body.insert(0, fragment.as_str())
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    continue;
                }
            }

            // Binary (or non-UTF-8) part offloaded into AssetStore.
            let desc = extract_binary_part(&package, path, assets)?;
            let desc_json =
                serde_json::to_string(&desc).map_err(|e| OpcError::Zip(e.to_string()))?;
            entry_map
                .insert("kind", BINARY_KIND)
                .map_err(|e| OpcError::Zip(e.to_string()))?;
            entry_map
                .insert("descriptor", desc_json.as_str())
                .map_err(|e| OpcError::Zip(e.to_string()))?;
        }

        doc.commit();
        Ok(doc)
    }

    fn export(&self, doc: &LoroDoc, assets: &dyn AssetStore) -> Result<Vec<u8>, Self::Error> {
        let mut package = OpcPackage::new();
        let meta = doc.get_map("meta");
        if let Some(ValueOrContainer::Value(LoroValue::Binary(ct_raw))) =
            meta.get("content_types_raw")
        {
            package.write_part(PartPath::content_types(), ct_raw.to_vec(), None)?;
        }

        let parts_map = doc.get_map("parts");
        let mut keys: Vec<String> = parts_map.keys().map(|k| k.to_string()).collect();
        keys.sort();

        for key in keys {
            let path = PartPath::parse(&key)?;
            let Some(ValueOrContainer::Container(loro::Container::Map(entry_map))) =
                parts_map.get(&key)
            else {
                continue;
            };
            let kind = read_string_field(&entry_map, "kind")?;
            match kind.as_str() {
                XML_KIND => {
                    let ct_str = read_string_field(&entry_map, "content_type")?;
                    let ct = ContentType::parse(&ct_str)?;
                    let raw_xml = read_string_field(&entry_map, "raw_xml")?;
                    let hash_str = read_string_field(&entry_map, "canonical_hash")?;
                    let canonical_hash = Sha256Hex::parse(&hash_str)?;
                    let body = read_text_field(&entry_map, "body")?;
                    let current_text = body.to_string();

                    let guard = RawGuard::from_parts(XmlFragment::new(raw_xml), canonical_hash);
                    let emitted = guard.emit(current_text.as_bytes(), || {
                        XmlFragment::new(current_text.clone())
                    });
                    let override_ct = (package.content_type_of(&path) != Some(&ct)).then_some(ct);
                    package.write_part(path, emitted.into_bytes(), override_ct)?;
                }
                BINARY_KIND => {
                    let desc_json = read_string_field(&entry_map, "descriptor")?;
                    let desc: AssetDescriptor = serde_json::from_str(&desc_json)
                        .map_err(|e| OpcError::Zip(e.to_string()))?;
                    materialize_binary_part(&mut package, path, &desc, assets)?;
                }
                other => {
                    return Err(OpcError::Unsupported(format!("unknown part kind {other}")));
                }
            }
        }

        package.save()
    }

    fn apply_edit(
        &self,
        doc: &LoroDoc,
        op: &Self::EditOp,
        assets: &mut dyn AssetStore,
    ) -> Result<EditSummary, Self::Error> {
        let parts_map = doc.get_map("parts");
        let touched = match op {
            PassthroughEditOp::InsertXmlText {
                path,
                pos_ratio,
                text,
            } => {
                let Some(ValueOrContainer::Container(loro::Container::Map(entry_map))) =
                    parts_map.get(path.as_str())
                else {
                    return Err(OpcError::MissingPart(path.to_string()));
                };
                let body = read_text_field(&entry_map, "body")?;
                let current = body.to_string();
                // Insert safely inside the root element (before the final closing tag `</`).
                let close_idx = current.rfind("</").unwrap_or(current.len());
                let open_end = current.find('>').map_or(0, |i| (i + 1).min(close_idx));
                let span = close_idx.saturating_sub(open_end);
                let target_byte = open_end + (pos_ratio % (span + 1));
                // Convert byte offset to UTF-16/Unicode char index safely (ASCII fixture).
                let char_pos = current[..current.floor_char_boundary(target_byte)]
                    .chars()
                    .count();
                body.insert(char_pos, text)
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                vec![path.clone()]
            }
            PassthroughEditOp::ReplaceXmlText { path, new_xml } => {
                let Some(ValueOrContainer::Container(loro::Container::Map(entry_map))) =
                    parts_map.get(path.as_str())
                else {
                    return Err(OpcError::MissingPart(path.to_string()));
                };
                let body = read_text_field(&entry_map, "body")?;
                let len = body.len_unicode();
                body.delete(0, len)
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                body.insert(0, new_xml)
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                vec![path.clone()]
            }
            PassthroughEditOp::PutBinaryPart {
                path,
                bytes,
                content_type,
            } => {
                let desc = assets.put_asset(bytes, content_type)?;
                let desc_json =
                    serde_json::to_string(&desc).map_err(|e| OpcError::Zip(e.to_string()))?;
                let entry_map = parts_map
                    .insert_container(path.as_str(), LoroMap::new())
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                entry_map
                    .insert("kind", BINARY_KIND)
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                entry_map
                    .insert("descriptor", desc_json.as_str())
                    .map_err(|e| OpcError::Zip(e.to_string()))?;
                vec![path.clone(), PartPath::content_types()]
            }
        };

        doc.commit();
        Ok(EditSummary {
            touched_parts: touched,
            version: format!("{:?}", doc.oplog_vv()),
        })
    }

    fn project(&self, doc: &LoroDoc) -> Result<Self::Projection, Self::Error> {
        let parts_map = doc.get_map("parts");
        let mut projected = BTreeMap::new();
        for key in parts_map.keys() {
            let key_str = key.to_string();
            let Some(ValueOrContainer::Container(loro::Container::Map(entry_map))) =
                parts_map.get(&key_str)
            else {
                continue;
            };
            let kind = read_string_field(&entry_map, "kind")?;
            let summary = match kind.as_str() {
                XML_KIND => read_text_field(&entry_map, "body")?.to_string(),
                BINARY_KIND => read_string_field(&entry_map, "descriptor")?,
                other => other.to_owned(),
            };
            projected.insert(key_str, summary);
        }
        Ok(PassthroughProjection { parts: projected })
    }
}

fn synthetic_office_package() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    let styles_path = PartPath::parse("/doc/styles.xml").expect("valid");
    let media_path = PartPath::parse("/doc/media/banner.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid ext");

    pkg.write_part(
        main_path.clone(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><doc>Initial content</doc>".to_vec(),
        Some(ContentType::parse("application/vnd.example.main+xml").expect("valid")),
    )
    .expect("write main");
    pkg.write_part(
        styles_path.clone(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><styles><!-- untouched --></styles>".to_vec(),
        Some(ContentType::parse("application/vnd.example.styles+xml").expect("valid")),
    )
    .expect("write styles");
    pkg.write_part(
        media_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4],
        None,
    )
    .expect("write media");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &main_path, None);
    pkg.set_rels(&pkg_rels);

    let mut main_rels = Relationships::empty(RelSource::Part(main_path));
    main_rels.add_internal(
        RelType::parse("http://example.com/rels/styles").expect("valid"),
        &styles_path,
        None,
    );
    main_rels.add_internal(
        RelType::parse("http://example.com/rels/image").expect("valid"),
        &media_path,
        None,
    );
    pkg.set_rels(&main_rels);

    pkg.save().expect("save synthetic package")
}

#[test]
fn synthetic_noop_roundtrip_and_surgical_edit() {
    let bytes = synthetic_office_package();

    let rt = verify_noop_roundtrip(&PassthroughOpcEngine, &bytes).expect("noop roundtrip");
    assert_eq!(rt.part_count, 6);
    assert_eq!(rt.identical_parts, 6);
    assert_eq!(rt.asset_puts, 1);
    assert_eq!(rt.asset_gets, 1);

    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    let edit = PassthroughEditOp::ReplaceXmlText {
        path: main_path.clone(),
        new_xml: "<?xml version=\"1.0\" encoding=\"UTF-8\"?><doc>Surgically edited</doc>".into(),
    };
    let report = verify_surgical_edit(
        &PassthroughOpcEngine,
        &bytes,
        &edit,
        std::slice::from_ref(&main_path),
    )
    .expect("surgical edit");
    assert_eq!(report.changed_parts, vec![main_path]);
    assert_eq!(report.untouched_identical_parts, 5);
}

#[test]
fn asset_store_fault_injection_surfaces_integrity_errors() {
    let bytes = synthetic_office_package();
    let mut assets = FakeAssetStore::new();
    let doc = PassthroughOpcEngine
        .import(&bytes, &mut assets)
        .expect("import");

    // Extract the binary asset's BlobRef from the LoroDoc.
    let parts_map = doc.get_map("parts");
    let Some(ValueOrContainer::Container(loro::Container::Map(media_entry))) =
        parts_map.get("/doc/media/banner.png")
    else {
        panic!("expected media entry");
    };
    let desc_json = read_string_field(&media_entry, "descriptor").expect("descriptor");
    let desc: AssetDescriptor = serde_json::from_str(&desc_json).expect("valid descriptor");

    // Corrupting the blob causes HashMismatch on export.
    let mut corrupted = assets.clone();
    assert!(corrupted.corrupt_blob(&desc.blob_ref, vec![0; desc.byte_len as usize]));
    assert!(matches!(
        PassthroughOpcEngine.export(&doc, &corrupted),
        Err(OpcError::Asset(AssetError::HashMismatch { .. }))
    ));

    // Deleting the blob causes NotFound on export.
    let mut missing = assets;
    assert!(missing.delete_blob(&desc.blob_ref));
    assert!(matches!(
        PassthroughOpcEngine.export(&doc, &missing),
        Err(OpcError::Asset(AssetError::NotFound(_)))
    ));
}

#[test]
fn multi_peer_crdt_convergence_with_binary_and_xml_edits() {
    let bytes = synthetic_office_package();
    let main_path = PartPath::parse("/doc/main.xml").expect("valid");
    let styles_path = PartPath::parse("/doc/styles.xml").expect("valid");
    let extra_img = PartPath::parse("/doc/media/extra.png").expect("valid");

    let peer_a = vec![
        PassthroughEditOp::InsertXmlText {
            path: main_path.clone(),
            pos_ratio: 0,
            text: "[A1]".into(),
        },
        PassthroughEditOp::PutBinaryPart {
            path: extra_img,
            bytes: vec![0x89, b'P', b'N', b'G', 9, 8, 7],
            content_type: ContentType::parse("image/png").expect("valid"),
        },
    ];
    let peer_b = vec![
        PassthroughEditOp::InsertXmlText {
            path: main_path,
            pos_ratio: 5,
            text: "[B1]".into(),
        },
        PassthroughEditOp::InsertXmlText {
            path: styles_path,
            pos_ratio: 0,
            text: "<!--B2-->".into(),
        },
    ];
    let peer_c = vec![PassthroughEditOp::InsertXmlText {
        path: PartPath::parse("/doc/main.xml").expect("valid"),
        pos_ratio: 99,
        text: "[C1]".into(),
    }];

    let report2 = verify_crdt_convergence(&PassthroughOpcEngine, &bytes, &peer_a, &peer_b)
        .expect("2-peer convergence");
    assert_eq!(report2.peer_count, 2);
    assert_eq!(report2.schedules_tested, 4);

    let report3 =
        verify_multi_peer_convergence(&PassthroughOpcEngine, &bytes, &[&peer_a, &peer_b, &peer_c])
            .expect("3-peer convergence");
    assert_eq!(report3.peer_count, 3);
    assert_eq!(report3.schedules_tested, 4);
}

struct ExactByteVisualHook;

impl VisualDiffHook for ExactByteVisualHook {
    fn compare(
        &self,
        _entry_id: &str,
        before_bytes: &[u8],
        after_bytes: &[u8],
    ) -> Result<VisualDiffScore, String> {
        let before = OpcPackage::open(before_bytes).map_err(|e| e.to_string())?;
        let after = OpcPackage::open(after_bytes).map_err(|e| e.to_string())?;
        let diffs = office_conformance::diff_packages(&before, &after);
        Ok(VisualDiffScore {
            ssim: if diffs.is_empty() { 1.0 } else { 0.0 },
            max_pixel_delta: if diffs.is_empty() { 0 } else { 255 },
            notes: Some(format!("{} part diffs", diffs.len())),
        })
    }
}

#[test]
fn real_ooxml_corpus_roundtrips_through_conformance_harness() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root from crates/office/conformance");

    let fixture_paths = [
        "crates/engines/pptx/pptx_engine/tests/corpus/generated/text-paragraphs.pptx",
        "crates/engines/pptx/pptx_engine/tests/corpus/generated/tables-builtin-styles.pptx",
        "crates/engines/pptx/pptx_engine/tests/corpus/generated/pictures-raster-formats.pptx",
        "crates/engines/pptx/pptx_engine/tests/corpus/generated/charts-basic.pptx",
        "crates/engines/docx/docx_engine/tests/fixtures/simple_test.docx",
        "crates/engines/docx/docx_engine/tests/fixtures/mutual-nda.docx",
        "crates/engines/docx/docx_engine/tests/fixtures/complex-msa.docx",
    ];

    let entries: Vec<CorpusEntry> = fixture_paths
        .iter()
        .map(|rel| {
            let full = repo_root.join(rel);
            let bytes =
                std::fs::read(&full).unwrap_or_else(|e| panic!("failed reading {rel}: {e}"));
            CorpusEntry {
                id: (*rel).to_owned(),
                bytes,
            }
        })
        .collect();

    let visual = ExactByteVisualHook;
    let report = run_corpus(&PassthroughOpcEngine, &entries, Some(&visual), None);
    for entry in &report.entries {
        assert!(
            entry.passed,
            "corpus entry {} failed: {:?} (violations: {:?})",
            entry.id, entry.error, entry.invariant_violations
        );
        assert_eq!(
            entry.visual_score.as_ref().map(|s| s.ssim),
            Some(1.0),
            "expected SSIM 1.0 for {}",
            entry.id
        );
    }
    assert!(report.all_passed());
}

fn edit_op_strategy() -> impl Strategy<Value = PassthroughEditOp> {
    prop_oneof![
        (any::<usize>(), "[A-Za-z0-9_]{1,8}").prop_map(|(pos_ratio, text)| {
            PassthroughEditOp::InsertXmlText {
                path: PartPath::parse("/doc/main.xml").expect("valid"),
                pos_ratio,
                text,
            }
        }),
        (any::<usize>(), "[A-Za-z0-9_]{1,8}").prop_map(|(pos_ratio, text)| {
            PassthroughEditOp::InsertXmlText {
                path: PartPath::parse("/doc/styles.xml").expect("valid"),
                pos_ratio,
                text,
            }
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_random_concurrent_edits_converge_under_all_merge_orders(
        peer_a_ops in prop::collection::vec(edit_op_strategy(), 1..6),
        peer_b_ops in prop::collection::vec(edit_op_strategy(), 1..6),
    ) {
        let bytes = synthetic_office_package();
        let report = verify_crdt_convergence(
            &PassthroughOpcEngine,
            &bytes,
            &peer_a_ops,
            &peer_b_ops,
        )
        .expect("random concurrent edits must converge identically");
        prop_assert_eq!(report.peer_count, 2);
        prop_assert_eq!(report.schedules_tested, 4);
    }
}
