use loro::LoroValue;
use office_conformance::FakeAssetStore;
use opc_core::{
    ContentType, OfficeEngine, OpcPackage, PartPath, RelSource, RelType, Relationships,
};

use crate::error::SlidesError;
use crate::types::{
    PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE, ShapeId, SlideId,
};
use crate::{SlideEditOp, SlidesEngine};

fn minimal_pptx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let media_path = PartPath::parse("/ppt/media/logo.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid");

    let pres_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst>"#,
        r#"</p:presentation>"#
    );
    let slide1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Hello</a:t></a:r></a:p></p:txBody>"#,
        r#"</p:sp></p:spTree></p:cSld></p:sld>"#
    );

    pkg.write_part(
        pres_path.clone(),
        pres_xml.as_bytes().to_vec(),
        Some(ContentType::parse(PRESENTATION_CONTENT_TYPE).expect("valid")),
    )
    .expect("pres");
    pkg.write_part(
        slide1_path.clone(),
        slide1_xml.as_bytes().to_vec(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("valid")),
    )
    .expect("slide1");
    pkg.write_part(
        media_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
        None,
    )
    .expect("media");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &pres_path, None);
    pkg.set_rels(&pkg_rels);

    let mut pres_rels = Relationships::empty(RelSource::Part(pres_path));
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide1_path,
        None,
    );
    pkg.set_rels(&pres_rels);

    let mut slide_rels = Relationships::empty(RelSource::Part(slide1_path));
    slide_rels.add_internal(
        RelType::parse("http://schemas.openxmlformats.org/officeDocument/2006/relationships/image")
            .expect("valid"),
        &media_path,
        None,
    );
    pkg.set_rels(&slide_rels);

    pkg.save().expect("save")
}

fn assert_no_inline_binaries(value: &LoroValue) {
    match value {
        LoroValue::Binary(_) => panic!("LoroDoc must never contain LoroValue::Binary"),
        LoroValue::String(s) => {
            assert!(
                !s.starts_with("b64:"),
                "LoroDoc must never contain b64: payloads, found: {}",
                &s[..s.len().min(32)]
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
fn rejects_non_presentation_package() {
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    pkg.write_part(
        doc_path.clone(),
        b"<w:document/>".to_vec(),
        Some(
            ContentType::parse(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
            )
            .expect("valid"),
        ),
    )
    .expect("write");
    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &doc_path, None);
    pkg.set_rels(&pkg_rels);

    let bytes = pkg.save().expect("save");
    let mut assets = FakeAssetStore::new();
    let err = SlidesEngine
        .import(&bytes, &mut assets)
        .expect_err("docx must be rejected by SlidesEngine");
    assert!(matches!(err, SlidesError::NotPresentation { .. }));
}

#[test]
fn loro_doc_contains_zero_binaries_or_base64() {
    let bytes = minimal_pptx();
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");
    assert_eq!(assets.put_count(), 1);
    assert_no_inline_binaries(&doc.get_deep_value());
}

#[test]
fn unicode_insert_delete_and_error_guards() {
    let bytes = minimal_pptx();
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");

    let s1 = SlideId::parse("256").expect("valid");
    let sh2 = ShapeId::parse("2").expect("valid");

    // Insert multi-byte Unicode emoji at offset 5 (after "Hello").
    SlidesEngine
        .apply_edit(
            &doc,
            &SlideEditOp::InsertText {
                slide_id: s1.clone(),
                shape_id: sh2.clone(),
                paragraph_index: 0,
                char_offset: 5,
                text: " 🚀 café".to_owned(),
            },
            &mut assets,
        )
        .expect("insert unicode");

    let proj = SlidesEngine.project(&doc).expect("project");
    assert_eq!(proj.plain_text(), "Hello 🚀 café");

    // Delete "🚀 " (2 Unicode scalars at offset 6).
    SlidesEngine
        .apply_edit(
            &doc,
            &SlideEditOp::DeleteText {
                slide_id: s1.clone(),
                shape_id: sh2.clone(),
                paragraph_index: 0,
                char_offset: 6,
                len: 2,
            },
            &mut assets,
        )
        .expect("delete unicode");
    let proj = SlidesEngine.project(&doc).expect("project");
    assert_eq!(proj.plain_text(), "Hello café");

    // Out-of-bounds and missing-target error guards.
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::DeleteSlide {
                slide_id: SlideId::parse("999").expect("valid"),
            },
            &mut assets,
        ),
        Err(SlidesError::SlideNotFound(_))
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::DuplicateSlide {
                source_slide_id: s1.clone(),
                new_slide_id: s1.clone(),
                insert_at: None,
            },
            &mut assets,
        ),
        Err(SlidesError::DuplicateSlideId(_))
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::InsertText {
                slide_id: s1.clone(),
                shape_id: ShapeId::parse("404").expect("valid"),
                paragraph_index: 0,
                char_offset: 0,
                text: "x".to_owned(),
            },
            &mut assets,
        ),
        Err(SlidesError::ShapeNotFound { .. })
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::InsertText {
                slide_id: s1.clone(),
                shape_id: sh2.clone(),
                paragraph_index: 5,
                char_offset: 0,
                text: "x".to_owned(),
            },
            &mut assets,
        ),
        Err(SlidesError::ParagraphOutOfBounds { .. })
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::InsertText {
                slide_id: s1.clone(),
                shape_id: sh2.clone(),
                paragraph_index: 0,
                char_offset: 99,
                text: "x".to_owned(),
            },
            &mut assets,
        ),
        Err(SlidesError::CharOffsetOutOfBounds { .. })
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::DeleteText {
                slide_id: s1.clone(),
                shape_id: sh2,
                paragraph_index: 0,
                char_offset: 2,
                len: 99,
            },
            &mut assets,
        ),
        Err(SlidesError::CharOffsetOutOfBounds { .. })
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::ReorderSlide {
                slide_id: s1,
                to_index: 5,
            },
            &mut assets,
        ),
        Err(SlidesError::SlideIndexOutOfBounds { .. })
    ));
    assert!(matches!(
        SlidesEngine.apply_edit(
            &doc,
            &SlideEditOp::ReplaceMediaAsset {
                part_path: PartPath::parse("/ppt/media/missing.png").expect("valid"),
                bytes: vec![1, 2, 3],
                content_type: ContentType::parse("image/png").expect("valid"),
            },
            &mut assets,
        ),
        Err(SlidesError::AssetNotFound(_))
    ));
}

#[test]
fn mixed_case_rels_paths_and_comments_rel_stripped_on_duplicate_and_delete() {
    let mut pkg = OpcPackage::new();
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let media_path = PartPath::parse("/ppt/media/logo.png").expect("valid");
    let comments_path = PartPath::parse("/ppt/comments/comment1.xml").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid");

    let pres_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>"#
    );
    let slide1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:spTree>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:p><a:r><a:t>Hello</a:t></a:r></a:p></p:txBody></p:sp>"#,
        r#"</p:spTree></p:cSld></p:sld>"#
    );

    pkg.write_part(
        pres_path.clone(),
        pres_xml.as_bytes().to_vec(),
        Some(ContentType::parse(PRESENTATION_CONTENT_TYPE).expect("valid")),
    )
    .expect("pres");
    pkg.write_part(
        slide1_path.clone(),
        slide1_xml.as_bytes().to_vec(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("valid")),
    )
    .expect("slide1");
    pkg.write_part(
        media_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
        None,
    )
    .expect("media");
    pkg.write_part(
        comments_path.clone(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><p:cmLst xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>".to_vec(),
        Some(
            ContentType::parse(
                "application/vnd.openxmlformats-officedocument.presentationml.comments+xml",
            )
            .expect("valid"),
        ),
    )
    .expect("comments");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &pres_path, None);
    pkg.set_rels(&pkg_rels);

    // Intentionally write mixed-case .rels part paths.
    let mut pres_rels = Relationships::empty(RelSource::Part(pres_path.clone()));
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide1_path,
        None,
    );
    pkg.write_part(
        PartPath::parse("/ppt/_rels/Presentation.xml.rels").expect("valid"),
        pres_rels.to_bytes(),
        None,
    )
    .expect("mixed case pres rels");

    let mut slide1_rels = Relationships::empty(RelSource::Part(slide1_path.clone()));
    slide1_rels.add_internal(
        RelType::parse("http://schemas.openxmlformats.org/officeDocument/2006/relationships/image")
            .expect("valid"),
        &media_path,
        None,
    );
    slide1_rels.add_internal(
        RelType::parse(
            "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments",
        )
        .expect("valid"),
        &comments_path,
        None,
    );
    pkg.write_part(
        PartPath::parse("/ppt/slides/_rels/Slide1.xml.rels").expect("valid"),
        slide1_rels.to_bytes(),
        None,
    )
    .expect("mixed case slide1 rels");

    let bytes = pkg.save().expect("save");
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");

    // Duplicate slide 256 -> 900; must keep rId1 in Presentation.xml.rels, copy image rel from
    // Slide1.xml.rels, and strip comments rel from duplicated slide's .rels.
    SlidesEngine
        .apply_edit(
            &doc,
            &SlideEditOp::DuplicateSlide {
                source_slide_id: SlideId::parse("256").expect("valid"),
                new_slide_id: SlideId::parse("900").expect("valid"),
                insert_at: Some(1),
            },
            &mut assets,
        )
        .expect("duplicate");

    let exported = SlidesEngine.export(&doc, &assets).expect("export");
    let out_pkg = OpcPackage::open(&exported).expect("open");
    out_pkg
        .validate_invariants()
        .expect("exported mixed-case package must pass all OPC invariants");
    let out_pres_rels = out_pkg
        .rels_for(&RelSource::Part(pres_path))
        .expect("pres rels");
    assert_eq!(
        out_pres_rels.len(),
        2,
        "must retain original slide1 rel + new slide rel"
    );

    let proj = SlidesEngine.project(&doc).expect("project");
    let dup_slide = proj
        .slide(&SlideId::parse("900").expect("valid"))
        .expect("dup");
    let dup_rels = out_pkg
        .rels_for(&RelSource::Part(dup_slide.part_path.clone()))
        .expect("dup rels");
    assert_eq!(
        dup_rels.len(),
        1,
        "must copy image rel and strip 1:1 comments rel"
    );
    assert!(
        dup_rels
            .iter()
            .all(|r| !r.rel_type.as_str().ends_with("/comments"))
    );

    // Delete original slide 256 -> must delete mixed-case Slide1.xml.rels and keep 900 valid.
    SlidesEngine
        .apply_edit(
            &doc,
            &SlideEditOp::DeleteSlide {
                slide_id: SlideId::parse("256").expect("valid"),
            },
            &mut assets,
        )
        .expect("delete");
    let exported2 = SlidesEngine.export(&doc, &assets).expect("export2");
    let out_pkg2 = OpcPackage::open(&exported2).expect("open2");
    out_pkg2
        .validate_invariants()
        .expect("package after deleting mixed-case slide must pass all OPC invariants");
    assert!(!out_pkg2.has_part(&PartPath::parse("/ppt/slides/_rels/Slide1.xml.rels").expect("v")));
}

#[test]
fn concurrent_same_id_duplicate_reorder_and_colliding_ooxml_id_export_dedup() {
    use crate::schema::{FIELD_OOXML_ID, SLIDES_CONTAINER, read_map};
    use crate::xml_ops::parse_presentation_slides;
    use loro::{ExportMode, LoroDoc};

    let bytes = minimal_pptx();
    let mut assets = FakeAssetStore::new();
    let base = SlidesEngine.import(&bytes, &mut assets).expect("import");
    let snap = base.export(ExportMode::Snapshot).expect("snap");

    // Two peers concurrently duplicate slide 256 with the SAME new_slide_id ("900"), creating
    // duplicate "900" entries in slideOrder.
    let p1 = LoroDoc::new();
    p1.set_peer_id(1).expect("peer");
    p1.import(&snap).expect("snap");
    let vv1 = p1.oplog_vv();
    SlidesEngine
        .apply_edit(
            &p1,
            &SlideEditOp::DuplicateSlide {
                source_slide_id: SlideId::parse("256").expect("valid"),
                new_slide_id: SlideId::parse("900").expect("valid"),
                insert_at: Some(1),
            },
            &mut assets,
        )
        .expect("p1 dup");
    let u1 = p1.export(ExportMode::updates(&vv1)).expect("u1");

    let p2 = LoroDoc::new();
    p2.set_peer_id(2).expect("peer");
    p2.import(&snap).expect("snap");
    let vv2 = p2.oplog_vv();
    SlidesEngine
        .apply_edit(
            &p2,
            &SlideEditOp::DuplicateSlide {
                source_slide_id: SlideId::parse("256").expect("valid"),
                new_slide_id: SlideId::parse("900").expect("valid"),
                insert_at: Some(0),
            },
            &mut assets,
        )
        .expect("p2 dup");
    let u2 = p2.export(ExportMode::updates(&vv2)).expect("u2");

    let merged = LoroDoc::new();
    merged.set_peer_id(3).expect("peer");
    merged.import(&snap).expect("snap");
    merged.import(&u1).expect("u1");
    merged.import(&u2).expect("u2");

    // ReorderSlide must deduplicate slideOrder so moving "900" to index 1 lands at index 1.
    SlidesEngine
        .apply_edit(
            &merged,
            &SlideEditOp::ReorderSlide {
                slide_id: SlideId::parse("900").expect("valid"),
                to_index: 1,
            },
            &mut assets,
        )
        .expect("reorder");
    let proj = SlidesEngine.project(&merged).expect("project");
    assert_eq!(proj.slides.len(), 2);
    assert_eq!(proj.slides[0].slide_id.as_str(), "256");
    assert_eq!(proj.slides[1].slide_id.as_str(), "900");

    // Simulate a colliding ooxml_id across merged slides -> export must deterministically dedup.
    let slides_map = merged.get_map(SLIDES_CONTAINER);
    let entry_900 = read_map(&slides_map, "900").expect("900");
    entry_900
        .insert(FIELD_OOXML_ID, 256i64)
        .expect("force collision");
    merged.commit();

    let exported = SlidesEngine.export(&merged, &assets).expect("export");
    let pkg = OpcPackage::open(&exported).expect("open");
    let pres_xml = String::from_utf8(
        pkg.read_part(&PartPath::parse("/ppt/presentation.xml").expect("valid"))
            .expect("pres")
            .into_owned(),
    )
    .expect("utf8");
    let parsed_slides =
        parse_presentation_slides(&pres_xml, "/ppt/presentation.xml").expect("parse");
    assert_eq!(parsed_slides.len(), 2);
    assert_ne!(
        parsed_slides[0].ooxml_id, parsed_slides[1].ooxml_id,
        "exported presentation.xml must never contain duplicate p:sldId/@id"
    );
}
