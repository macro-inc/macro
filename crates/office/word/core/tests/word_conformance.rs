//! Standardized conformance, corpus, unified Lexical/Markdown round-trip, fault-injection,
//! and property-based CRDT convergence tests for [`word_core::WordEngine`] via
//! [`office_conformance`].

use std::path::PathBuf;

use loro::{ExportMode, LoroDoc, LoroValue};
use office_conformance::{
    CorpusEntry, FakeAssetStore, NoopScorecardHook, VisualDiffHook, VisualDiffScore,
    check_package_invariants, diff_packages, run_corpus, verify_crdt_convergence,
    verify_multi_peer_convergence, verify_noop_roundtrip, verify_surgical_edit,
};
use opc_core::{
    AssetError, ContentType, OfficeEngine, OpcError, OpcPackage, PartPath, RelSource, RelType,
    Relationships,
};
use proptest::prelude::*;
use word_core::{
    BlockId, DOCUMENT_CONTENT_TYPE, HeadingLevel, IMAGE_REL_TYPE, LexicalBlock,
    NUMBERING_CONTENT_TYPE, NUMBERING_REL_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE,
    TextFormatMask, WordEditOp, WordEngine, WordError,
};

const HEADER_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
const FOOTER_CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml";
const HEADER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header";
const FOOTER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer";

const UNTOUCHED_PARA_XML: &str = concat!(
    r#"<w:p w:rsidR="00AA1122"><w:pPr><w:jc w:val="both"/><w:spacing w:after="200"/></w:pPr>"#,
    r#"<w:r><w:rPr><w:b/><w:i/><w:u w:val="single"/><w:strike/></w:rPr>"#,
    r#"<w:t xml:space="preserve">Untouched rich paragraph</w:t></w:r></w:p>"#
);

const UNTOUCHED_TABLE_XML: &str = concat!(
    r#"<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/></w:tblPr>"#,
    r#"<w:tr><w:tc><w:p><w:r><w:t>Phase</w:t></w:r></w:p></w:tc>"#,
    r#"<w:tc><w:p><w:r><w:t>Owner</w:t></w:r></w:p></w:tc></w:tr>"#,
    r#"<w:tr><w:tc><w:p><w:r><w:t>Wave 2B</w:t></w:r></w:p></w:tc>"#,
    r#"<w:tc><w:p><w:r><w:t>Engine</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#
);

const UNTOUCHED_SDT_XML: &str = concat!(
    r#"<w:sdt><w:sdtPr><w:alias w:val="Summary"/></w:sdtPr>"#,
    r#"<w:sdtContent><w:p><w:r><w:t>Opaque SDT content</w:t></w:r></w:p></w:sdtContent></w:sdt>"#
);

/// Builds a rich synthetic `.docx` with styles, numbering, header, footer, embedded PNG image,
/// headings, formatted paragraphs, lists, table, horizontal rule, `<mc:AlternateContent>`,
/// `<w:sdt>`, and trailing `<w:sectPr>`.
fn synthetic_word_docx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();

    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let styles_path = PartPath::parse("/word/styles.xml").expect("valid");
    let numbering_path = PartPath::parse("/word/numbering.xml").expect("valid");
    let header_path = PartPath::parse("/word/header1.xml").expect("valid");
    let footer_path = PartPath::parse("/word/footer1.xml").expect("valid");
    let image_path = PartPath::parse("/word/media/image1.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid");

    let doc_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">"#,
            r#"<w:body>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Document Title</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:jc w:val="left"/></w:pPr><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>Editable first paragraph</w:t></w:r></w:p>"#,
            r#"{untouched_para}"#,
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Bullet item one</w:t></w:r></w:p>"#,
            r#"<w:p><mc:AlternateContent><mc:Choice Requires="wps"><w:r><w:t>Active Choice Text</w:t></w:r></mc:Choice>"#,
            r#"<mc:Fallback><w:r><w:t>Legacy Fallback Text</w:t></w:r></mc:Fallback></mc:AlternateContent></w:p>"#,
            r#"<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="1" w:color="auto"/></w:pBdr></w:pPr></w:p>"#,
            r#"<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Diagram" descr="Architecture Diagram"/><a:blip r:embed="rId5"/></wp:inline></w:drawing></w:r></w:p>"#,
            r#"{untouched_table}"#,
            r#"{untouched_sdt}"#,
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId3"/><w:footerReference w:type="default" r:id="rId4"/><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#,
            r#"</w:body></w:document>"#
        ),
        untouched_para = UNTOUCHED_PARA_XML,
        untouched_table = UNTOUCHED_TABLE_XML,
        untouched_sdt = UNTOUCHED_SDT_XML,
    );

    let styles_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:pPr><w:outlineLvl w:val="1"/></w:pPr></w:style>"#,
        r#"</w:styles>"#
    );

    let numbering_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>"#,
        r#"<w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#,
        r#"</w:numbering>"#
    );

    let header_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t>Confidential Header</w:t></w:r></w:p></w:hdr>"#
    );

    let footer_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:p><w:r><w:t>Page Footer</w:t></w:r></w:p></w:ftr>"#
    );

    pkg.write_part(
        doc_path.clone(),
        doc_xml.into_bytes(),
        Some(ContentType::parse(DOCUMENT_CONTENT_TYPE).expect("valid")),
    )
    .expect("doc");
    pkg.write_part(
        styles_path.clone(),
        styles_xml.as_bytes().to_vec(),
        Some(ContentType::parse(STYLES_CONTENT_TYPE).expect("valid")),
    )
    .expect("styles");
    pkg.write_part(
        numbering_path.clone(),
        numbering_xml.as_bytes().to_vec(),
        Some(ContentType::parse(NUMBERING_CONTENT_TYPE).expect("valid")),
    )
    .expect("numbering");
    pkg.write_part(
        header_path.clone(),
        header_xml.as_bytes().to_vec(),
        Some(ContentType::parse(HEADER_CT).expect("valid")),
    )
    .expect("header");
    pkg.write_part(
        footer_path.clone(),
        footer_xml.as_bytes().to_vec(),
        Some(ContentType::parse(FOOTER_CT).expect("valid")),
    )
    .expect("footer");
    pkg.write_part(
        image_path.clone(),
        vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4, 5, 6,
        ],
        None,
    )
    .expect("image");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &doc_path, None);
    pkg.set_rels(&pkg_rels);

    let mut doc_rels = Relationships::empty(RelSource::Part(doc_path));
    doc_rels.add_internal(
        RelType::parse(STYLES_REL_TYPE).expect("valid"),
        &styles_path,
        None,
    );
    doc_rels.add_internal(
        RelType::parse(NUMBERING_REL_TYPE).expect("valid"),
        &numbering_path,
        None,
    );
    doc_rels.add_internal(
        RelType::parse(HEADER_REL).expect("valid"),
        &header_path,
        None,
    );
    doc_rels.add_internal(
        RelType::parse(FOOTER_REL).expect("valid"),
        &footer_path,
        None,
    );
    doc_rels.add_internal(
        RelType::parse(IMAGE_REL_TYPE).expect("valid"),
        &image_path,
        None,
    );
    pkg.set_rels(&doc_rels);

    pkg.save().expect("save synthetic docx")
}

fn assert_no_inline_binaries(value: &LoroValue) {
    match value {
        LoroValue::Binary(_) => panic!("LoroDoc must never store LoroValue::Binary"),
        LoroValue::String(s) => {
            assert!(
                !s.starts_with("b64:"),
                "LoroDoc must never store b64: strings"
            );
        }
        LoroValue::List(items) => {
            for item in items.iter() {
                assert_no_inline_binaries(item);
            }
        }
        LoroValue::Map(map) => {
            for item in map.values() {
                assert_no_inline_binaries(item);
            }
        }
        _ => {}
    }
}

#[test]
fn synthetic_word_noop_roundtrip_projection_and_mc_fallback_skip() {
    let bytes = synthetic_word_docx();
    let report = verify_noop_roundtrip(&WordEngine, &bytes).expect("noop roundtrip");
    assert_eq!(report.identical_parts, report.part_count);
    assert_eq!(report.asset_puts, 1);
    assert_eq!(report.asset_gets, 1);

    let mut assets = FakeAssetStore::new();
    let doc = WordEngine.import(&bytes, &mut assets).expect("import");
    assert_no_inline_binaries(&doc.get_deep_value());

    let proj = WordEngine.project(&doc).expect("project");
    assert_eq!(proj.blocks.len(), 9);
    assert_eq!(proj.assets.len(), 1);
    assert_eq!(proj.assets[0].0.as_str(), "/word/media/image1.png");

    // Verify mc:Fallback was skipped while mc:Choice was retained.
    let plain = proj.plain_text();
    assert!(plain.contains("Active Choice Text"));
    assert!(!plain.contains("Legacy Fallback Text"));

    // Verify rich Lexical projection & JSON shape.
    assert!(matches!(
        proj.blocks[0].block,
        LexicalBlock::Heading {
            level: HeadingLevel::H1,
            ..
        }
    ));
    let LexicalBlock::Paragraph { ref runs } = proj.blocks[2].block else {
        panic!("expected paragraph at block 2");
    };
    assert_eq!(
        runs[0].format,
        TextFormatMask::BOLD
            | TextFormatMask::ITALIC
            | TextFormatMask::UNDERLINE
            | TextFormatMask::STRIKETHROUGH
    );
    assert!(matches!(
        proj.blocks[3].block,
        LexicalBlock::ListItem {
            ordered: false,
            indent: 0,
            ..
        }
    ));
    assert!(matches!(proj.blocks[5].block, LexicalBlock::HorizontalRule));
    assert!(matches!(
        proj.blocks[6].block,
        LexicalBlock::Image { ref alt, .. } if alt == "Architecture Diagram"
    ));
    assert!(matches!(proj.blocks[7].block, LexicalBlock::Table { .. }));
    assert!(matches!(
        proj.blocks[8].block,
        LexicalBlock::RawOpaque { ref tag, .. } if tag == "w:sdt"
    ));

    let lexical_json = proj.to_lexical_json();
    assert_eq!(lexical_json["root"]["type"], "root");
    assert_eq!(lexical_json["root"]["children"][0]["type"], "heading");
    assert_eq!(lexical_json["root"]["children"][0]["tag"], "h1");
}

#[test]
fn surgical_paragraph_edit_preserves_untouched_blocks_and_all_other_parts_byte_identically() {
    let bytes = synthetic_word_docx();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let edit = WordEditOp::ReplaceBlockText {
        block_id: BlockId::parse("b2").expect("valid"),
        text: "Surgically updated paragraph".to_owned(),
    };

    let report = verify_surgical_edit(&WordEngine, &bytes, &edit, std::slice::from_ref(&doc_path))
        .expect("surgical edit");
    assert_eq!(report.changed_parts, vec![doc_path.clone()]);
    // styles, numbering, header, footer, image, _rels/.rels, document.xml.rels, [Content_Types].xml
    assert_eq!(report.untouched_identical_parts, 8);

    // Verify untouched blocks inside document.xml stayed byte-identical via per-block RawGuard!
    let mut assets = FakeAssetStore::new();
    let doc = WordEngine.import(&bytes, &mut assets).expect("import");
    WordEngine
        .apply_edit(&doc, &edit, &mut assets)
        .expect("apply");
    let exported = WordEngine.export(&doc, &assets).expect("export");
    let pkg = OpcPackage::open(&exported).expect("open");
    let exported_xml =
        String::from_utf8(pkg.read_part(&doc_path).expect("read").into_owned()).expect("utf8");

    assert!(exported_xml.contains("Surgically updated paragraph"));
    assert!(exported_xml.contains(UNTOUCHED_PARA_XML));
    assert!(exported_xml.contains(UNTOUCHED_TABLE_XML));
    assert!(exported_xml.contains(UNTOUCHED_SDT_XML));
    assert!(exported_xml.contains(r#"<w:jc w:val="left"/>"#));
    assert!(exported_xml.contains(r#"<w:sz w:val="24"/>"#));
}

#[test]
fn surgical_heading_insert_delete_reorder_and_media_replace_preserve_invariants() {
    let bytes = synthetic_word_docx();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");

    // 1. SetHeadingLevel changes ONLY /word/document.xml.
    let set_heading = WordEditOp::SetHeadingLevel {
        block_id: BlockId::parse("b2").expect("valid"),
        level: Some(2),
    };
    let h_report = verify_surgical_edit(
        &WordEngine,
        &bytes,
        &set_heading,
        std::slice::from_ref(&doc_path),
    )
    .expect("surgical heading");
    assert_eq!(h_report.changed_parts, vec![doc_path.clone()]);

    // 2. InsertParagraph changes ONLY /word/document.xml and inserts before <w:sectPr>.
    let insert = WordEditOp::InsertParagraph {
        new_block_id: BlockId::parse("b_tail").expect("valid"),
        text: "Appended closing paragraph".to_owned(),
        heading_level: None,
        insert_at: None,
    };
    let ins_report = verify_surgical_edit(
        &WordEngine,
        &bytes,
        &insert,
        std::slice::from_ref(&doc_path),
    )
    .expect("surgical insert");
    assert_eq!(ins_report.changed_parts, vec![doc_path.clone()]);

    // 3. ReorderBlock changes ONLY /word/document.xml.
    let reorder = WordEditOp::ReorderBlock {
        block_id: BlockId::parse("b3").expect("valid"),
        to_index: 0,
    };
    let re_report = verify_surgical_edit(
        &WordEngine,
        &bytes,
        &reorder,
        std::slice::from_ref(&doc_path),
    )
    .expect("surgical reorder");
    assert_eq!(re_report.changed_parts, vec![doc_path.clone()]);

    // 4. DeleteBlock changes ONLY /word/document.xml.
    let delete = WordEditOp::DeleteBlock {
        block_id: BlockId::parse("b4").expect("valid"),
    };
    let del_report = verify_surgical_edit(
        &WordEngine,
        &bytes,
        &delete,
        std::slice::from_ref(&doc_path),
    )
    .expect("surgical delete");
    assert_eq!(del_report.changed_parts, vec![doc_path]);

    // 5. ReplaceMediaAsset (same content type) changes ONLY /word/media/image1.png!
    let image_path = PartPath::parse("/word/media/image1.png").expect("valid");
    let replace_media = WordEditOp::ReplaceMediaAsset {
        part_path: image_path.clone(),
        bytes: vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 99, 98, 97],
        content_type: ContentType::parse("image/png").expect("valid"),
    };
    let media_report = verify_surgical_edit(
        &WordEngine,
        &bytes,
        &replace_media,
        std::slice::from_ref(&image_path),
    )
    .expect("surgical media replace");
    assert_eq!(media_report.changed_parts, vec![image_path]);
}

#[test]
fn unified_markdown_to_docx_roundtrip_and_lexical_json_consistency() {
    let md = "\
# Unified Architecture

Paragraph with **bold**, *italic*, ~~deleted~~, `inline_code`, and [Macro Docs](https://docs.macro.com).

## Highlights

- Bullet one
  - Nested bullet
1. Numbered step

> Word and Markdown share one Lexical model.

```rust
let engine = WordEngine::new();
```

| Layer | Crate |
| --- | --- |
| Layer 2 | opc_core |
| Layer 3 | word_core |

---";

    let doc = WordEngine::from_markdown(md).expect("from_markdown");
    assert_no_inline_binaries(&doc.get_deep_value());

    let proj_before = WordEngine.project(&doc).expect("project before export");
    let assets = FakeAssetStore::new();
    let docx_bytes = WordEngine.export(&doc, &assets).expect("export docx");

    // Verify exported .docx passes all ECMA-376 OPC invariants!
    let _pkg = check_package_invariants(&docx_bytes, "markdown_export").expect("valid docx");

    // Re-import the exported .docx and verify Lexical JSON & Markdown round-trip cleanly!
    let mut reimport_assets = FakeAssetStore::new();
    let reimported_doc = WordEngine
        .import(&docx_bytes, &mut reimport_assets)
        .expect("reimport");
    let proj_after = WordEngine
        .project(&reimported_doc)
        .expect("project after reimport");

    assert_eq!(proj_after.blocks.len(), proj_before.blocks.len());
    assert_eq!(proj_after.plain_text(), proj_before.plain_text());

    // Exact inline formatting and block markdown round-trip without mark bleed.
    let md_before = proj_before.to_markdown();
    let md_after = proj_after.to_markdown();
    assert_eq!(md_before, md);
    assert_eq!(md_after, md.replace("```rust\n", "```\n"));

    let json_after = proj_after.to_lexical_json();
    assert_eq!(json_after["root"]["type"], "root");
    let children = json_after["root"]["children"].as_array().expect("children");
    assert_eq!(children[0]["type"], "heading");
    assert_eq!(children[0]["tag"], "h1");
    // Verify link and exact format bitmasks survived .docx export -> reimport with zero bleed!
    let para_children = children[1]["children"].as_array().expect("para children");
    assert!(
        para_children
            .iter()
            .any(|node| node["type"] == "text" && node["format"] == 1 && node["text"] == "bold")
    );
    assert!(
        para_children
            .iter()
            .any(|node| node["type"] == "text" && node["format"] == 2 && node["text"] == "italic")
    );
    assert!(
        para_children
            .iter()
            .any(|node| node["type"] == "text" && node["format"] == 4 && node["text"] == "deleted")
    );
    assert!(para_children.iter().any(|node| node["type"] == "text"
        && node["format"] == 16
        && node["text"] == "inline_code"));
    assert!(
        para_children
            .iter()
            .any(|node| node["type"] == "link" && node["url"] == "https://docs.macro.com")
    );
}

#[test]
fn asset_integrity_fault_injection_blocks_corrupted_or_missing_blobs() {
    let bytes = synthetic_word_docx();
    let mut assets = FakeAssetStore::new();
    let doc = WordEngine.import(&bytes, &mut assets).expect("import");

    let proj = WordEngine.project(&doc).expect("project");
    let (_, desc) = &proj.assets[0];

    let mut corrupted = assets.clone();
    assert!(corrupted.corrupt_blob(&desc.blob_ref, vec![0; desc.byte_len as usize]));
    assert!(matches!(
        WordEngine.export(&doc, &corrupted),
        Err(WordError::Opc(OpcError::Asset(
            AssetError::HashMismatch { .. }
        )))
    ));

    let mut missing = assets;
    assert!(missing.delete_blob(&desc.blob_ref));
    assert!(matches!(
        WordEngine.export(&doc, &missing),
        Err(WordError::Opc(OpcError::Asset(AssetError::NotFound(_))))
    ));
}

#[test]
fn three_peer_concurrent_character_typing_and_structural_edits_converge() {
    let bytes = synthetic_word_docx();
    let b1 = BlockId::parse("b1").expect("valid");
    let b2 = BlockId::parse("b2").expect("valid");
    let b3 = BlockId::parse("b3").expect("valid");

    let peer_a = vec![
        WordEditOp::InsertText {
            block_id: b2.clone(),
            char_offset: 0,
            text: "[A] ".to_owned(),
        },
        WordEditOp::InsertParagraph {
            new_block_id: BlockId::parse("pa_1").expect("valid"),
            text: "Peer A paragraph".to_owned(),
            heading_level: Some(3),
            insert_at: Some(2),
        },
    ];
    let peer_b = vec![
        WordEditOp::InsertText {
            block_id: b2.clone(),
            char_offset: 24,
            text: " [B]".to_owned(),
        },
        WordEditOp::SetHeadingLevel {
            block_id: b1,
            level: Some(2),
        },
    ];
    let peer_c = vec![
        WordEditOp::InsertText {
            block_id: b2.clone(),
            char_offset: 9,
            text: "C-".to_owned(),
        },
        WordEditOp::ReorderBlock {
            block_id: b3,
            to_index: 0,
        },
    ];

    let report = verify_multi_peer_convergence(&WordEngine, &bytes, &[&peer_a, &peer_b, &peer_c])
        .expect("3-peer convergence");
    assert_eq!(report.peer_count, 3);
    assert_eq!(report.schedules_tested, 4);

    // Independently verify all three peers' keystrokes survived merge!
    let mut assets = FakeAssetStore::new();
    let base = WordEngine.import(&bytes, &mut assets).expect("import");
    let snap = base.export(ExportMode::Snapshot).expect("snapshot");

    let mut updates = Vec::new();
    for (idx, ops) in [&peer_a, &peer_b, &peer_c].iter().enumerate() {
        let p = LoroDoc::new();
        p.set_peer_id((idx as u64) + 1).expect("peer id");
        p.import(&snap).expect("import snap");
        let vv = p.oplog_vv();
        for op in *ops {
            WordEngine.apply_edit(&p, op, &mut assets).expect("apply");
        }
        updates.push(p.export(ExportMode::updates(&vv)).expect("export updates"));
    }

    let merged = LoroDoc::new();
    merged.set_peer_id(99).expect("peer id");
    merged.import(&snap).expect("snap");
    for upd in &updates {
        merged.import(upd).expect("merge");
    }
    let proj = WordEngine.project(&merged).expect("project");
    let merged_text = proj.block(&b2).expect("b2").block.plain_text();
    assert!(merged_text.contains("[A] "), "missing A: {merged_text}");
    assert!(merged_text.contains(" [B]"), "missing B: {merged_text}");
    assert!(merged_text.contains("C-"), "missing C: {merged_text}");
}

#[test]
fn concurrent_delete_block_does_not_resurrect_on_peer_text_edit() {
    let bytes = synthetic_word_docx();
    let b2 = BlockId::parse("b2").expect("valid");
    let b3 = BlockId::parse("b3").expect("valid");

    let peer_a = vec![WordEditOp::DeleteBlock {
        block_id: b3.clone(),
    }];
    let peer_b = vec![
        WordEditOp::InsertText {
            block_id: b2,
            char_offset: 0,
            text: "Live: ".to_owned(),
        },
        WordEditOp::InsertText {
            block_id: b3.clone(),
            char_offset: 0,
            text: "Ghost: ".to_owned(),
        },
    ];
    let peer_c = vec![WordEditOp::InsertParagraph {
        new_block_id: BlockId::parse("pc_1").expect("valid"),
        text: "Added by C".to_owned(),
        heading_level: None,
        insert_at: Some(1),
    }];

    let report = verify_multi_peer_convergence(&WordEngine, &bytes, &[&peer_a, &peer_b, &peer_c])
        .expect("delete + concurrent edit must converge without resurrection");
    assert_eq!(report.peer_count, 3);
    assert_eq!(report.schedules_tested, 4);

    let mut assets = FakeAssetStore::new();
    let base = WordEngine.import(&bytes, &mut assets).expect("import");
    let snap = base.export(ExportMode::Snapshot).expect("snapshot");

    let pa = LoroDoc::new();
    pa.set_peer_id(1).expect("peer");
    pa.import(&snap).expect("snap");
    let vv_a = pa.oplog_vv();
    for op in &peer_a {
        WordEngine.apply_edit(&pa, op, &mut assets).expect("a");
    }
    let ua = pa.export(ExportMode::updates(&vv_a)).expect("ua");

    let pb = LoroDoc::new();
    pb.set_peer_id(2).expect("peer");
    pb.import(&snap).expect("snap");
    let vv_b = pb.oplog_vv();
    for op in &peer_b {
        WordEngine.apply_edit(&pb, op, &mut assets).expect("b");
    }
    let ub = pb.export(ExportMode::updates(&vv_b)).expect("ub");

    let merged = LoroDoc::new();
    merged.set_peer_id(3).expect("peer");
    merged.import(&snap).expect("snap");
    merged.import(&ub).expect("import b");
    merged.import(&ua).expect("import a");
    let proj = WordEngine.project(&merged).expect("project");
    assert!(
        proj.block(&b3).is_none(),
        "deleted block must never resurrect"
    );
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
        let diffs = diff_packages(&before, &after);
        Ok(VisualDiffScore {
            ssim: if diffs.is_empty() { 1.0 } else { 0.0 },
            max_pixel_delta: if diffs.is_empty() { 0 } else { 255 },
            notes: Some(format!("{} part diffs", diffs.len())),
        })
    }
}

fn collect_docx_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed reading corpus dir {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_docx_files(&path, out);
        } else if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
        {
            out.push(path);
        }
    }
}

#[test]
fn real_docx_corpus_noop_roundtrip_zero_inline_binaries_and_surgical_edits() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root from crates/office/word/core");

    let corpus_dir = repo_root.join("crates/engines/docx/docx_engine/tests");
    let mut files = Vec::new();
    collect_docx_files(&corpus_dir, &mut files);
    files.sort();
    assert!(
        files.len() >= 4,
        "expected >= 4 real .docx corpus fixtures under {}, found {}",
        corpus_dir.display(),
        files.len()
    );

    let mut entries: Vec<CorpusEntry> = files
        .iter()
        .map(|path| {
            let rel = path
                .strip_prefix(&corpus_dir)
                .unwrap_or(path)
                .display()
                .to_string();
            let bytes = std::fs::read(path)
                .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
            CorpusEntry { id: rel, bytes }
        })
        .collect();

    entries.push(CorpusEntry {
        id: "synthetic/rich_word.docx".to_owned(),
        bytes: synthetic_word_docx(),
    });

    let visual = ExactByteVisualHook;
    let mut scorecard = NoopScorecardHook;
    let report = run_corpus(&WordEngine, &entries, Some(&visual), Some(&mut scorecard));

    assert_eq!(report.total, entries.len());
    assert_eq!(
        report.failed,
        0,
        "corpus failures: {:#?}",
        report
            .entries
            .iter()
            .filter(|r| !r.passed)
            .collect::<Vec<_>>()
    );
    assert!(report.all_passed());

    // Confirm zero inline binaries / b64: in LoroDoc AND clean surgical edit on every real .docx!
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    for entry in &entries {
        let mut assets = FakeAssetStore::new();
        let doc = WordEngine
            .import(&entry.bytes, &mut assets)
            .unwrap_or_else(|e| panic!("import {} failed: {e}", entry.id));
        assert_no_inline_binaries(&doc.get_deep_value());

        let proj = WordEngine
            .project(&doc)
            .unwrap_or_else(|e| panic!("project {} failed: {e}", entry.id));
        assert!(!proj.blocks.is_empty(), "{} produced zero blocks", entry.id);

        let target_block = proj
            .blocks
            .iter()
            .find(|b| {
                matches!(
                    b.block,
                    LexicalBlock::Paragraph { .. } | LexicalBlock::Heading { .. }
                )
            })
            .unwrap_or_else(|| panic!("{} has no editable paragraph/heading", entry.id));

        let edit = WordEditOp::ReplaceBlockText {
            block_id: target_block.block_id.clone(),
            text: "Surgical Corpus Edit Verification".to_owned(),
        };
        let surgical = verify_surgical_edit(
            &WordEngine,
            &entry.bytes,
            &edit,
            std::slice::from_ref(&doc_path),
        )
        .unwrap_or_else(|e| panic!("surgical edit on {} failed: {e}", entry.id));
        assert_eq!(surgical.changed_parts, vec![doc_path.clone()]);
    }
}

#[derive(Clone, Debug)]
enum FuzzStep {
    InsertText {
        block_idx: usize,
        offset_frac: usize,
        text: String,
    },
    DeleteText {
        block_idx: usize,
        offset_frac: usize,
        len: usize,
    },
    SetHeading {
        block_idx: usize,
        level: Option<u8>,
    },
    InsertPara {
        suffix: u16,
        text: String,
        heading: Option<u8>,
        pos_frac: usize,
    },
    Reorder {
        block_idx: usize,
        to_frac: usize,
    },
    Delete {
        block_idx: usize,
    },
}

fn fuzz_step_strategy() -> impl Strategy<Value = FuzzStep> {
    prop_oneof![
        (0usize..4, 0usize..20, "[a-zA-Z0-9 <&>'\"]{1,8}").prop_map(
            |(block_idx, offset_frac, text)| FuzzStep::InsertText {
                block_idx,
                offset_frac,
                text,
            }
        ),
        (0usize..4, 0usize..12, 1usize..4).prop_map(|(block_idx, offset_frac, len)| {
            FuzzStep::DeleteText {
                block_idx,
                offset_frac,
                len,
            }
        }),
        (0usize..4, prop_oneof![Just(None), (1u8..=6).prop_map(Some)])
            .prop_map(|(block_idx, level)| FuzzStep::SetHeading { block_idx, level }),
        (
            1u16..10_000,
            "[a-zA-Z0-9 !?]{1,10}",
            prop_oneof![Just(None), (1u8..=4).prop_map(Some)],
            0usize..8,
        )
            .prop_map(|(suffix, text, heading, pos_frac)| FuzzStep::InsertPara {
                suffix,
                text,
                heading,
                pos_frac,
            }),
        (0usize..4, 0usize..4)
            .prop_map(|(block_idx, to_frac)| FuzzStep::Reorder { block_idx, to_frac }),
        (0usize..4).prop_map(|block_idx| FuzzStep::Delete { block_idx }),
    ]
}

fn materialize_peer_ops(base_bytes: &[u8], peer_tag: &str, steps: &[FuzzStep]) -> Vec<WordEditOp> {
    let mut assets = FakeAssetStore::new();
    let doc = WordEngine.import(base_bytes, &mut assets).expect("import");
    let mut ops = Vec::new();
    let mut insert_counter: usize = 0;

    for step in steps {
        let proj = WordEngine.project(&doc).expect("project");
        let editable: Vec<_> = proj
            .blocks
            .iter()
            .filter(|b| {
                matches!(
                    b.block,
                    LexicalBlock::Paragraph { .. }
                        | LexicalBlock::Heading { .. }
                        | LexicalBlock::ListItem { .. }
                )
            })
            .collect();

        let maybe_op = match step {
            FuzzStep::InsertText {
                block_idx,
                offset_frac,
                text,
            } => {
                if editable.is_empty() {
                    None
                } else {
                    let target = editable[*block_idx % editable.len()];
                    let char_len = target.block.plain_text().chars().count();
                    let char_offset = *offset_frac % (char_len + 1);
                    Some(WordEditOp::InsertText {
                        block_id: target.block_id.clone(),
                        char_offset,
                        text: text.clone(),
                    })
                }
            }
            FuzzStep::DeleteText {
                block_idx,
                offset_frac,
                len,
            } => {
                if editable.is_empty() {
                    None
                } else {
                    let target = editable[*block_idx % editable.len()];
                    let char_len = target.block.plain_text().chars().count();
                    if char_len == 0 {
                        None
                    } else {
                        let start = *offset_frac % char_len;
                        let del_len = (*len).min(char_len - start);
                        Some(WordEditOp::DeleteText {
                            block_id: target.block_id.clone(),
                            char_offset: start,
                            len: del_len,
                        })
                    }
                }
            }
            FuzzStep::SetHeading { block_idx, level } => {
                if editable.is_empty() {
                    None
                } else {
                    let target = editable[*block_idx % editable.len()];
                    Some(WordEditOp::SetHeadingLevel {
                        block_id: target.block_id.clone(),
                        level: *level,
                    })
                }
            }
            FuzzStep::InsertPara {
                suffix,
                text,
                heading,
                pos_frac,
            } => {
                insert_counter += 1;
                let id = BlockId::parse(&format!("{peer_tag}_{insert_counter}_{suffix}"))
                    .expect("valid id");
                let pos = *pos_frac % (proj.blocks.len() + 1);
                Some(WordEditOp::InsertParagraph {
                    new_block_id: id,
                    text: text.clone(),
                    heading_level: *heading,
                    insert_at: Some(pos),
                })
            }
            FuzzStep::Reorder { block_idx, to_frac } => {
                if proj.blocks.len() < 2 {
                    None
                } else {
                    let target = &proj.blocks[*block_idx % proj.blocks.len()];
                    let to_index = *to_frac % proj.blocks.len();
                    Some(WordEditOp::ReorderBlock {
                        block_id: target.block_id.clone(),
                        to_index,
                    })
                }
            }
            FuzzStep::Delete { block_idx } => {
                if proj.blocks.len() <= 2 {
                    None
                } else {
                    let target = &proj.blocks[*block_idx % proj.blocks.len()];
                    Some(WordEditOp::DeleteBlock {
                        block_id: target.block_id.clone(),
                    })
                }
            }
        };

        if let Some(op) = maybe_op
            && WordEngine.apply_edit(&doc, &op, &mut assets).is_ok()
        {
            ops.push(op);
        }
    }

    ops
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn proptest_concurrent_word_edits_always_converge_to_valid_docx(
        peer_a_steps in proptest::collection::vec(fuzz_step_strategy(), 1..6),
        peer_b_steps in proptest::collection::vec(fuzz_step_strategy(), 1..6),
    ) {
        let base_bytes = synthetic_word_docx();
        let peer_a_ops = materialize_peer_ops(&base_bytes, "pa", &peer_a_steps);
        let peer_b_ops = materialize_peer_ops(&base_bytes, "pb", &peer_b_steps);

        let report = verify_crdt_convergence(&WordEngine, &base_bytes, &peer_a_ops, &peer_b_ops)
            .expect("proptest concurrent edits must converge and produce valid OPC archive");
        prop_assert_eq!(report.peer_count, 2);
        prop_assert_eq!(report.schedules_tested, 4);
    }
}
