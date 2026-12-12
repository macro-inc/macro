use office_assets_core::{
    AssetPolicy, OfficeAssetOrchestrator, StagedAssetStore, collect_loro_asset_descriptors,
};
use office_conformance::{check_package_invariants, diff_packages};
use opc_core::{
    AssetError, AssetStore, BlobRef, ContentType, OfficeEngine, OpcPackage, PartPath, RelSource,
    RelType, Relationships,
};
use slides_core::{PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE, SlidesEngine};
use word_core::{
    DOCUMENT_CONTENT_TYPE, IMAGE_REL_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE, WordEditOp,
    WordEngine,
};

use super::{BlockingBridgeError, run_engine_blocking};
use crate::test_support::{FakeStaticFileServer, test_owner};

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

fn build_slides_pptx_with_media() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let image1_path = PartPath::parse("/ppt/media/image1.png").expect("valid");
    let image2_path = PartPath::parse("/ppt/media/image2.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("default");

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
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Hello Slides</a:t></a:r></a:p></p:txBody>"#,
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

    // Two media parts with identical bytes verify end-to-end content-hash deduplication.
    let shared_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 10, 20, 30];
    pkg.write_part(image1_path.clone(), shared_png.clone(), None)
        .expect("img1");
    pkg.write_part(image2_path.clone(), shared_png, None)
        .expect("img2");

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
        RelType::parse(IMAGE_REL).expect("valid"),
        &image1_path,
        None,
    );
    slide_rels.add_internal(
        RelType::parse(IMAGE_REL).expect("valid"),
        &image2_path,
        None,
    );
    pkg.set_rels(&slide_rels);

    pkg.save().expect("save pptx")
}

fn build_word_docx_with_media() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let doc_path = PartPath::parse("/word/document.xml").expect("valid");
    let styles_path = PartPath::parse("/word/styles.xml").expect("valid");
    let image_path = PartPath::parse("/word/media/image1.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("default");

    let doc_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
        r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing">"#,
        r#"<w:body>"#,
        r#"<w:p><w:r><w:t>Hello Word</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Diagram" descr="Chart"/>"#,
        r#"<a:blip r:embed="rId2"/></wp:inline></w:drawing></w:r></w:p>"#,
        r#"</w:body></w:document>"#
    );

    let styles_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#,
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
    pkg.write_part(
        image_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4],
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
        RelType::parse(IMAGE_REL_TYPE).expect("valid"),
        &image_path,
        None,
    );
    pkg.set_rels(&doc_rels);

    pkg.save().expect("save docx")
}

#[tokio::test]
async fn bridge_enforces_readonly_dedup_hash_not_found_and_oversize() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let owner = test_owner();
    let png_ct = ContentType::parse("image/png").expect("valid");
    let bytes = b"\x89PNG\r\n\x1a\nbridge-payload".to_vec();

    // Read-only export mode must fail closed on put_asset.
    let err = run_engine_blocking(
        store.clone(),
        None,
        StagedAssetStore::default(),
        move |assets| assets.put_asset(&bytes, &png_ct),
    )
    .await
    .expect_err("read-only bridge must refuse writes");
    assert!(matches!(
        err,
        BlockingBridgeError::Engine(AssetError::Storage(_))
    ));
    assert_eq!(server.upload_calls(), 0);

    // Read-write bridge uploads on miss and deduplicates identical content on repeat put.
    let png_ct = ContentType::parse("image/png").expect("valid");
    let bytes = b"\x89PNG\r\n\x1a\nbridge-payload".to_vec();
    let (d1, d2) = run_engine_blocking(
        store.clone(),
        Some(owner.clone()),
        StagedAssetStore::default(),
        move |assets| -> Result<_, AssetError> {
            let first = assets.put_asset(&bytes, &png_ct)?;
            let second = assets.put_asset(&bytes, &png_ct)?;
            Ok((first, second))
        },
    )
    .await
    .expect("put dedup");
    assert_eq!(d1, d2);
    assert_eq!(
        server.upload_calls(),
        1,
        "bridge must deduplicate identical content"
    );

    // Cache-miss download works, caches subsequent read, and detects 404 / oversize / tamper.
    let desc = d1.clone();
    let fetched = run_engine_blocking(
        store.clone(),
        None,
        StagedAssetStore::default(),
        move |assets| -> Result<_, AssetError> {
            let first = assets.get_asset(&desc.blob_ref, &desc.sha256)?;
            let second = assets.get_asset(&desc.blob_ref, &desc.sha256)?;
            assert_eq!(first, second);
            Ok(first)
        },
    )
    .await
    .expect("read fallback + cache hit");
    assert_eq!(fetched, b"\x89PNG\r\n\x1a\nbridge-payload");
    assert_eq!(
        server.download_calls(),
        1,
        "second get_asset must hit memory cache"
    );

    // Missing ref -> NotFound.
    let missing = BlobRef::from_id("no-such-blob").expect("valid");
    let expected_sha = d1.sha256.clone();
    let err = run_engine_blocking(
        store.clone(),
        None,
        StagedAssetStore::default(),
        move |assets| assets.get_asset(&missing, &expected_sha),
    )
    .await
    .expect_err("missing ref must fail");
    assert!(matches!(
        err,
        BlockingBridgeError::Engine(AssetError::NotFound(_))
    ));

    // Oversized asset -> TooLarge.
    let tight_policy = AssetPolicy::new(8, 16, 2).expect("policy");
    let big_ref = d1.blob_ref.clone();
    let big_sha = d1.sha256.clone();
    let err = run_engine_blocking(
        store.clone(),
        None,
        StagedAssetStore::new(tight_policy),
        move |assets| assets.get_asset(&big_ref, &big_sha),
    )
    .await
    .expect_err("oversized read must fail");
    assert!(matches!(
        err,
        BlockingBridgeError::Engine(AssetError::TooLarge { .. })
    ));

    // Tampered payload on server -> HashMismatch.
    server.tamper(
        d1.blob_ref.id(),
        b"\x89PNG\r\n\x1a\ntampered-bytes".to_vec(),
    );
    let tampered_ref = d1.blob_ref.clone();
    let expected_sha = d1.sha256.clone();
    let err = run_engine_blocking(store, None, StagedAssetStore::default(), move |assets| {
        assets.get_asset(&tampered_ref, &expected_sha)
    })
    .await
    .expect_err("tampered payload must fail SHA-256 verification");
    assert!(matches!(
        err,
        BlockingBridgeError::Engine(AssetError::HashMismatch { .. })
    ));
}

#[tokio::test]
async fn end_to_end_slides_engine_roundtrip_over_static_file_service() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let orchestrator = OfficeAssetOrchestrator::new(store.clone());
    let owner = test_owner();
    let input_pptx = build_slides_pptx_with_media();

    // 1. Pre-stage package binaries asynchronously into fake SFS (deduping duplicate media).
    let staged_for_import = orchestrator
        .stage_package_binaries(&owner, &input_pptx)
        .await
        .expect("stage pptx binaries");
    assert_eq!(
        server.upload_calls(),
        1,
        "two identical PNG parts must upload only once"
    );

    // 2. Run pure synchronous SlidesEngine::import on spawn_blocking via BlockingAssetBridge.
    let import_bytes = input_pptx.clone();
    let doc = run_engine_blocking(
        store.clone(),
        Some(owner),
        staged_for_import,
        move |assets| SlidesEngine::new().import(&import_bytes, assets),
    )
    .await
    .expect("slides import");

    assert_eq!(
        server.upload_calls(),
        1,
        "import should hit pre-staged descriptors without extra uploads"
    );

    // Verify real sfs:<id> descriptors are recorded in Loro's opcAssets map.
    let descriptors = collect_loro_asset_descriptors(&doc).expect("opcAssets");
    assert_eq!(descriptors.len(), 2);
    assert_eq!(descriptors[0].1.blob_ref, descriptors[1].1.blob_ref);
    assert!(
        descriptors[0]
            .1
            .blob_ref
            .as_str()
            .starts_with("sfs:sfs-blob-")
    );

    // 3. Prefetch for export and run SlidesEngine::export in read-only mode.
    let staged_for_export = orchestrator
        .prefetch_for_export(&doc)
        .await
        .expect("prefetch slides export");
    assert_eq!(
        server.download_calls(),
        1,
        "shared BlobRef fetched only once"
    );

    let exported_pptx = run_engine_blocking(store, None, staged_for_export, move |assets| {
        SlidesEngine::new().export(&doc, assets)
    })
    .await
    .expect("slides export");

    assert_eq!(
        server.download_calls(),
        1,
        "export served completely from prefetched cache"
    );
    let before_pkg = check_package_invariants(&input_pptx, "slides_input").expect("input pptx");
    let after_pkg =
        check_package_invariants(&exported_pptx, "slides_export").expect("exported pptx");
    let diffs = diff_packages(&before_pkg, &after_pkg);
    assert!(
        diffs.is_empty(),
        "expected byte-identical pptx round-trip, got diffs: {diffs:?}"
    );
}

#[tokio::test]
async fn end_to_end_word_engine_roundtrip_and_edit_fallback_over_static_file_service() {
    let server = FakeStaticFileServer::start().await;
    let store = server.store();
    let orchestrator = OfficeAssetOrchestrator::new(store.clone());
    let owner = test_owner();
    let input_docx = build_word_docx_with_media();

    // 1. Pre-stage + import WordEngine.
    let staged_for_import = orchestrator
        .stage_package_binaries(&owner, &input_docx)
        .await
        .expect("stage docx binaries");
    assert_eq!(server.upload_calls(), 1);

    let import_bytes = input_docx.clone();
    let doc = run_engine_blocking(
        store.clone(),
        Some(owner.clone()),
        staged_for_import,
        move |assets| WordEngine::new().import(&import_bytes, assets),
    )
    .await
    .expect("word import");

    let descriptors = collect_loro_asset_descriptors(&doc).expect("opcAssets");
    assert_eq!(descriptors.len(), 1);
    assert_eq!(descriptors[0].0.as_str(), "/word/media/image1.png");
    assert!(
        descriptors[0]
            .1
            .blob_ref
            .as_str()
            .starts_with("sfs:sfs-blob-")
    );

    // 2. Prefetch + export byte-identical no-op round-trip.
    let staged_for_export = orchestrator
        .prefetch_for_export(&doc)
        .await
        .expect("prefetch word export");
    let snapshot = doc.export(loro::ExportMode::Snapshot).expect("snapshot");
    let export_doc = loro::LoroDoc::new();
    export_doc.import(&snapshot).expect("reimport snapshot");

    let exported_docx =
        run_engine_blocking(store.clone(), None, staged_for_export, move |assets| {
            WordEngine::new().export(&export_doc, assets)
        })
        .await
        .expect("word export");

    let before_pkg = check_package_invariants(&input_docx, "word_input").expect("input docx");
    let after_pkg = check_package_invariants(&exported_docx, "word_export").expect("exported docx");
    let diffs = diff_packages(&before_pkg, &after_pkg);
    assert!(
        diffs.is_empty(),
        "expected byte-identical docx round-trip, got diffs: {diffs:?}"
    );

    // 3. Apply a binary replacement edit through BlockingAssetBridge cache-miss fallback,
    //    then export through un-prefetched BlockingAssetBridge download fallback.
    let replacement_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 99, 98, 97];
    let replacement_copy = replacement_png.clone();
    let edited_doc = run_engine_blocking(
        store.clone(),
        Some(owner),
        StagedAssetStore::default(),
        move |assets| -> Result<_, word_core::WordError> {
            let op = WordEditOp::ReplaceMediaAsset {
                part_path: PartPath::parse("/word/media/image1.png")?,
                bytes: replacement_copy,
                content_type: ContentType::parse("image/png")?,
            };
            WordEngine::new().apply_edit(&doc, &op, assets)?;
            Ok(doc)
        },
    )
    .await
    .expect("word replace asset edit");

    assert_eq!(
        server.upload_calls(),
        2,
        "replace edit uploaded new binary via bridge fallback"
    );

    let edited_docx =
        run_engine_blocking(store, None, StagedAssetStore::default(), move |assets| {
            WordEngine::new().export(&edited_doc, assets)
        })
        .await
        .expect("export edited docx via un-prefetched read fallback");

    let opened = check_package_invariants(&edited_docx, "word_edited_export").expect("edited docx");
    let actual_img = opened
        .read_part(&PartPath::parse("/word/media/image1.png").expect("valid"))
        .expect("read image");
    assert_eq!(actual_img.as_ref(), replacement_png.as_slice());
}
