//! Standardized conformance, corpus, fault-injection, and property-based CRDT convergence
//! tests for [`slides_core::SlidesEngine`] via [`office_conformance`].

use std::path::PathBuf;

use loro::{ExportMode, LoroDoc, LoroValue};
use office_conformance::{
    CorpusEntry, FakeAssetStore, NoopScorecardHook, VisualDiffHook, VisualDiffScore, diff_packages,
    run_corpus, verify_crdt_convergence, verify_multi_peer_convergence, verify_noop_roundtrip,
    verify_surgical_edit,
};
use opc_core::{
    AssetError, ContentType, OfficeEngine, OpcError, OpcPackage, PartPath, RelSource, RelType,
    Relationships,
};
use proptest::prelude::*;
use slides_core::{
    PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE, ShapeId, SlideEditOp, SlideId,
    SlidesEngine, SlidesError,
};

const SLIDE_LAYOUT_CT: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml";
const SLIDE_MASTER_CT: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml";
const THEME_CT: &str = "application/vnd.openxmlformats-officedocument.theme+xml";
const NOTES_SLIDE_CT: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";

const LAYOUT_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
const MASTER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
const THEME_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const NOTES_SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";

const SLIDE_1_SHAPE_3_TX_BODY: &str = concat!(
    r#"<p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>"#,
    r#"<a:p><a:pPr algn="l"/><a:r><a:rPr lang="en-US" sz="1800"/><a:t>Untouched subtitle</a:t></a:r></a:p>"#,
    r#"</p:txBody>"#
);

/// Builds a rich multi-slide synthetic `.pptx` with 3 slides, multiple shapes per slide,
/// slide layout, slide master, theme, speaker notes with back-reference, and an embedded PNG.
fn synthetic_deck_pptx() -> Vec<u8> {
    let mut pkg = OpcPackage::new();

    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let slide2_path = PartPath::parse("/ppt/slides/slide2.xml").expect("valid");
    let slide3_path = PartPath::parse("/ppt/slides/slide3.xml").expect("valid");
    let layout_path = PartPath::parse("/ppt/slideLayouts/slideLayout1.xml").expect("valid");
    let master_path = PartPath::parse("/ppt/slideMasters/slideMaster1.xml").expect("valid");
    let theme_path = PartPath::parse("/ppt/theme/theme1.xml").expect("valid");
    let notes1_path = PartPath::parse("/ppt/notesSlides/notesSlide1.xml").expect("valid");
    let image_path = PartPath::parse("/ppt/media/image1.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("valid");

    let pres_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>"#,
        r#"<p:sldIdLst>"#,
        r#"<p:sldId id="256" r:id="rId2"/>"#,
        r#"<p:sldId id="257" r:id="rId3"/>"#,
        r#"<p:sldId id="258" r:id="rId4"/>"#,
        r#"</p:sldIdLst>"#,
        r#"<p:sldSz cx="9144000" cy="6858000"/>"#,
        r#"</p:presentation>"#
    );

    let slide1_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:cSld><p:spTree>"#,
            r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title 1"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr b="1"/><a:t>Slide One Title</a:t></a:r><a:endParaRPr lang="en-US"/></a:p></p:txBody>"#,
            r#"</p:sp>"#,
            r#"<p:sp><p:nvSpPr><p:cNvPr id="3" name="Subtitle 2"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>{}</p:sp>"#,
            r#"<p:pic><p:nvPicPr><p:cNvPr id="4" name="Picture 1"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr>"#,
            r#"<p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>"#,
            r#"<p:spPr/></p:pic>"#,
            r#"</p:spTree></p:cSld></p:sld>"#
        ),
        SLIDE_1_SHAPE_3_TX_BODY
    );

    let slide2_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="10" name="Heading"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Second Slide</a:t></a:r></a:p><a:p><a:r><a:t>Bullet item</a:t></a:r></a:p></p:txBody>"#,
        r#"</p:sp></p:spTree></p:cSld></p:sld>"#
    );

    let slide3_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
        r#"<p:cSld><p:spTree>"#,
        r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#,
        r#"<p:sp><p:nvSpPr><p:cNvPr id="20" name="Closing"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr/>"#,
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Third Slide</a:t></a:r></a:p></p:txBody>"#,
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
        slide1_xml.into_bytes(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("valid")),
    )
    .expect("slide1");
    pkg.write_part(
        slide2_path.clone(),
        slide2_xml.as_bytes().to_vec(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("valid")),
    )
    .expect("slide2");
    pkg.write_part(
        slide3_path.clone(),
        slide3_xml.as_bytes().to_vec(),
        Some(ContentType::parse(SLIDE_CONTENT_TYPE).expect("valid")),
    )
    .expect("slide3");
    pkg.write_part(
        layout_path.clone(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldLayout xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#.to_vec(),
        Some(ContentType::parse(SLIDE_LAYOUT_CT).expect("valid")),
    )
    .expect("layout");
    pkg.write_part(
        master_path.clone(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldMaster xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#.to_vec(),
        Some(ContentType::parse(SLIDE_MASTER_CT).expect("valid")),
    )
    .expect("master");
    pkg.write_part(
        theme_path.clone(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"/>"#.to_vec(),
        Some(ContentType::parse(THEME_CT).expect("valid")),
    )
    .expect("theme");
    pkg.write_part(
        notes1_path.clone(),
        br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#.to_vec(),
        Some(ContentType::parse(NOTES_SLIDE_CT).expect("valid")),
    )
    .expect("notes");
    pkg.write_part(
        image_path.clone(),
        vec![
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 10, 20, 30, 40,
        ],
        None,
    )
    .expect("image");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &pres_path, None);
    pkg.set_rels(&pkg_rels);

    let mut pres_rels = Relationships::empty(RelSource::Part(pres_path));
    pres_rels.add_internal(
        RelType::parse(MASTER_REL).expect("valid"),
        &master_path,
        None,
    );
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide1_path,
        None,
    );
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide2_path,
        None,
    );
    pres_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide3_path,
        None,
    );
    pkg.set_rels(&pres_rels);

    let mut master_rels = Relationships::empty(RelSource::Part(master_path.clone()));
    master_rels.add_internal(
        RelType::parse(LAYOUT_REL).expect("valid"),
        &layout_path,
        None,
    );
    master_rels.add_internal(RelType::parse(THEME_REL).expect("valid"), &theme_path, None);
    pkg.set_rels(&master_rels);

    let mut layout_rels = Relationships::empty(RelSource::Part(layout_path.clone()));
    layout_rels.add_internal(
        RelType::parse(MASTER_REL).expect("valid"),
        &master_path,
        None,
    );
    pkg.set_rels(&layout_rels);

    let mut slide1_rels = Relationships::empty(RelSource::Part(slide1_path.clone()));
    slide1_rels.add_internal(
        RelType::parse(LAYOUT_REL).expect("valid"),
        &layout_path,
        None,
    );
    slide1_rels.add_internal(RelType::parse(IMAGE_REL).expect("valid"), &image_path, None);
    slide1_rels.add_internal(
        RelType::parse(NOTES_SLIDE_REL).expect("valid"),
        &notes1_path,
        None,
    );
    pkg.set_rels(&slide1_rels);

    let mut notes1_rels = Relationships::empty(RelSource::Part(notes1_path));
    notes1_rels.add_internal(
        RelType::parse(SLIDE_REL_TYPE).expect("valid"),
        &slide1_path,
        None,
    );
    pkg.set_rels(&notes1_rels);

    let mut slide2_rels = Relationships::empty(RelSource::Part(slide2_path));
    slide2_rels.add_internal(
        RelType::parse(LAYOUT_REL).expect("valid"),
        &layout_path,
        None,
    );
    pkg.set_rels(&slide2_rels);

    let mut slide3_rels = Relationships::empty(RelSource::Part(slide3_path));
    slide3_rels.add_internal(
        RelType::parse(LAYOUT_REL).expect("valid"),
        &layout_path,
        None,
    );
    pkg.set_rels(&slide3_rels);

    pkg.save().expect("save synthetic deck")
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
fn synthetic_deck_noop_roundtrip_and_projection() {
    let bytes = synthetic_deck_pptx();
    let report = verify_noop_roundtrip(&SlidesEngine, &bytes).expect("noop roundtrip");
    assert_eq!(report.identical_parts, report.part_count);
    assert_eq!(report.asset_puts, 1);
    assert_eq!(report.asset_gets, 1);

    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");
    assert_no_inline_binaries(&doc.get_deep_value());

    let proj = SlidesEngine.project(&doc).expect("project");
    assert_eq!(proj.slides.len(), 3);
    assert_eq!(proj.assets.len(), 1);
    assert_eq!(proj.assets[0].0.as_str(), "/ppt/media/image1.png");
    assert_eq!(
        proj.plain_text(),
        "Slide One Title\nUntouched subtitle\n\nSecond Slide\nBullet item\n\nThird Slide"
    );
}

#[test]
fn surgical_shape_text_edit_preserves_other_shapes_and_all_other_parts() {
    let bytes = synthetic_deck_pptx();
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let edit = SlideEditOp::ReplaceShapeText {
        slide_id: SlideId::parse("256").expect("valid"),
        shape_id: ShapeId::parse("2").expect("valid"),
        paragraphs: vec!["Updated Slide One Title".to_owned()],
    };

    let report = verify_surgical_edit(
        &SlidesEngine,
        &bytes,
        &edit,
        std::slice::from_ref(&slide1_path),
    )
    .expect("surgical text edit");
    assert_eq!(report.changed_parts, vec![slide1_path.clone()]);
    assert!(report.untouched_identical_parts >= 15);

    // Verify untouched shape 3 inside slide1.xml stayed byte-identical while shape 2 updated.
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");
    SlidesEngine
        .apply_edit(&doc, &edit, &mut assets)
        .expect("apply");
    let exported = SlidesEngine.export(&doc, &assets).expect("export");
    let pkg = OpcPackage::open(&exported).expect("open");
    let slide1_xml =
        String::from_utf8(pkg.read_part(&slide1_path).expect("read").into_owned()).expect("utf8");
    assert!(slide1_xml.contains("Updated Slide One Title"));
    assert!(slide1_xml.contains(SLIDE_1_SHAPE_3_TX_BODY));
    assert!(slide1_xml.contains(r#"<a:pPr algn="ctr"/>"#));
    assert!(slide1_xml.contains(r#"<a:rPr b="1""#));
}

#[test]
fn surgical_reorder_delete_duplicate_and_media_replace_preserve_invariants() {
    let bytes = synthetic_deck_pptx();

    // 1. ReorderSlide changes ONLY /ppt/presentation.xml.
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let reorder = SlideEditOp::ReorderSlide {
        slide_id: SlideId::parse("258").expect("valid"),
        to_index: 0,
    };
    let reorder_report = verify_surgical_edit(
        &SlidesEngine,
        &bytes,
        &reorder,
        std::slice::from_ref(&pres_path),
    )
    .expect("surgical reorder");
    assert_eq!(reorder_report.changed_parts, vec![pres_path.clone()]);

    // 2. DeleteSlide removes slide1 (and its back-reference in notesSlide1.xml.rels!).
    let delete = SlideEditOp::DeleteSlide {
        slide_id: SlideId::parse("256").expect("valid"),
    };
    let delete_allowed = vec![
        pres_path.clone(),
        PartPath::parse("/ppt/_rels/presentation.xml.rels").expect("valid"),
        PartPath::parse("/ppt/slides/slide1.xml").expect("valid"),
        PartPath::parse("/ppt/slides/_rels/slide1.xml.rels").expect("valid"),
        PartPath::parse("/ppt/notesSlides/notesSlide1.xml").expect("valid"),
        PartPath::parse("/ppt/notesSlides/_rels/notesSlide1.xml.rels").expect("valid"),
        PartPath::content_types(),
    ];
    let delete_report =
        verify_surgical_edit(&SlidesEngine, &bytes, &delete, &delete_allowed).expect("delete");
    assert!(
        delete_report
            .changed_parts
            .contains(&PartPath::parse("/ppt/slides/slide1.xml").expect("valid"))
    );

    // 3. DuplicateSlide adds a new slide + rels + content types override while preserving untouched parts.
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");
    let dup = SlideEditOp::DuplicateSlide {
        source_slide_id: SlideId::parse("256").expect("valid"),
        new_slide_id: SlideId::parse("900").expect("valid"),
        insert_at: Some(1),
    };
    let summary = SlidesEngine
        .apply_edit(&doc, &dup, &mut assets)
        .expect("duplicate");
    let dup_report =
        verify_surgical_edit(&SlidesEngine, &bytes, &dup, &summary.touched_parts).expect("dup");
    assert!(dup_report.untouched_identical_parts >= 14);
    let proj = SlidesEngine.project(&doc).expect("project after dup");
    assert_eq!(proj.slides.len(), 4);
    assert_eq!(proj.slides[1].slide_id.as_str(), "900");
    assert_eq!(proj.slides[1].shapes[0].paragraphs, vec!["Slide One Title"]);

    // 4. ReplaceMediaAsset (same content type) changes ONLY /ppt/media/image1.png!
    let image_path = PartPath::parse("/ppt/media/image1.png").expect("valid");
    let replace_media = SlideEditOp::ReplaceMediaAsset {
        part_path: image_path.clone(),
        bytes: vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 99, 98, 97],
        content_type: ContentType::parse("image/png").expect("valid"),
    };
    let media_report = verify_surgical_edit(
        &SlidesEngine,
        &bytes,
        &replace_media,
        std::slice::from_ref(&image_path),
    )
    .expect("replace media");
    assert_eq!(media_report.changed_parts, vec![image_path]);
}

#[test]
fn asset_integrity_fault_injection_blocks_corrupted_or_missing_blobs() {
    let bytes = synthetic_deck_pptx();
    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");

    let proj = SlidesEngine.project(&doc).expect("project");
    let (_, desc) = &proj.assets[0];

    let mut corrupted = assets.clone();
    assert!(corrupted.corrupt_blob(&desc.blob_ref, vec![0; desc.byte_len as usize]));
    assert!(matches!(
        SlidesEngine.export(&doc, &corrupted),
        Err(SlidesError::Opc(OpcError::Asset(
            AssetError::HashMismatch { .. }
        )))
    ));

    let mut missing = assets;
    assert!(missing.delete_blob(&desc.blob_ref));
    assert!(matches!(
        SlidesEngine.export(&doc, &missing),
        Err(SlidesError::Opc(OpcError::Asset(AssetError::NotFound(_))))
    ));
}

#[test]
fn three_peer_concurrent_character_typing_and_reorders_converge_without_losing_keystrokes() {
    let bytes = synthetic_deck_pptx();
    let s1 = SlideId::parse("256").expect("valid");
    let s2 = SlideId::parse("257").expect("valid");
    let s3 = SlideId::parse("258").expect("valid");
    let sh2 = ShapeId::parse("2").expect("valid");
    let sh10 = ShapeId::parse("10").expect("valid");

    // All three peers concurrently type into Slide 1 / Shape 2 / Paragraph 0!
    let peer_a = vec![
        SlideEditOp::InsertText {
            slide_id: s1.clone(),
            shape_id: sh2.clone(),
            paragraph_index: 0,
            char_offset: 0,
            text: "[A] ".to_owned(),
        },
        SlideEditOp::DuplicateSlide {
            source_slide_id: s2.clone(),
            new_slide_id: SlideId::parse("901").expect("valid"),
            insert_at: Some(2),
        },
    ];
    let peer_b = vec![
        SlideEditOp::InsertText {
            slide_id: s1.clone(),
            shape_id: sh2.clone(),
            paragraph_index: 0,
            char_offset: 15,
            text: " [B]".to_owned(),
        },
        SlideEditOp::ReorderSlide {
            slide_id: s3,
            to_index: 0,
        },
    ];
    let peer_c = vec![
        SlideEditOp::InsertText {
            slide_id: s1.clone(),
            shape_id: sh2.clone(),
            paragraph_index: 0,
            char_offset: 6,
            text: "C-".to_owned(),
        },
        SlideEditOp::InsertText {
            slide_id: s2,
            shape_id: sh10,
            paragraph_index: 1,
            char_offset: 0,
            text: "* ".to_owned(),
        },
    ];

    let report = verify_multi_peer_convergence(&SlidesEngine, &bytes, &[&peer_a, &peer_b, &peer_c])
        .expect("3-peer convergence");
    assert_eq!(report.peer_count, 3);
    assert_eq!(report.schedules_tested, 4);

    // Independently verify all three peers' keystrokes survived merge!
    let mut assets = FakeAssetStore::new();
    let base = SlidesEngine.import(&bytes, &mut assets).expect("import");
    let snap = base.export(ExportMode::Snapshot).expect("snapshot");

    let mut updates = Vec::new();
    for (idx, ops) in [&peer_a, &peer_b, &peer_c].iter().enumerate() {
        let p = LoroDoc::new();
        p.set_peer_id((idx as u64) + 1).expect("peer id");
        p.import(&snap).expect("import snap");
        let vv = p.oplog_vv();
        for op in *ops {
            SlidesEngine.apply_edit(&p, op, &mut assets).expect("apply");
        }
        updates.push(p.export(ExportMode::updates(&vv)).expect("export updates"));
    }

    let merged = LoroDoc::new();
    merged.set_peer_id(99).expect("peer id");
    merged.import(&snap).expect("snap");
    for upd in &updates {
        merged.import(upd).expect("merge");
    }
    let proj = SlidesEngine.project(&merged).expect("project");
    let merged_title = &proj.slide(&s1).expect("s1").shapes[0].paragraphs[0];
    assert!(
        merged_title.contains("[A] "),
        "missing peer A text: {merged_title}"
    );
    assert!(
        merged_title.contains(" [B]"),
        "missing peer B text: {merged_title}"
    );
    assert!(
        merged_title.contains("C-"),
        "missing peer C text: {merged_title}"
    );
}

#[test]
fn concurrent_delete_slide_does_not_resurrect_on_peer_text_edit() {
    let bytes = synthetic_deck_pptx();
    let s1 = SlideId::parse("256").expect("valid");
    let s2 = SlideId::parse("257").expect("valid");
    let s3 = SlideId::parse("258").expect("valid");
    let sh2 = ShapeId::parse("2").expect("valid");
    let sh20 = ShapeId::parse("20").expect("valid");

    // Peer A deletes Slide 3 while Peer B edits Slide 1 and Slide 3, and Peer C duplicates Slide 2.
    let peer_a = vec![SlideEditOp::DeleteSlide {
        slide_id: s3.clone(),
    }];
    let peer_b = vec![
        SlideEditOp::InsertText {
            slide_id: s1,
            shape_id: sh2,
            paragraph_index: 0,
            char_offset: 0,
            text: "Live: ".to_owned(),
        },
        SlideEditOp::InsertText {
            slide_id: s3.clone(),
            shape_id: sh20,
            paragraph_index: 0,
            char_offset: 0,
            text: "Ghost: ".to_owned(),
        },
    ];
    let peer_c = vec![SlideEditOp::DuplicateSlide {
        source_slide_id: s2,
        new_slide_id: SlideId::parse("902").expect("valid"),
        insert_at: Some(1),
    }];

    let report = verify_multi_peer_convergence(&SlidesEngine, &bytes, &[&peer_a, &peer_b, &peer_c])
        .expect("delete + concurrent edit must converge without resurrection");
    assert_eq!(report.peer_count, 3);
    assert_eq!(report.schedules_tested, 4);

    // Confirm Slide 3 stayed deleted after merging in both orders.
    let mut assets = FakeAssetStore::new();
    let base = SlidesEngine.import(&bytes, &mut assets).expect("import");
    let snap = base.export(ExportMode::Snapshot).expect("snapshot");
    let pa = LoroDoc::new();
    pa.set_peer_id(1).expect("peer");
    pa.import(&snap).expect("snap");
    let vv_a = pa.oplog_vv();
    for op in &peer_a {
        SlidesEngine.apply_edit(&pa, op, &mut assets).expect("a");
    }
    let ua = pa.export(ExportMode::updates(&vv_a)).expect("ua");

    let pb = LoroDoc::new();
    pb.set_peer_id(2).expect("peer");
    pb.import(&snap).expect("snap");
    let vv_b = pb.oplog_vv();
    for op in &peer_b {
        SlidesEngine.apply_edit(&pb, op, &mut assets).expect("b");
    }
    let ub = pb.export(ExportMode::updates(&vv_b)).expect("ub");

    let merged = LoroDoc::new();
    merged.set_peer_id(3).expect("peer");
    merged.import(&snap).expect("snap");
    merged.import(&ub).expect("import b");
    merged.import(&ua).expect("import a");
    let proj = SlidesEngine.project(&merged).expect("project");
    assert!(
        proj.slide(&s3).is_none(),
        "deleted slide must never resurrect"
    );
}

#[test]
fn real_corpus_surgical_text_edit_preserves_all_other_parts_byte_identically() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root");

    let fixture = repo_root
        .join("crates/engines/pptx/pptx_engine/tests/corpus/wild/dallasfed-fiscal-policy.pptx");
    let bytes = std::fs::read(&fixture).expect("read wild corpus pptx");
    // Git LFS leaves a pointer in place of the deck unless it was fetched.
    if pptx_engine::fidelity::corpus::is_lfs_pointer(&bytes) {
        return;
    }

    let mut assets = FakeAssetStore::new();
    let doc = SlidesEngine.import(&bytes, &mut assets).expect("import");
    let proj = SlidesEngine.project(&doc).expect("project");
    let target_slide = proj
        .slides
        .iter()
        .find(|s| !s.shapes.is_empty())
        .expect("wild deck has at least one slide with shapes");
    let target_shape = &target_slide.shapes[0];

    let edit = SlideEditOp::ReplaceShapeText {
        slide_id: target_slide.slide_id.clone(),
        shape_id: target_shape.shape_id.clone(),
        paragraphs: vec!["Surgical Conformance Verification".to_owned()],
    };
    let report = verify_surgical_edit(
        &SlidesEngine,
        &bytes,
        &edit,
        std::slice::from_ref(&target_slide.part_path),
    )
    .expect("surgical edit on real-world wild deck");
    assert_eq!(report.changed_parts, vec![target_slide.part_path.clone()]);
    assert!(report.untouched_identical_parts >= 20);

    // Re-import the exported deck and verify the edited text round-trips cleanly.
    SlidesEngine
        .apply_edit(&doc, &edit, &mut assets)
        .expect("apply");
    let exported = SlidesEngine.export(&doc, &assets).expect("export");
    let mut assets2 = FakeAssetStore::new();
    let doc2 = SlidesEngine
        .import(&exported, &mut assets2)
        .expect("reimport");
    let proj2 = SlidesEngine.project(&doc2).expect("reproject");
    let reimported_shape = &proj2
        .slide(&target_slide.slide_id)
        .expect("slide")
        .shapes
        .iter()
        .find(|sh| sh.shape_id == target_shape.shape_id)
        .expect("shape");
    assert_eq!(
        reimported_shape.paragraphs,
        vec!["Surgical Conformance Verification"]
    );
}

#[test]
fn real_corpus_charts_office_2016_excludes_mc_fallback_and_slide_features_reconciles_sections() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root");

    // 1. Verify charts-office-2016.pptx skips <mc:Fallback> error placeholder text in projection.
    let charts_path = repo_root
        .join("crates/engines/pptx/pptx_engine/tests/corpus/generated/charts-office-2016.pptx");
    let charts_bytes = std::fs::read(&charts_path).expect("read charts-office-2016.pptx");
    let mut assets = FakeAssetStore::new();
    let charts_doc = SlidesEngine
        .import(&charts_bytes, &mut assets)
        .expect("import charts");
    let charts_proj = SlidesEngine.project(&charts_doc).expect("project charts");
    let charts_text = charts_proj.plain_text();
    assert!(
        !charts_text.contains("This chart isn't available"),
        "mc:Fallback error text leaked into projection: {charts_text}"
    );

    // 2. Verify slide-features.pptx reconciles <p14:sectionLst> on delete + duplicate + reorder.
    let features_path = repo_root
        .join("crates/engines/pptx/pptx_engine/tests/corpus/generated/slide-features.pptx");
    let features_bytes = std::fs::read(&features_path).expect("read slide-features.pptx");
    let mut assets2 = FakeAssetStore::new();
    let features_doc = SlidesEngine
        .import(&features_bytes, &mut assets2)
        .expect("import slide-features");
    SlidesEngine
        .apply_edit(
            &features_doc,
            &SlideEditOp::DeleteSlide {
                slide_id: SlideId::parse("257").expect("valid"),
            },
            &mut assets2,
        )
        .expect("delete 257");
    SlidesEngine
        .apply_edit(
            &features_doc,
            &SlideEditOp::DuplicateSlide {
                source_slide_id: SlideId::parse("256").expect("valid"),
                new_slide_id: SlideId::parse("900").expect("valid"),
                insert_at: Some(1),
            },
            &mut assets2,
        )
        .expect("duplicate 256 -> 900");

    let exported = SlidesEngine
        .export(&features_doc, &assets2)
        .expect("export slide-features");
    let pkg = OpcPackage::open(&exported).expect("open");
    pkg.validate_invariants().expect("valid OPC invariants");
    let pres_xml = String::from_utf8(
        pkg.read_part(&PartPath::parse("/ppt/presentation.xml").expect("valid"))
            .expect("read pres")
            .into_owned(),
    )
    .expect("utf8");
    assert!(
        !pres_xml.contains(r#"<p14:sldId id="257"/>"#),
        "deleted slide 257 must be pruned from p14:sectionLst: {pres_xml}"
    );
    assert!(
        pres_xml.contains(r#"<p14:sldId id="256"/><p14:sldId id="900"/>"#),
        "duplicated slide 900 must be reconciled into Introduction section: {pres_xml}"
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

fn collect_pptx_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed reading corpus dir {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_pptx_files(&path, out);
        } else if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pptx"))
        {
            out.push(path);
        }
    }
}

#[test]
fn real_pptx_corpus_noop_roundtrip_and_zero_inline_binaries() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root from crates/office/slides/core");

    let corpus_dir = repo_root.join("crates/engines/pptx/pptx_engine/tests/corpus");
    let mut files = Vec::new();
    collect_pptx_files(&corpus_dir, &mut files);
    files.sort();
    assert!(
        files.len() >= 50,
        "expected >= 50 real .pptx corpus files, found {}",
        files.len()
    );

    // Decks Git LFS left as pointers (not fetched) are skipped.
    let entries: Vec<CorpusEntry> = files
        .iter()
        .filter_map(|path| {
            let rel = path
                .strip_prefix(&corpus_dir)
                .unwrap_or(path)
                .to_string_lossy()
                .into_owned();
            let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("failed reading {rel}: {e}"));
            (!pptx_engine::fidelity::corpus::is_lfs_pointer(&bytes))
                .then_some(CorpusEntry { id: rel, bytes })
        })
        .collect();

    let visual = ExactByteVisualHook;
    let mut scorecard = NoopScorecardHook;
    let report = run_corpus(&SlidesEngine, &entries, Some(&visual), Some(&mut scorecard));

    let failures: Vec<String> = report
        .entries
        .iter()
        .filter(|e| !e.passed)
        .map(|e| {
            format!(
                "{}: {:?} (violations: {:?})",
                e.id, e.error, e.invariant_violations
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "corpus failures ({}/{}):\n{}",
        failures.len(),
        report.total,
        failures.join("\n")
    );
    assert!(report.all_passed());

    // Also verify zero inline binaries/b64 in LoroDoc and valid DeckProjection across a representative sample.
    for entry in entries.iter().take(12) {
        let mut assets = FakeAssetStore::new();
        let doc = SlidesEngine
            .import(&entry.bytes, &mut assets)
            .unwrap_or_else(|e| panic!("import {} failed: {e}", entry.id));
        assert_no_inline_binaries(&doc.get_deep_value());
        let proj = SlidesEngine
            .project(&doc)
            .unwrap_or_else(|e| panic!("project {} failed: {e}", entry.id));
        assert!(!proj.slides.is_empty(), "expected slides in {}", entry.id);
    }
}

fn peer_edit_op_strategy(peer_tag: &'static str) -> impl Strategy<Value = SlideEditOp> {
    prop_oneof![
        // Concurrent character-level inserts into Slide 1 / Shape 2 / Para 0 ("Slide One Title", len 15).
        (0usize..=5, "[A-Za-z0-9 _-]{1,6}").prop_map(move |(offset, text)| {
            SlideEditOp::InsertText {
                slide_id: SlideId::parse("256").expect("valid"),
                shape_id: ShapeId::parse("2").expect("valid"),
                paragraph_index: 0,
                char_offset: offset,
                text: format!("{peer_tag}:{text}"),
            }
        }),
        // Concurrent character-level deletes on Slide 1 / Shape 2 / Para 0 (bounded so 4 ops never underflow).
        (0usize..=4).prop_map(|offset| SlideEditOp::DeleteText {
            slide_id: SlideId::parse("256").expect("valid"),
            shape_id: ShapeId::parse("2").expect("valid"),
            paragraph_index: 0,
            char_offset: offset,
            len: 1,
        }),
        // Concurrent character-level inserts into Slide 2 / Shape 10 / Para 0 ("Second Slide", len 12).
        (0usize..=8, "[A-Za-z0-9]{1,5}").prop_map(|(offset, text)| SlideEditOp::InsertText {
            slide_id: SlideId::parse("257").expect("valid"),
            shape_id: ShapeId::parse("10").expect("valid"),
            paragraph_index: 0,
            char_offset: offset,
            text,
        }),
        // Concurrent slide reorders across the 3 base slides.
        (prop::sample::select(vec!["256", "257", "258"]), 0usize..3).prop_map(|(id, to_index)| {
            SlideEditOp::ReorderSlide {
                slide_id: SlideId::parse(id).expect("valid"),
                to_index,
            }
        }),
        // Concurrent media asset replacement on /ppt/media/image1.png.
        prop::collection::vec(any::<u8>(), 8..32).prop_map(|bytes| {
            SlideEditOp::ReplaceMediaAsset {
                part_path: PartPath::parse("/ppt/media/image1.png").expect("valid"),
                bytes,
                content_type: ContentType::parse("image/png").expect("valid"),
            }
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn prop_random_concurrent_slide_edits_converge_across_all_schedules(
        peer_a_ops in prop::collection::vec(peer_edit_op_strategy("A"), 1..5),
        peer_b_ops in prop::collection::vec(peer_edit_op_strategy("B"), 1..5),
    ) {
        let bytes = synthetic_deck_pptx();
        let report = verify_crdt_convergence(
            &SlidesEngine,
            &bytes,
            &peer_a_ops,
            &peer_b_ops,
        )
        .expect("random concurrent slide edits must converge identically");
        prop_assert_eq!(report.peer_count, 2);
        prop_assert_eq!(report.schedules_tested, 4);
    }
}
