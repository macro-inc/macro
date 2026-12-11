use office_conformance::FakeAssetStore;
use opc_core::{ContentType, OfficeEngine, PartPath};

use super::WordEditOp;
use crate::WordEngine;
use crate::error::WordError;
use crate::lexical::LexicalBlock;
use crate::types::{BlockId, HeadingLevel};

#[test]
fn unicode_character_insert_delete_and_bounds_checking() {
    let doc = WordEngine::from_markdown("Hello 🌍 world").expect("from_markdown");
    let mut assets = FakeAssetStore::new();
    let b1 = BlockId::parse("b1").expect("valid");

    // Insert after the 4-byte emoji (Unicode scalar offset 7 = "Hello 🌍").
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::InsertText {
                block_id: b1.clone(),
                char_offset: 7,
                text: " wide".to_owned(),
            },
            &mut assets,
        )
        .expect("insert");
    let proj = WordEngine.project(&doc).expect("project");
    assert_eq!(proj.plain_text(), "Hello 🌍 wide world");

    // Delete " wide" (5 Unicode scalars starting at offset 7).
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::DeleteText {
                block_id: b1.clone(),
                char_offset: 7,
                len: 5,
            },
            &mut assets,
        )
        .expect("delete");
    let proj2 = WordEngine.project(&doc).expect("project");
    assert_eq!(proj2.plain_text(), "Hello 🌍 world");

    // Out-of-bounds offset and overflow are rejected cleanly.
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::InsertText {
                block_id: b1.clone(),
                char_offset: 999,
                text: "x".to_owned(),
            },
            &mut assets,
        ),
        Err(WordError::CharOffsetOutOfBounds { .. })
    ));
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::DeleteText {
                block_id: b1,
                char_offset: 1,
                len: usize::MAX,
            },
            &mut assets,
        ),
        Err(WordError::CharOffsetOutOfBounds { .. })
    ));
}

#[test]
fn heading_insert_delete_reorder_and_error_cases() {
    let doc = WordEngine::from_markdown("Alpha\n\nBeta\n\n---").expect("from_markdown");
    let mut assets = FakeAssetStore::new();
    let b1 = BlockId::parse("b1").expect("valid");
    let b2 = BlockId::parse("b2").expect("valid");
    let b3 = BlockId::parse("b3").expect("valid");

    // Invalid heading level rejected.
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::SetHeadingLevel {
                block_id: b1.clone(),
                level: Some(7),
            },
            &mut assets,
        ),
        Err(WordError::InvalidHeadingLevel(7))
    ));

    // Unsupported block kind (HorizontalRule) rejects text & heading edits.
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::SetHeadingLevel {
                block_id: b3.clone(),
                level: Some(1),
            },
            &mut assets,
        ),
        Err(WordError::UnsupportedBlockOperation { .. })
    ));

    // Promote b1 to Heading 2, then demote back to Paragraph.
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::SetHeadingLevel {
                block_id: b1.clone(),
                level: Some(2),
            },
            &mut assets,
        )
        .expect("promote");
    let proj = WordEngine.project(&doc).expect("project");
    assert!(matches!(
        proj.block(&b1).expect("b1").block,
        LexicalBlock::Heading {
            level: HeadingLevel::H2,
            ..
        }
    ));

    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::SetHeadingLevel {
                block_id: b1.clone(),
                level: None,
            },
            &mut assets,
        )
        .expect("demote");
    let proj = WordEngine.project(&doc).expect("project");
    assert!(matches!(
        proj.block(&b1).expect("b1").block,
        LexicalBlock::Paragraph { .. }
    ));

    // InsertParagraph rejects duplicate id and out-of-bounds index.
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::InsertParagraph {
                new_block_id: b1.clone(),
                text: "Dup".to_owned(),
                heading_level: None,
                insert_at: None,
            },
            &mut assets,
        ),
        Err(WordError::DuplicateBlockId(_))
    ));
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::InsertParagraph {
                new_block_id: BlockId::parse("b99").expect("valid"),
                text: "OOB".to_owned(),
                heading_level: None,
                insert_at: Some(99),
            },
            &mut assets,
        ),
        Err(WordError::BlockIndexOutOfBounds { .. })
    ));

    // Insert new heading at index 1, reorder b2 to index 0, delete b3.
    let b_new = BlockId::parse("b_new").expect("valid");
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::InsertParagraph {
                new_block_id: b_new.clone(),
                text: "Inserted Heading".to_owned(),
                heading_level: Some(3),
                insert_at: Some(1),
            },
            &mut assets,
        )
        .expect("insert");
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::ReorderBlock {
                block_id: b2.clone(),
                to_index: 0,
            },
            &mut assets,
        )
        .expect("reorder");
    WordEngine
        .apply_edit(&doc, &WordEditOp::DeleteBlock { block_id: b3 }, &mut assets)
        .expect("delete");

    let proj = WordEngine.project(&doc).expect("project");
    let ids: Vec<&str> = proj.blocks.iter().map(|b| b.block_id.as_str()).collect();
    assert_eq!(ids, vec!["b2", "b1", "b_new"]);

    // Missing asset returns AssetNotFound.
    assert!(matches!(
        WordEngine.apply_edit(
            &doc,
            &WordEditOp::ReplaceMediaAsset {
                part_path: PartPath::parse("/word/media/missing.png").expect("valid"),
                bytes: vec![1, 2, 3],
                content_type: ContentType::parse("image/png").expect("valid"),
            },
            &mut assets,
        ),
        Err(WordError::AssetNotFound(_))
    ));
}

#[test]
fn demoting_custom_heading_quote_code_and_deep_ordered_lists_and_rpr_edit_roundtrip() {
    // Regression for Findings #2, #5, #6 (deep ordered lists indent >= 3).
    use opc_core::{OpcPackage, RelSource, RelType, Relationships};

    use crate::types::{
        DOCUMENT_CONTENT_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE, TextFormatMask,
    };

    // 1. Custom heading style + Quote + CodeBlock + bold-prefixed paragraph in a .docx.
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let styles_path = PartPath::parse("/word/styles.xml").expect("valid");
    let doc_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:body>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="CustomH3"/></w:pPr><w:r><w:t>Custom Heading</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:t>Quoted line</w:t></w:r></w:p>"#,
        r#"<w:p><w:pPr><w:pStyle w:val="Code"/></w:pPr><w:r><w:t>let a = 1;</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:b/><w:sz w:val="24"/></w:rPr><w:t>Note:</w:t></w:r><w:r><w:t xml:space="preserve"> plain body</w:t></w:r></w:p>"#,
        r#"</w:body></w:document>"#
    );
    let styles_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:styleId="CustomH3"><w:name w:val="Heading 3"/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>"#,
        r#"<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="Code"/></w:style>"#,
        r#"</w:styles>"#
    );
    pkg.write_part(
        doc_path.clone(),
        doc_xml.as_bytes().to_vec(),
        Some(ContentType::parse(DOCUMENT_CONTENT_TYPE).expect("valid")),
    )
    .expect("doc");
    pkg.write_part(
        styles_path.clone(),
        styles_xml.as_bytes().to_vec(),
        Some(ContentType::parse(STYLES_CONTENT_TYPE).expect("valid")),
    )
    .expect("styles");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &doc_path, None);
    pkg.set_rels(&pkg_rels);
    let mut doc_rels = Relationships::empty(RelSource::Part(doc_path));
    doc_rels.add_internal(
        RelType::parse(STYLES_REL_TYPE).expect("valid"),
        &styles_path,
        None,
    );
    pkg.set_rels(&doc_rels);
    let docx = pkg.save().expect("save");

    let mut assets = FakeAssetStore::new();
    let doc = WordEngine.import(&docx, &mut assets).expect("import");

    for id in ["b1", "b2", "b3"] {
        WordEngine
            .apply_edit(
                &doc,
                &WordEditOp::SetHeadingLevel {
                    block_id: BlockId::parse(id).expect("valid"),
                    level: None,
                },
                &mut assets,
            )
            .expect("demote");
    }
    // Edit b4 ("Note: plain body") — plain body must NOT become bold!
    WordEngine
        .apply_edit(
            &doc,
            &WordEditOp::InsertText {
                block_id: BlockId::parse("b4").expect("valid"),
                char_offset: 16,
                text: "!".to_owned(),
            },
            &mut assets,
        )
        .expect("edit b4");

    let exported = WordEngine.export(&doc, &assets).expect("export");
    let mut assets2 = FakeAssetStore::new();
    let reimported = WordEngine
        .import(&exported, &mut assets2)
        .expect("reimport");
    let proj = WordEngine.project(&reimported).expect("project");

    for idx in 0..3 {
        assert!(
            matches!(proj.blocks[idx].block, LexicalBlock::Paragraph { .. }),
            "block {idx} should stay Paragraph after demote + export + reimport, got {:?}",
            proj.blocks[idx].block
        );
    }
    let LexicalBlock::Paragraph { ref runs } = proj.blocks[3].block else {
        panic!("expected paragraph at b4");
    };
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "Note:");
    assert_eq!(runs[0].format, TextFormatMask::BOLD);
    assert_eq!(runs[1].text, " plain body!");
    assert_eq!(runs[1].format, TextFormatMask::NONE);

    // 2. ReplaceBlockText on a bold paragraph does NOT leak bold on export + reimport.
    WordEngine
        .apply_edit(
            &reimported,
            &WordEditOp::ReplaceBlockText {
                block_id: BlockId::parse("b4").expect("valid"),
                text: "Plain replacement".to_owned(),
            },
            &mut assets2,
        )
        .expect("replace");
    let exported2 = WordEngine.export(&reimported, &assets2).expect("export2");
    let mut assets3 = FakeAssetStore::new();
    let reimported2 = WordEngine
        .import(&exported2, &mut assets3)
        .expect("reimport2");
    let proj2 = WordEngine.project(&reimported2).expect("project2");
    let LexicalBlock::Paragraph { ref runs } = proj2.blocks[3].block else {
        panic!("expected paragraph");
    };
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].text, "Plain replacement");
    assert_eq!(runs[0].format, TextFormatMask::NONE);

    // 3. Ordered list at indent 4 (8 leading spaces) round-trips as ordered (Finding #6).
    let deep_md = "1. Top\n        1. Level four";
    let md_doc = WordEngine::from_markdown(deep_md).expect("from_markdown");
    let md_docx = WordEngine
        .export(&md_doc, &FakeAssetStore::new())
        .expect("export");
    let mut md_assets = FakeAssetStore::new();
    let md_re = WordEngine
        .import(&md_docx, &mut md_assets)
        .expect("reimport");
    let md_proj = WordEngine.project(&md_re).expect("project");
    assert!(matches!(
        md_proj.blocks[1].block,
        LexicalBlock::ListItem {
            ordered: true,
            indent: 4,
            ..
        }
    ));
}
