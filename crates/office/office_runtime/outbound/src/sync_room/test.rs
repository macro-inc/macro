use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use documents_core::content::{DocumentContent, DocumentContentLocation};
use entity_access_core::models::{
    EditAccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ViewAccessLevel,
};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use model_owner::Owner;
use office_assets_core::OfficeAssetOrchestrator;
use office_conformance::{check_package_invariants, diff_packages};
use office_runtime_core::{
    InitRoomOutcome, LegacyArchiveBytes, LegacyArchiveStorePort, OfficeDocumentRecord,
    OfficeDocumentRepoPort, OfficeDocumentRuntime, OfficeEditOp, OfficeFormat, OfficeProjection,
    OfficeRuntimeError, OfficeSyncRoomPort, RoomUpdateOutcome, UpgradeOutcome,
};
use opc_core::{ContentType, OpcPackage, PartPath, RelSource, RelType, Relationships};
use permissions_types::share_permission::access_level::AccessLevel;
use sheets_core::{
    CellRef, CellValue, SheetEditOp, WORKBOOK_CONTENT_TYPE, WORKSHEET_CONTENT_TYPE,
    WORKSHEET_REL_TYPE,
};
use slides_core::{PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE, SlideEditOp};
use uuid::Uuid;
use word_core::{
    DOCUMENT_CONTENT_TYPE, IMAGE_REL_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE, WordEditOp,
};

use crate::compute_executor::TokioBlockingComputeExecutor;
use crate::test_support::{
    FakeAssetS3Server, FakeSyncServer, TEST_BEARER_TOKEN, test_actor, test_token,
};

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

#[derive(Clone, Default)]
struct MemDocumentRepo {
    records: Arc<Mutex<HashMap<String, OfficeDocumentRecord>>>,
}

impl MemDocumentRepo {
    fn insert(&self, record: OfficeDocumentRecord) {
        self.records
            .lock()
            .expect("lock")
            .insert(record.document_id.clone(), record);
    }

    fn content(&self, doc_id: &str) -> Option<DocumentContent> {
        self.records
            .lock()
            .expect("lock")
            .get(doc_id)
            .map(|r| r.content.clone())
    }
}

impl OfficeDocumentRepoPort for MemDocumentRepo {
    async fn get_document(
        &self,
        document_id: &str,
    ) -> Result<Option<OfficeDocumentRecord>, OfficeRuntimeError> {
        Ok(self.records.lock().expect("lock").get(document_id).cloned())
    }

    async fn mark_synced(&self, document_id: &str) -> Result<(), OfficeRuntimeError> {
        let mut records = self.records.lock().expect("lock");
        let rec = records
            .get_mut(document_id)
            .ok_or(OfficeRuntimeError::NotFound)?;
        rec.content = DocumentContent::ready(DocumentContentLocation::SyncService);
        Ok(())
    }
}

#[derive(Clone, Default)]
struct MemLegacyArchive {
    archives: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl MemLegacyArchive {
    fn insert(&self, doc_id: &str, bytes: Vec<u8>) {
        self.archives
            .lock()
            .expect("lock")
            .insert(doc_id.to_owned(), bytes);
    }
}

impl LegacyArchiveStorePort for MemLegacyArchive {
    async fn read_legacy_archive(
        &self,
        record: &OfficeDocumentRecord,
        _format: OfficeFormat,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        Ok(self
            .archives
            .lock()
            .expect("lock")
            .get(&record.document_id)
            .cloned()
            .map_or(LegacyArchiveBytes::Missing, LegacyArchiveBytes::Ready))
    }
}

fn view_receipt(doc_id: &str) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(test_actor()),
        Entity {
            entity_id: doc_id.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .expect("view receipt")
}

fn edit_receipt(doc_id: &str) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(test_actor()),
        Entity {
            entity_id: doc_id.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Edit,
        },
    )
    .expect("edit receipt")
}

fn build_pptx_fixture() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let pres_path = PartPath::parse("/ppt/presentation.xml").expect("valid");
    let slide1_path = PartPath::parse("/ppt/slides/slide1.xml").expect("valid");
    let image1_path = PartPath::parse("/ppt/media/image1.png").expect("valid");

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
        r#"<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>HTTP Slides</a:t></a:r></a:p></p:txBody>"#,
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
        image1_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3],
        None,
    )
    .expect("img");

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
    pkg.set_rels(&slide_rels);

    pkg.save().expect("save pptx")
}

fn build_docx_fixture() -> Vec<u8> {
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
        r#"<w:p><w:r><w:t>HTTP Word</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:drawing><wp:inline><wp:docPr id="1" name="Pic" descr="Pic"/>"#,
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
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 4, 5, 6],
        None,
    )
    .expect("img");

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

fn build_xlsx_fixture() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let wb_path = PartPath::parse("/xl/workbook.xml").expect("valid");
    let s1_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("valid");

    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let s1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>7</v></c></row></sheetData></worksheet>"#
    );

    pkg.write_part(
        wb_path.clone(),
        wb_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKBOOK_CONTENT_TYPE).expect("valid")),
    )
    .expect("wb");
    pkg.write_part(
        s1_path.clone(),
        s1_xml.as_bytes().to_vec(),
        Some(ContentType::parse(WORKSHEET_CONTENT_TYPE).expect("valid")),
    )
    .expect("s1");

    let mut pkg_rels = Relationships::empty(RelSource::Package);
    pkg_rels.add_internal(RelType::office_document(), &wb_path, None);
    pkg.set_rels(&pkg_rels);

    let mut wb_rels = Relationships::empty(RelSource::Part(wb_path));
    wb_rels.add_internal(
        RelType::parse(WORKSHEET_REL_TYPE).expect("valid"),
        &s1_path,
        None,
    );
    pkg.set_rels(&wb_rels);

    pkg.save().expect("save xlsx")
}

#[tokio::test]
async fn sync_service_office_room_handles_http_lifecycle_bearer_auth_and_error_mapping() {
    let server = FakeSyncServer::start().await;
    let room = server.room();
    let token = test_token();

    // 404 before initialization.
    assert!(!room.room_exists("doc-1").await.expect("exists"));
    assert!(
        room.read_current_state("doc-1")
            .await
            .expect("current state")
            .is_none()
    );

    // Initialize room (200 Initialized) and verify 409 -> AlreadyExists.
    let doc = LoroDoc::new();
    doc.get_text("body").insert(0, "hello").expect("insert");
    doc.commit();
    let snap = doc.export(ExportMode::Snapshot).expect("snapshot");

    assert_eq!(
        room.initialize_room("doc-1", snap.clone())
            .await
            .expect("init"),
        InitRoomOutcome::Initialized
    );
    assert!(room.room_exists("doc-1").await.expect("exists"));
    assert_eq!(
        room.initialize_room("doc-1", snap)
            .await
            .expect("second init"),
        InitRoomOutcome::AlreadyExists
    );

    // read_current_state returns snapshot + x-document-version header.
    let current = room
        .read_current_state("doc-1")
        .await
        .expect("current")
        .expect("present");
    assert_eq!(current.version.as_deref(), Some("ver-1"));
    assert!(!current.snapshot.is_empty());

    // 413 maps to RoomStateTooLarge.
    server.force_snapshot_status(Some(StatusCode::PAYLOAD_TOO_LARGE));
    let err = room
        .read_current_state("doc-1")
        .await
        .expect_err("413 too large");
    assert!(matches!(err, OfficeRuntimeError::RoomStateTooLarge));
    server.force_snapshot_status(None);

    // Bad Bearer JWT maps to Unauthorized.
    let bad_token = DocumentPermissionToken::from("wrong-jwt".to_owned());
    let err = room
        .read_signed_state("doc-1", &bad_token)
        .await
        .expect_err("401 unauthorized");
    assert!(matches!(err, OfficeRuntimeError::Unauthorized));

    // Signed state read + 409 Conflict + 200 Applied with verified Bearer JWT.
    let signed = room
        .read_signed_state("doc-1", &token)
        .await
        .expect("signed state");
    let local = LoroDoc::new();
    local.import(&signed.snapshot).expect("import");
    let before = local.oplog_vv();
    local.get_text("body").insert(5, " world").expect("insert");
    local.commit();
    let delta = local.export(ExportMode::updates(&before)).expect("delta");

    server.force_conflicts(1);
    let conflict = room
        .apply_signed_update("doc-1", &token, signed.revision.clone(), delta.clone())
        .await
        .expect("conflict outcome");
    assert_eq!(conflict, RoomUpdateOutcome::Conflict);

    let applied = room
        .apply_signed_update("doc-1", &token, signed.revision, delta)
        .await
        .expect("applied outcome");
    assert!(matches!(applied, RoomUpdateOutcome::Applied { ref revision } if !revision.is_empty()));

    let bearers = server.recorded_bearers();
    assert!(bearers.iter().any(|t| t == TEST_BEARER_TOKEN));
}

#[tokio::test]
async fn end_to_end_runtime_over_http_sync_and_private_s3_upgrades_edits_and_exports_all_formats() {
    let sync_server = FakeSyncServer::start().await;
    let s3_server = FakeAssetS3Server::start().await;
    let repo = MemDocumentRepo::default();
    let legacy = MemLegacyArchive::default();
    let actor = test_actor();
    let token = test_token();

    let runtime = OfficeDocumentRuntime::with_executor(
        repo.clone(),
        legacy.clone(),
        sync_server.room(),
        OfficeAssetOrchestrator::new(s3_server.store()),
        TokioBlockingComputeExecutor::default(),
    );

    // 1. Team-owned PPTX: lazy upgrade -> no-op export -> 409-retried text + media edit -> export.
    let pptx_v0 = build_pptx_fixture();
    repo.insert(OfficeDocumentRecord {
        document_id: "pptx-1".to_owned(),
        owner: Owner::Team(Uuid::new_v4()),
        file_type: Some("pptx".to_owned()),
        content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
    });
    legacy.insert("pptx-1", pptx_v0.clone());

    let upgrade = runtime
        .ensure_upgraded(&view_receipt("pptx-1"))
        .await
        .expect("pptx upgrade");
    assert_eq!(
        upgrade,
        UpgradeOutcome::Upgraded {
            format: OfficeFormat::Slides,
            staged_assets: 1,
        }
    );
    assert_eq!(
        repo.content("pptx-1"),
        Some(DocumentContent::ready(DocumentContentLocation::SyncService))
    );
    assert_eq!(s3_server.upload_calls(), 1);
    assert!(
        s3_server
            .keys()
            .iter()
            .all(|k| k.starts_with("office-assets/pptx-1/")),
        "assets must be stored under private document-scoped prefix: {:?}",
        s3_server.keys()
    );
    assert_eq!(
        runtime
            .room_version_if_synced(&view_receipt("pptx-1"))
            .await
            .expect("room version"),
        Some((OfficeFormat::Slides, "pptx", "ver-1".to_owned()))
    );

    // Byte-identical no-op export over HTTP sync + private S3.
    let noop_export = runtime
        .export_office_file(&view_receipt("pptx-1"))
        .await
        .expect("pptx export");
    let before = check_package_invariants(&pptx_v0, "v0").expect("v0");
    let after = check_package_invariants(&noop_export.bytes, "exported").expect("exp");
    assert!(diff_packages(&before, &after).is_empty());
    assert_eq!(s3_server.download_calls(), 1);

    // Project, inject 1 HTTP 409 conflict, apply text edit -> verify reflected in export.
    let (slide_id, shape_id) = match runtime
        .project_office_document(&view_receipt("pptx-1"))
        .await
        .expect("project")
        .projection
    {
        OfficeProjection::Slides(deck) => (
            deck.slides[0].slide_id.clone(),
            deck.slides[0].shapes[0].shape_id.clone(),
        ),
        other => panic!("unexpected projection: {other:?}"),
    };

    sync_server.force_conflicts(1);
    runtime
        .apply_office_edit(
            &edit_receipt("pptx-1"),
            &token,
            &OfficeEditOp::Slides(SlideEditOp::ReplaceShapeText {
                slide_id,
                shape_id,
                paragraphs: vec!["Edited Over HTTP".to_owned()],
            }),
            &[],
        )
        .await
        .expect("slides edit after 409 retry");
    assert_eq!(sync_server.update_calls(), 2);

    let edited_pptx = runtime
        .export_office_file(&view_receipt("pptx-1"))
        .await
        .expect("edited pptx export");
    assert_eq!(edited_pptx.version.as_deref(), Some("ver-2"));
    let opened = check_package_invariants(&edited_pptx.bytes, "edited_pptx").expect("valid");
    let slide_raw = opened
        .read_part(&PartPath::parse("/ppt/slides/slide1.xml").expect("p"))
        .expect("read");
    let xml = std::str::from_utf8(slide_raw.as_ref()).expect("utf8");
    assert!(xml.contains("Edited Over HTTP"));

    // 2. DOCX: lazy upgrade from DocxBomParts -> media replacement edit -> export.
    let docx_v0 = build_docx_fixture();
    repo.insert(OfficeDocumentRecord {
        document_id: "docx-1".to_owned(),
        owner: Owner::User(actor.clone()),
        file_type: Some("docx".to_owned()),
        content: DocumentContent::ready(DocumentContentLocation::DocxBomParts),
    });
    legacy.insert("docx-1", docx_v0);

    let replacement_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 42, 43, 44];
    let uploads_before = s3_server.upload_calls();
    runtime
        .apply_office_edit(
            &edit_receipt("docx-1"),
            &token,
            &OfficeEditOp::Word(WordEditOp::ReplaceMediaAsset {
                part_path: PartPath::parse("/word/media/image1.png").expect("p"),
                bytes: replacement_png.clone(),
                content_type: ContentType::parse("image/png").expect("ct"),
            }),
            &[],
        )
        .await
        .expect("docx upgrade + media edit");
    assert_eq!(
        s3_server.upload_calls(),
        uploads_before + 2,
        "1 upload for v0 media + 1 upload for replacement media"
    );

    let exported_docx = runtime
        .export_office_file(&view_receipt("docx-1"))
        .await
        .expect("docx export");
    let opened_docx = check_package_invariants(&exported_docx.bytes, "docx").expect("valid");
    assert_eq!(
        opened_docx
            .read_part(&PartPath::parse("/word/media/image1.png").expect("p"))
            .expect("read")
            .as_ref(),
        replacement_png.as_slice()
    );

    // 3. XLSX: lazy upgrade -> cell edit -> export.
    let xlsx_v0 = build_xlsx_fixture();
    repo.insert(OfficeDocumentRecord {
        document_id: "xlsx-1".to_owned(),
        owner: Owner::User(actor.clone()),
        file_type: Some("xlsx".to_owned()),
        content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
    });
    legacy.insert("xlsx-1", xlsx_v0);

    let sheet_id = match runtime
        .project_office_document(&view_receipt("xlsx-1"))
        .await
        .expect("xlsx project")
        .projection
    {
        OfficeProjection::Sheets(wb) => wb.sheets[0].sheet_id.clone(),
        other => panic!("unexpected projection: {other:?}"),
    };

    runtime
        .apply_office_edit(
            &edit_receipt("xlsx-1"),
            &token,
            &OfficeEditOp::Sheets(SheetEditOp::SetCell {
                sheet_id,
                cell: CellRef::parse("B1").expect("cell"),
                value: CellValue::Text("HTTP Cell".to_owned()),
            }),
            &[],
        )
        .await
        .expect("xlsx edit");

    let exported_xlsx = runtime
        .export_office_file(&view_receipt("xlsx-1"))
        .await
        .expect("xlsx export");
    let opened_xlsx = check_package_invariants(&exported_xlsx.bytes, "xlsx").expect("valid");
    let sheet_raw = opened_xlsx
        .read_part(&PartPath::parse("/xl/worksheets/sheet1.xml").expect("p"))
        .expect("read");
    let sheet_xml = std::str::from_utf8(sheet_raw.as_ref()).expect("utf8");
    assert!(sheet_xml.contains("HTTP Cell"));
    assert_eq!(sync_server.init_calls(), 3);
}
