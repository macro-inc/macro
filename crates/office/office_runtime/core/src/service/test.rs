use std::sync::{Arc, Mutex};

use documents_core::content::{DocumentContent, DocumentContentFailure, DocumentContentLocation};
use entity_access_core::models::{
    Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType, ViewAccessLevel,
};
use futures::executor::block_on;
use loro::{ExportMode, LoroDoc};
use model_owner::Owner;
use office_assets_core::OfficeAssetOrchestrator;
use office_conformance::{check_package_invariants, diff_packages};
use opc_core::{BlobRef, ContentType, PartPath, Sha256Hex};
use permissions_types::share_permission::access_level::AccessLevel;
use sheets_core::{CellRef, CellValue, SheetEditOp};
use slides_core::SlideEditOp;
use uuid::Uuid;
use word_core::WordEditOp;

use super::{MAX_EDIT_ATTEMPTS, OfficeDocumentRuntime};
use crate::error::OfficeRuntimeError;
use crate::format::{
    OfficeFormat, SHEETS_CONTENT_TYPE, SHEETS_MACRO_CONTENT_TYPE, SLIDES_CONTENT_TYPE,
    WORD_CONTENT_TYPE,
};
use crate::models::{
    AppliedOfficeEdit, ExportedOfficeFile, OfficeEditOp, OfficeProjection, SyncedOfficeExport,
    UpgradeOutcome,
};
use crate::ports::{
    LegacyArchiveBytes, OfficeDocumentRecord, OfficeSyncRoomPort, RoomSnapshot, SignedRoomState,
};
use crate::test_support::{
    FakeAssetStore, FakeDocumentRepo, FakeLegacyArchiveStore, FakeSyncRoom,
    build_sheets_xlsx_with_media, build_slides_pptx_with_media, build_word_docx_with_media,
    edit_receipt, test_actor, test_token, view_receipt,
};

#[test]
fn lazy_upgrade_and_noop_export_preserve_v0_and_roundtrip_all_three_formats() {
    struct UpgradeCase {
        doc_id: &'static str,
        file_type: &'static str,
        owner: Owner,
        legacy_loc: DocumentContentLocation,
        expected_fmt: OfficeFormat,
        expected_ct: &'static str,
        v0_bytes: Vec<u8>,
    }

    block_on(async {
        let cases = vec![
            UpgradeCase {
                doc_id: "doc-word-bom",
                file_type: "docx",
                owner: Owner::User(test_actor()),
                legacy_loc: DocumentContentLocation::DocxBomParts,
                expected_fmt: OfficeFormat::Word,
                expected_ct: WORD_CONTENT_TYPE,
                v0_bytes: build_word_docx_with_media(),
            },
            UpgradeCase {
                doc_id: "doc-word-pdf",
                file_type: "DOCX",
                owner: Owner::Team(Uuid::new_v4()),
                legacy_loc: DocumentContentLocation::ConvertedPdf,
                expected_fmt: OfficeFormat::Word,
                expected_ct: WORD_CONTENT_TYPE,
                v0_bytes: build_word_docx_with_media(),
            },
            UpgradeCase {
                doc_id: "doc-slides",
                file_type: "pptx",
                owner: Owner::Team(Uuid::new_v4()),
                legacy_loc: DocumentContentLocation::ObjectStorage,
                expected_fmt: OfficeFormat::Slides,
                expected_ct: SLIDES_CONTENT_TYPE,
                v0_bytes: build_slides_pptx_with_media(),
            },
            UpgradeCase {
                doc_id: "doc-sheets",
                file_type: "xlsx",
                owner: Owner::User(test_actor()),
                legacy_loc: DocumentContentLocation::ObjectStorage,
                expected_fmt: OfficeFormat::Sheets,
                expected_ct: SHEETS_CONTENT_TYPE,
                v0_bytes: build_sheets_xlsx_with_media(),
            },
        ];

        for UpgradeCase {
            doc_id,
            file_type,
            owner,
            legacy_loc,
            expected_fmt,
            expected_ct,
            v0_bytes,
        } in cases
        {
            let events = Arc::new(Mutex::new(Vec::new()));
            let repo = FakeDocumentRepo::default();
            repo.insert(OfficeDocumentRecord {
                document_id: doc_id.to_owned(),
                owner,
                file_type: Some(file_type.to_owned()),
                content: DocumentContent::ready(legacy_loc),
            });
            let legacy = FakeLegacyArchiveStore::default();
            legacy.insert(doc_id, LegacyArchiveBytes::Ready(v0_bytes.clone()));
            let sync = FakeSyncRoom::with_events(Arc::clone(&events));
            let assets = FakeAssetStore::with_events(Arc::clone(&events));
            let runtime = OfficeDocumentRuntime::new(
                repo.clone(),
                legacy.clone(),
                sync.clone(),
                OfficeAssetOrchestrator::new(assets.clone()),
            );

            let receipt = view_receipt(EntityType::Document, doc_id);
            let outcome = runtime.ensure_upgraded(&receipt).await.expect("upgrade");
            assert_eq!(
                outcome,
                UpgradeOutcome::Upgraded {
                    format: expected_fmt,
                    staged_assets: 1,
                }
            );
            assert_eq!(
                repo.content(doc_id),
                Some(DocumentContent::ready(DocumentContentLocation::SyncService))
            );
            assert_eq!(
                legacy.snapshot_bytes(doc_id).as_deref(),
                Some(v0_bytes.as_slice()),
                "immutable v0 archive must stay untouched"
            );

            // Embedded binaries MUST be uploaded strictly before room initialization, scoped to document_id.
            let recorded_events = events.lock().expect("lock").clone();
            let put_pos = recorded_events
                .iter()
                .position(|e| e.starts_with("put_blob:"))
                .expect("put_blob recorded");
            let init_pos = recorded_events
                .iter()
                .position(|e| e.starts_with("init_room:"))
                .expect("init_room recorded");
            assert!(
                put_pos < init_pos,
                "binary asset must upload before room init: {recorded_events:?}"
            );
            assert_eq!(assets.recorded_scopes(), vec![doc_id.to_owned()]);

            // No-op export produces byte-identical OPC parts and canonical OOXML MIME type.
            let exported = runtime.export_office_file(&receipt).await.expect("export");
            assert_eq!(exported.format, expected_fmt);
            assert_eq!(exported.content_type.as_str(), expected_ct);
            assert_eq!(exported.version.as_deref(), Some("v1"));

            let before_pkg = check_package_invariants(&v0_bytes, "v0").expect("v0 valid");
            let after_pkg = check_package_invariants(&exported.bytes, "exported").expect("valid");
            let diffs = diff_packages(&before_pkg, &after_pkg);
            assert!(
                diffs.is_empty(),
                "expected byte-identical no-op roundtrip for {doc_id}, got diffs: {diffs:?}"
            );
        }
    });
}

#[test]
fn upgrade_is_idempotent_across_already_synced_reconciled_and_concurrent_race() {
    block_on(async {
        let actor = test_actor();
        let v0 = build_word_docx_with_media();

        // 1. AlreadySynced: room exists & metadata already SyncService/Ready.
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-synced".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::SyncService),
        });
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let seed_doc = LoroDoc::new();
        seed_doc
            .get_map("docxMeta")
            .insert("formatVersion", 3.0_f64)
            .expect("insert formatVersion");
        seed_doc
            .get_map("wordParts")
            .insert("/word/document.xml", "<!--docx-blocks-->")
            .expect("insert wordParts");
        seed_doc.commit();
        sync.seed_room(
            "doc-synced",
            &seed_doc.export(ExportMode::Snapshot).expect("snap"),
        );
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );
        let outcome = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-synced"))
            .await
            .expect("already synced");
        assert_eq!(outcome, UpgradeOutcome::AlreadySynced);
        assert_eq!(repo.mark_synced_calls(), 0);
        assert_eq!(legacy.read_calls(), 0);

        // 2. MetadataReconciled: room exists, metadata still legacy.
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-reconcile".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::DocxBomParts),
        });
        sync.seed_room(
            "doc-reconcile",
            &seed_doc.export(ExportMode::Snapshot).expect("snap"),
        );
        let outcome = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-reconcile"))
            .await
            .expect("reconcile");
        assert_eq!(outcome, UpgradeOutcome::MetadataReconciled);
        assert_eq!(repo.mark_synced_calls(), 1);
        assert_eq!(
            repo.content("doc-reconcile"),
            Some(DocumentContent::ready(DocumentContentLocation::SyncService))
        );

        // 3. Concurrent opener race: initialize_room answers AlreadyExists.
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-race".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::DocxBomParts),
        });
        legacy.insert("doc-race", LegacyArchiveBytes::Ready(v0));
        sync.arm_init_race(
            "doc-race",
            seed_doc.export(ExportMode::Snapshot).expect("snap"),
        );
        let outcome = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-race"))
            .await
            .expect("race idempotent");
        assert_eq!(outcome, UpgradeOutcome::AlreadySynced);
        assert_eq!(sync.init_calls(), 1);
        assert_eq!(
            repo.content("doc-race"),
            Some(DocumentContent::ready(DocumentContentLocation::SyncService))
        );
    });
}

#[test]
fn handles_pending_missing_not_found_and_unsupported_types() {
    block_on(async {
        let actor = test_actor();
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-pending".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::pending(),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-missing-v0".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-pdf".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("pdf".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });

        let legacy = FakeLegacyArchiveStore::default();
        legacy.insert("doc-pending", LegacyArchiveBytes::Pending);
        legacy.insert("doc-missing-v0", LegacyArchiveBytes::Missing);

        let runtime = OfficeDocumentRuntime::new(
            repo,
            legacy,
            FakeSyncRoom::default(),
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "no-such-doc"))
            .await
            .expect_err("missing doc");
        assert!(matches!(err, OfficeRuntimeError::NotFound));

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-pdf"))
            .await
            .expect_err("pdf unsupported");
        assert!(matches!(err, OfficeRuntimeError::UnsupportedFileType));

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-pending"))
            .await
            .expect_err("pending archive");
        assert!(matches!(err, OfficeRuntimeError::LegacyArchivePending));

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-missing-v0"))
            .await
            .expect_err("missing archive");
        assert!(matches!(err, OfficeRuntimeError::LegacyArchiveMissing));
    });
}

#[test]
fn projects_and_edits_word_slides_and_sheets_with_surgical_export_parity() {
    block_on(async {
        let actor = test_actor();
        let token = test_token();
        let repo = FakeDocumentRepo::default();
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        // Word: project -> edit -> export
        repo.insert(OfficeDocumentRecord {
            document_id: "w1".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::DocxBomParts),
        });
        legacy.insert(
            "w1",
            LegacyArchiveBytes::Ready(build_word_docx_with_media()),
        );
        let word_proj = runtime
            .project_office_document(&view_receipt(EntityType::Document, "w1"))
            .await
            .expect("word project");
        assert_eq!(word_proj.extension, "docx");
        let block_id = match word_proj.projection {
            OfficeProjection::Word(p) => {
                assert!(p.plain_text().contains("Hello Word"));
                p.blocks[0].block_id.clone()
            }
            other => panic!("expected Word projection, got {other:?}"),
        };
        let applied = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "w1"),
                &token,
                &OfficeEditOp::Word(WordEditOp::ReplaceBlockText {
                    block_id,
                    text: "Updated Word".to_owned(),
                }),
                &[],
            )
            .await
            .expect("word edit");
        assert_eq!(applied.format, OfficeFormat::Word);
        assert!(!applied.revision.is_empty());
        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "w1"))
            .await
            .expect("word export");
        let pkg = check_package_invariants(&exported.bytes, "word_edited").expect("valid");
        let doc_raw = pkg
            .read_part(&PartPath::parse("/word/document.xml").expect("p"))
            .expect("read");
        let doc_xml = std::str::from_utf8(doc_raw.as_ref()).expect("utf8");
        assert!(doc_xml.contains("Updated Word"));

        // Slides: project -> edit -> export
        repo.insert(OfficeDocumentRecord {
            document_id: "p1".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        legacy.insert(
            "p1",
            LegacyArchiveBytes::Ready(build_slides_pptx_with_media()),
        );
        let slides_proj = runtime
            .project_office_document(&view_receipt(EntityType::Document, "p1"))
            .await
            .expect("slides project");
        assert_eq!(slides_proj.extension, "pptx");
        let (slide_id, shape_id) = match slides_proj.projection {
            OfficeProjection::Slides(deck) => {
                assert_eq!(deck.slides[0].shapes[0].paragraphs, vec!["Hello Slides"]);
                (
                    deck.slides[0].slide_id.clone(),
                    deck.slides[0].shapes[0].shape_id.clone(),
                )
            }
            other => panic!("expected Slides projection, got {other:?}"),
        };
        runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "p1"),
                &token,
                &OfficeEditOp::Slides(SlideEditOp::ReplaceShapeText {
                    slide_id,
                    shape_id,
                    paragraphs: vec!["Updated Slides".to_owned()],
                }),
                &[],
            )
            .await
            .expect("slides edit");
        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "p1"))
            .await
            .expect("slides export");
        let pkg = check_package_invariants(&exported.bytes, "slides_edited").expect("valid");
        let slide_raw = pkg
            .read_part(&PartPath::parse("/ppt/slides/slide1.xml").expect("p"))
            .expect("read");
        let slide_xml = std::str::from_utf8(slide_raw.as_ref()).expect("utf8");
        assert!(slide_xml.contains("Updated Slides"));

        // Sheets: project -> edit -> export
        repo.insert(OfficeDocumentRecord {
            document_id: "s1".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("xlsx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        legacy.insert(
            "s1",
            LegacyArchiveBytes::Ready(build_sheets_xlsx_with_media()),
        );
        let sheets_proj = runtime
            .project_office_document(&view_receipt(EntityType::Document, "s1"))
            .await
            .expect("sheets project");
        assert_eq!(sheets_proj.extension, "xlsx");
        let sheet_id = match sheets_proj.projection {
            OfficeProjection::Sheets(wb) => {
                assert_eq!(wb.sheets[0].name.as_str(), "Summary");
                wb.sheets[0].sheet_id.clone()
            }
            other => panic!("expected Sheets projection, got {other:?}"),
        };
        runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "s1"),
                &token,
                &OfficeEditOp::Sheets(SheetEditOp::SetCell {
                    sheet_id,
                    cell: CellRef::parse("B2").expect("cell"),
                    value: CellValue::Number(99.5),
                }),
                &[],
            )
            .await
            .expect("sheets edit");
        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "s1"))
            .await
            .expect("sheets export");
        let pkg = check_package_invariants(&exported.bytes, "sheets_edited").expect("valid");
        let sheet_raw = pkg
            .read_part(&PartPath::parse("/xl/worksheets/sheet1.xml").expect("p"))
            .expect("read");
        let sheet_xml = std::str::from_utf8(sheet_raw.as_ref()).expect("utf8");
        assert!(sheet_xml.contains("99.5"));
    });
}

#[test]
fn apply_edit_rejects_format_mismatch_before_side_effects_and_retries_409_without_reuploading() {
    block_on(async {
        let actor = test_actor();
        let token = test_token();
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-word".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::DocxBomParts),
        });
        let legacy = FakeLegacyArchiveStore::default();
        legacy.insert(
            "doc-word",
            LegacyArchiveBytes::Ready(build_word_docx_with_media()),
        );
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();
        let runtime = OfficeDocumentRuntime::new(
            repo,
            legacy,
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        let png_ct = ContentType::parse("image/png").expect("ct");
        let replacement_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 77, 88, 99];

        // 1. Format mismatch fails closed BEFORE room init or media staging.
        let err = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "doc-word"),
                &token,
                &OfficeEditOp::Slides(SlideEditOp::ReplaceMediaAsset {
                    part_path: PartPath::parse("/ppt/media/image1.png").expect("p"),
                    bytes: replacement_png.clone(),
                    content_type: png_ct.clone(),
                }),
                &[(
                    Some("/ppt/media/image1.png".to_owned()),
                    png_ct.clone(),
                    replacement_png.clone(),
                )],
            )
            .await
            .expect_err("mismatched op must be rejected");
        assert!(matches!(err, OfficeRuntimeError::UnsupportedFileType));
        assert_eq!(sync.init_calls(), 0);
        assert_eq!(assets.put_calls(), 0);

        // Upgrade first so we can count media uploads during edit retries cleanly.
        runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "doc-word"))
            .await
            .expect("upgrade");
        let uploads_after_upgrade = assets.put_calls();
        assert_eq!(uploads_after_upgrade, 1);

        // 2. Single 409 conflict retries and succeeds on attempt 2, uploading new media only ONCE.
        sync.force_conflicts(1);
        let applied = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "doc-word"),
                &token,
                &OfficeEditOp::Word(WordEditOp::ReplaceMediaAsset {
                    part_path: PartPath::parse("/word/media/image1.png").expect("p"),
                    bytes: replacement_png.clone(),
                    content_type: png_ct.clone(),
                }),
                &[(
                    Some("/word/media/image1.png".to_owned()),
                    png_ct.clone(),
                    replacement_png.clone(),
                )],
            )
            .await
            .expect("retry succeeds on attempt 2");
        assert_eq!(applied.format, OfficeFormat::Word);
        assert_eq!(sync.update_calls(), 2);
        assert_eq!(
            assets.put_calls(),
            uploads_after_upgrade + 1,
            "media must be staged once before retry loop and deduplicated"
        );

        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "doc-word"))
            .await
            .expect("export");
        let pkg = check_package_invariants(&exported.bytes, "media_replaced").expect("valid");
        assert_eq!(
            pkg.read_part(&PartPath::parse("/word/media/image1.png").expect("p"))
                .expect("read")
                .as_ref(),
            replacement_png.as_slice()
        );

        // 3. MAX_EDIT_ATTEMPTS consecutive conflicts return ConflictBusy.
        let before_updates = sync.update_calls();
        let before_uploads = assets.put_calls();
        sync.force_conflicts(MAX_EDIT_ATTEMPTS);
        let second_png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 11, 22, 33];
        let err = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "doc-word"),
                &token,
                &OfficeEditOp::Word(WordEditOp::ReplaceMediaAsset {
                    part_path: PartPath::parse("/word/media/image1.png").expect("p"),
                    bytes: second_png,
                    content_type: png_ct,
                }),
                &[],
            )
            .await
            .expect_err("exhausted retries");
        assert!(matches!(err, OfficeRuntimeError::ConflictBusy));
        assert_eq!(sync.update_calls(), before_updates + MAX_EDIT_ATTEMPTS);
        assert_eq!(
            assets.put_calls(),
            before_uploads + 1,
            "3 retries must upload replacement media only once"
        );
    });
}

#[test]
fn rejects_non_document_entity_access_receipts_on_every_method() {
    block_on(async {
        let token = test_token();
        let runtime = OfficeDocumentRuntime::new(
            FakeDocumentRepo::default(),
            FakeLegacyArchiveStore::default(),
            FakeSyncRoom::default(),
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );

        let wrong_view = view_receipt(EntityType::Project, "proj-1");
        let wrong_edit = edit_receipt(EntityType::Project, "proj-1");

        assert!(matches!(
            runtime.ensure_upgraded(&wrong_view).await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
        assert!(matches!(
            runtime.export_office_file(&wrong_view).await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
        assert!(matches!(
            runtime.project_office_document(&wrong_view).await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
        assert!(matches!(
            runtime
                .get_office_asset(&wrong_view, Sha256Hex::digest(b"x").as_str())
                .await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
        assert!(matches!(
            runtime
                .put_office_asset(&wrong_edit, "image/png", b"x".to_vec())
                .await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
        assert!(matches!(
            runtime
                .apply_office_edit(
                    &wrong_edit,
                    &token,
                    &OfficeEditOp::Word(WordEditOp::DeleteBlock {
                        block_id: word_core::BlockId::parse("b1").expect("id"),
                    }),
                    &[],
                )
                .await,
            Err(OfficeRuntimeError::Unauthorized)
        ));
    });
}

#[test]
fn debug_formatting_redacts_document_and_snapshot_bytes() {
    let secret = b"TOP_SECRET_DOCUMENT_BYTES".to_vec();
    let legacy = LegacyArchiveBytes::Ready(secret.clone());
    assert!(!format!("{legacy:?}").contains("TOP_SECRET"));

    let snap = RoomSnapshot {
        snapshot: secret.clone(),
        version: Some("v1".to_owned()),
    };
    assert!(!format!("{snap:?}").contains("TOP_SECRET"));

    let signed = SignedRoomState {
        snapshot: secret.clone(),
        revision: secret.clone(),
    };
    assert!(!format!("{signed:?}").contains("TOP_SECRET"));

    let exported = ExportedOfficeFile {
        format: OfficeFormat::Word,
        extension: "docx",
        content_type: OfficeFormat::Word.content_type(),
        bytes: secret.clone(),
        version: Some("v1".to_owned()),
    };
    assert!(!format!("{exported:?}").contains("TOP_SECRET"));

    let applied = AppliedOfficeEdit {
        format: OfficeFormat::Word,
        extension: "docx",
        summary: opc_core::EditSummary {
            touched_parts: vec![],
            version: "v2".to_owned(),
        },
        revision: secret,
    };
    assert!(!format!("{applied:?}").contains("TOP_SECRET"));
}

#[test]
fn missing_room_for_sync_service_doc_never_clobbers_from_v0_archive() {
    block_on(async {
        let actor = test_actor();
        let v0 = build_word_docx_with_media();
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "sync-ready-missing-room".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::SyncService),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "sync-pending-missing-room".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::pending_at(DocumentContentLocation::SyncService),
        });

        // Immutable v0 archives still sit in legacy storage; runtime must NEVER re-import them.
        let legacy = FakeLegacyArchiveStore::default();
        legacy.insert(
            "sync-ready-missing-room",
            LegacyArchiveBytes::Ready(v0.clone()),
        );
        legacy.insert(
            "sync-pending-missing-room",
            LegacyArchiveBytes::Ready(build_slides_pptx_with_media()),
        );
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        let err = runtime
            .ensure_upgraded(&view_receipt(
                EntityType::Document,
                "sync-ready-missing-room",
            ))
            .await
            .expect_err("ready SyncService doc with missing room must fail closed");
        assert!(matches!(err, OfficeRuntimeError::InvalidRoomState(_)));

        let err = runtime
            .ensure_upgraded(&view_receipt(
                EntityType::Document,
                "sync-pending-missing-room",
            ))
            .await
            .expect_err("pending SyncService doc with missing room must return Pending");
        assert!(matches!(err, OfficeRuntimeError::LegacyArchivePending));

        assert_eq!(legacy.read_calls(), 0, "must never read v0 archive");
        assert_eq!(sync.init_calls(), 0, "must never initialize room from v0");
        assert_eq!(assets.put_calls(), 0, "must never upload assets");
        assert_eq!(repo.mark_synced_calls(), 0);
    });
}

#[test]
fn failed_document_content_state_fails_closed_with_or_without_room() {
    block_on(async {
        let actor = test_actor();
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "failed-no-room".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::failed(DocumentContentFailure::PasswordProtected),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "failed-with-room".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::failed(DocumentContentFailure::Damaged),
        });

        let legacy = FakeLegacyArchiveStore::default();
        legacy.insert(
            "failed-no-room",
            LegacyArchiveBytes::Ready(build_word_docx_with_media()),
        );
        let sync = FakeSyncRoom::default();
        let seed_doc = LoroDoc::new();
        sync.seed_room(
            "failed-with-room",
            &seed_doc.export(ExportMode::Snapshot).expect("snap"),
        );

        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "failed-no-room"))
            .await
            .expect_err("failed doc without room must fail closed");
        assert!(matches!(
            err,
            OfficeRuntimeError::LegacyArchiveFailed(Some(
                DocumentContentFailure::PasswordProtected
            ))
        ));

        let err = runtime
            .ensure_upgraded(&view_receipt(EntityType::Document, "failed-with-room"))
            .await
            .expect_err("failed doc with room must fail closed without marking synced");
        assert!(matches!(
            err,
            OfficeRuntimeError::LegacyArchiveFailed(Some(DocumentContentFailure::Damaged))
        ));

        assert_eq!(repo.mark_synced_calls(), 0);
        assert_eq!(legacy.read_calls(), 0);
        assert_eq!(sync.init_calls(), 0);
    });
}

#[test]
fn supports_xlsm_public_link_open_unified_export_routing_and_document_scoped_assets() {
    block_on(async {
        let repo = FakeDocumentRepo::default();
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        // Team-owned .xlsm document opened by an unauthenticated public-link viewer (no MacroUserIdStr).
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-xlsm".to_owned(),
            owner: Owner::Team(Uuid::new_v4()),
            file_type: Some("xlsm".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-other".to_owned(),
            owner: Owner::Team(Uuid::new_v4()),
            file_type: Some("xlsx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        legacy.insert(
            "doc-xlsm",
            LegacyArchiveBytes::Ready(build_sheets_xlsx_with_media()),
        );

        let public_view = EntityAccessReceipt::<ViewAccessLevel>::try_new(
            EntityAccessAuth::Unauthenticated,
            Entity {
                entity_id: "doc-xlsm".to_owned(),
                entity_type: EntityType::Document,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::View,
            },
        )
        .expect("public link view receipt");

        // Before upgrade, export_synced_office_file_if_unified reports NotSynced.
        assert_eq!(
            runtime
                .export_synced_office_file_if_unified(&public_view)
                .await
                .expect("not synced"),
            SyncedOfficeExport::NotSynced
        );

        let opened = runtime
            .open_office_document(&public_view)
            .await
            .expect("public link upgrade succeeds");
        assert_eq!(opened.format, OfficeFormat::Sheets);
        assert_eq!(opened.extension, "xlsm");
        assert_eq!(
            opened.content_location,
            DocumentContentLocation::SyncService
        );

        let SyncedOfficeExport::Exported(exported) = runtime
            .export_synced_office_file_if_unified(&public_view)
            .await
            .expect("unified export")
        else {
            panic!("expected Exported");
        };
        assert_eq!(exported.extension, "xlsm");
        assert_eq!(exported.content_type.as_str(), SHEETS_MACRO_CONTENT_TYPE);

        // Legacy docxMeta room must report LegacySchema so GET /export falls back safely.
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-legacy-room".to_owned(),
            owner: Owner::User(test_actor()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::SyncService),
        });
        let legacy_doc = LoroDoc::new();
        legacy_doc
            .get_map("docxMeta")
            .insert("formatVersion", 2_i64)
            .expect("insert");
        legacy_doc.commit();
        sync.seed_room(
            "doc-legacy-room",
            &legacy_doc.export(ExportMode::Snapshot).expect("snap"),
        );
        assert_eq!(
            runtime
                .export_synced_office_file_if_unified(&view_receipt(
                    EntityType::Document,
                    "doc-legacy-room"
                ))
                .await
                .expect("legacy check"),
            SyncedOfficeExport::LegacySchema
        );

        // Direct asset upload + download works for doc-xlsm and blocks cross-doc IDOR on doc-other.
        let img = b"\x89PNG\r\n\x1a\ndirect-asset".to_vec();
        let desc = runtime
            .put_office_asset(
                &edit_receipt(EntityType::Document, "doc-xlsm"),
                "image/png",
                img.clone(),
            )
            .await
            .expect("put asset");
        assert_eq!(desc.blob_ref, BlobRef::from_document_sha256(&desc.sha256));

        let verified = runtime
            .get_office_asset(&public_view, desc.sha256.as_str())
            .await
            .expect("public link viewer can read doc-xlsm asset");
        assert_eq!(verified.bytes, img);
        assert_eq!(verified.content_type.as_str(), "image/png");

        assert!(matches!(
            runtime
                .get_office_asset(
                    &view_receipt(EntityType::Document, "doc-other"),
                    desc.sha256.as_str()
                )
                .await,
            Err(OfficeRuntimeError::Asset(
                office_assets_core::OfficeAssetError::NotFound(_)
            ))
        ));

        assert!(matches!(
            runtime.get_office_asset(&public_view, "not-a-sha256").await,
            Err(OfficeRuntimeError::InvalidAsset(_))
        ));
        assert!(matches!(
            runtime
                .put_office_asset(
                    &edit_receipt(EntityType::Document, "doc-xlsm"),
                    "image/png",
                    Vec::new()
                )
                .await,
            Err(OfficeRuntimeError::InvalidAsset(_))
        ));
    });
}

#[test]
fn legacy_v2_and_v1_docx_rooms_migrate_in_place_to_v3_preserving_edits_and_marks() {
    block_on(async {
        let actor = test_actor();
        let v0_docx = build_word_docx_with_media();

        // 1. Seed a legacy v2 room with inline `b64:` binary media, a user edit, and a `docxMarks` entry.
        let v2_state = docx_engine::Document::open(v0_docx.clone())
            .expect("open v0")
            .collab_state()
            .expect("legacy v2 collab_state");
        assert!(
            v2_state.parts.values().any(|v| v.starts_with("b64:")),
            "legacy v2 state should contain inline b64: media"
        );
        let v2_doc = LoroDoc::new();
        docx_engine::collab::loro::write_state(&v2_doc, &v2_state).expect("write");
        // Downgrade formatVersion to 2.0 and add a comment mark to simulate an existing dev room.
        v2_doc
            .get_map("docxMeta")
            .insert("formatVersion", 2.0_f64)
            .expect("v2");
        v2_doc
            .get_map("docxMarks")
            .insert("thread-1", r#"{"block":"b1","from":0,"to":5}"#)
            .expect("mark");
        v2_doc.commit();

        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-v2-migrate".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ConvertedPdf),
        });
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        sync.seed_room(
            "doc-v2-migrate",
            &v2_doc.export(ExportMode::Snapshot).expect("snap"),
        );
        let assets = FakeAssetStore::default();
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        let opened = runtime
            .open_office_document(&view_receipt(EntityType::Document, "doc-v2-migrate"))
            .await
            .expect("v2 in-place migration succeeds");
        assert_eq!(opened.outcome, UpgradeOutcome::MetadataReconciled);
        assert_eq!(legacy.read_calls(), 0, "must never clobber from v0 S3");
        assert_eq!(assets.put_calls(), 1, "b64 image staged to private S3");

        // Verify migrated room is v3, has zero b64:, kept docxMarks, and exports cleanly!
        let snap = sync
            .read_current_state("doc-v2-migrate")
            .await
            .expect("read")
            .expect("present")
            .snapshot;
        let migrated = LoroDoc::new();
        migrated.import(&snap).expect("import");
        assert!(crate::format::has_unified_office_schema(
            OfficeFormat::Word,
            &migrated
        ));
        assert!(!docx_engine::collab::loro::has_legacy_b64_parts(&migrated));
        assert!(migrated.get_map("docxMarks").get("thread-1").is_some());
        assert!(!migrated.get_map("opcAssets").is_empty());

        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "doc-v2-migrate"))
            .await
            .expect("export migrated v3 room");
        let _ = check_package_invariants(&exported.bytes, "migrated_v2_export").expect("valid");

        // 2. Seed a legacy v1 room (`docxBlocks`/`docxOrder`/`docxParts`) and verify in-place v1->v3 migration.
        let v1_doc = LoroDoc::new();
        v1_doc
            .get_map("docxMeta")
            .insert("formatVersion", 1.0_f64)
            .expect("v1");
        let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
        v1_doc
            .get_map("docxParts")
            .insert(
                "[Content_Types].xml",
                r#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#,
            )
            .expect("ct");
        v1_doc
            .get_map("docxParts")
            .insert(
                "_rels/.rels",
                r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#,
            )
            .expect("rels");
        v1_doc
            .get_map("docxParts")
            .insert(
                "word/document.xml",
                format!(r#"<?xml version="1.0"?><w:document {ns}><w:body><!--macro-docx-blocks--><w:sectPr/></w:body></w:document>"#),
            )
            .expect("doc");
        v1_doc
            .get_map("docxBlocks")
            .insert(
                "legacy-p1",
                format!(r#"<w:p {ns}><w:r><w:t>Preserved V1 Edit</w:t></w:r></w:p>"#),
            )
            .expect("blk");
        v1_doc
            .get_map("docxOrder")
            .insert("legacy-p1", "a0")
            .expect("ord");
        v1_doc.commit();

        repo.insert(OfficeDocumentRecord {
            document_id: "doc-v1-migrate".to_owned(),
            owner: Owner::User(actor),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ConvertedPdf),
        });
        sync.seed_room(
            "doc-v1-migrate",
            &v1_doc.export(ExportMode::Snapshot).expect("snap"),
        );

        let opened_v1 = runtime
            .open_office_document(&view_receipt(EntityType::Document, "doc-v1-migrate"))
            .await
            .expect("v1 in-place migration succeeds");
        assert_eq!(opened_v1.outcome, UpgradeOutcome::MetadataReconciled);

        let proj_v1 = runtime
            .project_office_document(&view_receipt(EntityType::Document, "doc-v1-migrate"))
            .await
            .expect("project migrated v1 room");
        let OfficeProjection::Word(word_proj) = proj_v1.projection else {
            panic!("expected word projection");
        };
        assert!(word_proj.plain_text().contains("Preserved V1 Edit"));
    });
}

#[test]
fn legacy_docx_meta_and_pptx_meta_rooms_are_not_reconciled_to_sync_service() {
    block_on(async {
        let actor = test_actor();
        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "legacy-docx".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ConvertedPdf),
        });
        repo.insert(OfficeDocumentRecord {
            document_id: "legacy-pptx".to_owned(),
            owner: Owner::User(actor.clone()),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });

        let sync = FakeSyncRoom::default();
        let legacy_docx_doc = LoroDoc::new();
        legacy_docx_doc
            .get_map("docxMeta")
            .insert("version", 1i64)
            .expect("docxMeta");
        sync.seed_room(
            "legacy-docx",
            &legacy_docx_doc.export(ExportMode::Snapshot).expect("snap"),
        );

        let legacy_pptx_doc = LoroDoc::new();
        legacy_pptx_doc
            .get_map("pptxMeta")
            .insert("version", 1i64)
            .expect("pptxMeta");
        sync.seed_room(
            "legacy-pptx",
            &legacy_pptx_doc.export(ExportMode::Snapshot).expect("snap"),
        );

        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            FakeLegacyArchiveStore::default(),
            sync,
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );

        assert!(matches!(
            runtime
                .open_office_document(&view_receipt(EntityType::Document, "legacy-docx"))
                .await,
            Err(OfficeRuntimeError::LegacyRoomSchema)
        ));
        assert!(matches!(
            runtime
                .project_office_document(&view_receipt(EntityType::Document, "legacy-pptx"))
                .await,
            Err(OfficeRuntimeError::LegacyRoomSchema)
        ));

        // Postgres metadata MUST NOT have been flipped to SyncService.
        assert_eq!(repo.mark_synced_calls(), 0);
        assert_eq!(
            repo.content("legacy-docx"),
            Some(DocumentContent::ready(
                DocumentContentLocation::ConvertedPdf
            ))
        );
        assert_eq!(
            repo.content("legacy-pptx"),
            Some(DocumentContent::ready(
                DocumentContentLocation::ObjectStorage
            ))
        );
    });
}

#[test]
fn client_induced_engine_edit_errors_classify_as_not_found_or_invalid_request() {
    block_on(async {
        let actor = test_actor();
        let token = test_token();
        let repo = FakeDocumentRepo::default();
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let runtime = OfficeDocumentRuntime::new(
            repo.clone(),
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(FakeAssetStore::default()),
        );

        repo.insert(OfficeDocumentRecord {
            document_id: "err-xlsm".to_owned(),
            owner: Owner::User(actor),
            file_type: Some("xlsm".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ObjectStorage),
        });
        legacy.insert(
            "err-xlsm",
            LegacyArchiveBytes::Ready(build_sheets_xlsx_with_media()),
        );

        let projected = runtime
            .project_office_document(&view_receipt(EntityType::Document, "err-xlsm"))
            .await
            .expect("project xlsm");
        assert_eq!(projected.extension, "xlsm");
        let sheet_id = match projected.projection {
            OfficeProjection::Sheets(wb) => wb.sheets[0].sheet_id.clone(),
            other => panic!("expected sheets projection, got {other:?}"),
        };

        // Missing target sheet -> NotFound (404).
        let err = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "err-xlsm"),
                &token,
                &OfficeEditOp::Sheets(SheetEditOp::SetCell {
                    sheet_id: sheets_core::SheetId::parse("nonexistent-sheet").expect("id"),
                    cell: CellRef::parse("A1").expect("cell"),
                    value: CellValue::Text("x".to_owned()),
                }),
                &[],
            )
            .await
            .expect_err("missing sheet must be NotFound");
        assert!(matches!(err, OfficeRuntimeError::NotFound), "got {err:?}");

        // Deleting the last remaining sheet -> InvalidRequest (400).
        let err = runtime
            .apply_office_edit(
                &edit_receipt(EntityType::Document, "err-xlsm"),
                &token,
                &OfficeEditOp::Sheets(SheetEditOp::DeleteSheet { sheet_id }),
                &[],
            )
            .await
            .expect_err("deleting last sheet must be InvalidRequest");
        assert!(
            matches!(err, OfficeRuntimeError::InvalidRequest(_)),
            "got {err:?}"
        );
    });
}

#[test]
fn apply_presentation_edit_updates_live_room_and_stages_new_media_with_cas_retry() {
    block_on(async {
        let actor = test_actor();
        let token = test_token();
        let repo = FakeDocumentRepo::default();
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();

        // Seed a format-3 room directly via pptx_engine so this test exercises the CAS loop
        // and opcAssets staging independently of legacy archive import.
        let mut seed_pres =
            pptx_engine::Presentation::open(build_slides_pptx_with_media()).expect("open");
        seed_pres.enable_collab_with(1, pptx_engine::collab::Layout::Assets);
        let seed_changes = seed_pres.collab_changes().expect("seed changes");
        let seed_entries = pptx_engine::collab::Entries::default();
        let pending = pptx_engine::collab::assets::pending_assets(&seed_entries, &seed_changes);
        let scope = office_assets_core::AssetDocumentScope::parse("pptx-cas").expect("scope");
        let orchestrator = OfficeAssetOrchestrator::new(assets.clone());
        let mut staged = orchestrator
            .stage_blobs(
                &scope,
                pending
                    .into_iter()
                    .map(|a| (Some(a.part), a.content_type, a.bytes))
                    .collect(),
            )
            .await
            .expect("stage seed");
        let offloaded =
            pptx_engine::collab::assets::offload(seed_changes, &seed_entries, &mut staged)
                .expect("offload");
        let doc = LoroDoc::new();
        pptx_engine::collab::loro::write_changes(&doc, &offloaded).expect("write");
        doc.commit();

        repo.insert(OfficeDocumentRecord {
            document_id: "pptx-cas".to_owned(),
            owner: Owner::User(actor),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::SyncService),
        });
        sync.seed_room("pptx-cas", &doc.export(ExportMode::Snapshot).expect("snap"));
        sync.force_conflicts(1);

        let runtime = OfficeDocumentRuntime::new(repo, legacy.clone(), sync.clone(), orchestrator);

        let slide_id = seed_pres.slides()[0].id;
        let ops: Vec<pptx_engine::EditOp> = serde_json::from_value(serde_json::json!([
            { "op": "setText", "slide": slide_id, "shape": 2, "text": "Edited via runtime" }
        ]))
        .expect("ops");
        let fonts = Arc::new(pptx_engine::font::FontDb::new());
        let applied = runtime
            .apply_presentation_edit(
                &edit_receipt(EntityType::Document, "pptx-cas"),
                &token,
                move |pres| {
                    pres.apply(&ops, &fonts)
                        .map_err(|err| OfficeRuntimeError::InvalidRequest(err.to_string()))
                },
            )
            .await
            .expect("apply_presentation_edit should succeed after 1 conflict");

        assert!(!applied.value.changed_slides.is_empty());
        assert_eq!(
            sync.update_calls(),
            2,
            "initial conflict + successful retry"
        );
        assert_eq!(legacy.read_calls(), 0);

        let updated_snap = sync
            .read_current_state("pptx-cas")
            .await
            .expect("read")
            .expect("present")
            .snapshot;
        let updated_doc = LoroDoc::new();
        updated_doc.import(&updated_snap).expect("import");
        assert!(crate::has_unified_office_schema(
            OfficeFormat::Slides,
            &updated_doc
        ));
        let entries = pptx_engine::collab::loro::read_entries(&updated_doc).expect("entries");
        let mut reopened = pptx_engine::Presentation::from_entries(entries, 9).expect("reopen");
        let text = reopened.outline().expect("outline").slides[0].shapes[0].paragraphs[0]
            .text
            .clone();
        assert_eq!(text, "Edited via runtime");
    });
}

#[test]
fn apply_presentation_edit_duplicate_slide_preserves_unhydrated_video_relationship() {
    block_on(async {
        let actor = test_actor();
        let token = test_token();
        let repo = FakeDocumentRepo::default();
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        let assets = FakeAssetStore::default();
        let orchestrator = OfficeAssetOrchestrator::new(assets.clone());

        let scope = office_assets_core::AssetDocumentScope::parse("pptx-video-dup").expect("scope");
        let video_bytes = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom".to_vec();
        let video_ct = ContentType::parse("video/mp4").expect("video/mp4");
        let video_desc = orchestrator
            .put_asset_bytes(&scope, video_bytes.clone(), &video_ct)
            .await
            .expect("upload video");

        // Import a real deck and attach an offloaded video/mp4 relationship to slide 1.
        let mut seed_pres =
            pptx_engine::Presentation::open(build_slides_pptx_with_media()).expect("open");
        seed_pres.enable_collab_with(1, pptx_engine::collab::Layout::Assets);
        let seed_changes = seed_pres.collab_changes().expect("seed changes");
        let seed_entries = pptx_engine::collab::Entries::default();
        let pending = pptx_engine::collab::assets::pending_assets(&seed_entries, &seed_changes);
        let mut staged = orchestrator
            .stage_blobs(
                &scope,
                pending
                    .into_iter()
                    .map(|a| (Some(a.part), a.content_type, a.bytes))
                    .collect(),
            )
            .await
            .expect("stage seed");
        let offloaded =
            pptx_engine::collab::assets::offload(seed_changes, &seed_entries, &mut staged)
                .expect("offload");
        let doc = LoroDoc::new();
        pptx_engine::collab::loro::write_changes(&doc, &offloaded).expect("write");
        doc.get_map(pptx_engine::collab::container::TYPES)
            .insert("default|mp4", "video/mp4")
            .expect("type");
        doc.get_map(pptx_engine::collab::container::OPC_ASSETS)
            .insert(
                "/ppt/media/clip.mp4",
                serde_json::to_string(&video_desc).expect("json").as_str(),
            )
            .expect("asset");
        doc.get_map(pptx_engine::collab::container::RELS)
            .insert(
                "/ppt/slides/_rels/slide1.xml.rels|rId20",
                r#"<Relationship Id="rId20" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/video" Target="../media/clip.mp4"/>"#,
            )
            .expect("rel");
        // Reference rId20 from a shape on slide 1 so `prune_rels` treats the video as in-use.
        doc.get_map(pptx_engine::collab::container::SHAPES)
            .insert(
                "/ppt/slides/slide1.xml|99",
                r#"<p:pic xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><p:nvPicPr><p:cNvPr id="99" name="Video 1"/><p:cNvPicPr/><p:nvPr><a:videoFile r:link="rId20"/></p:nvPr></p:nvPicPr><p:blipFill><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="100" cy="100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#,
            )
            .expect("video shape");
        doc.get_map(pptx_engine::collab::container::SHAPE_ORDER)
            .insert("/ppt/slides/slide1.xml|99", "z")
            .expect("video shape order");
        doc.commit();

        repo.insert(OfficeDocumentRecord {
            document_id: "pptx-video-dup".to_owned(),
            owner: Owner::User(actor),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::SyncService),
        });
        sync.seed_room(
            "pptx-video-dup",
            &doc.export(ExportMode::Snapshot).expect("snap"),
        );

        let runtime = OfficeDocumentRuntime::new(repo, legacy, sync, orchestrator);
        let slide_id = seed_pres.slides()[0].id;
        let ops = vec![pptx_engine::EditOp::DuplicateSlide { slide: slide_id }];
        let fonts = Arc::new(pptx_engine::font::FontDb::new());

        runtime
            .apply_presentation_edit(
                &edit_receipt(EntityType::Document, "pptx-video-dup"),
                &token,
                move |pres| {
                    pres.apply(&ops, &fonts)
                        .map_err(|err| OfficeRuntimeError::InvalidRequest(err.to_string()))
                },
            )
            .await
            .expect("duplicateSlide edit succeeds");

        let exported = runtime
            .export_office_file(&view_receipt(EntityType::Document, "pptx-video-dup"))
            .await
            .expect("export");
        let pkg = opc_core::OpcPackage::open(&exported.bytes).expect("open exported opc");
        assert_eq!(
            pkg.read_part(&PartPath::parse("/ppt/media/clip.mp4").expect("path"))
                .expect("video bytes")
                .as_ref(),
            video_bytes.as_slice()
        );
        let mut reopened = pptx_engine::Presentation::open(exported.bytes).expect("reopen");
        assert_eq!(reopened.slides().len(), 2);
        let dup_part = reopened.slides()[1].part.clone();
        let dup_rels = reopened.part_rels(&dup_part).expect("dup rels");
        assert!(
            dup_rels
                .iter()
                .any(|r| r.rel_type.ends_with("/video")
                    && dup_rels.resolve(r) == "/ppt/media/clip.mp4"),
            "exported duplicated slide must preserve video relationship"
        );
    });
}
