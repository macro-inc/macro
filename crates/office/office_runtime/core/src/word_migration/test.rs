use base64::{Engine, engine::general_purpose::STANDARD};
use documents_core::content::{DocumentContent, DocumentContentLocation};
use docx_engine::collab::container;
use entity_access_core::models::EntityType;
use futures::executor::block_on;
use loro::{ExportMode, LoroDoc};
use model_owner::Owner;
use office_assets_core::{
    AssetDocumentScope, AssetPolicy, OfficeAssetError, OfficeAssetOrchestrator,
};
use opc_core::AssetDescriptor;

use super::{WordMigrationPlan, build_v2_migration_update, inspect_word_room};
use crate::error::OfficeRuntimeError;
use crate::format::{OfficeFormat, has_unified_office_schema};
use crate::models::UpgradeOutcome;
use crate::ports::{OfficeDocumentRecord, OfficeSyncRoomPort};
use crate::service::OfficeDocumentRuntime;
use crate::test_support::{
    FakeAssetStore, FakeDocumentRepo, FakeLegacyArchiveStore, FakeSyncRoom, test_actor,
    view_receipt,
};

fn make_v2_doc(part_key: &str, part_val: &str, content_type_key: Option<(&str, &str)>) -> LoroDoc {
    let doc = LoroDoc::new();
    doc.get_map(container::META)
        .insert("formatVersion", 2.0_f64)
        .expect("formatVersion");
    doc.get_map(container::PARTS)
        .insert("/word/document.xml", "<w:document/>")
        .expect("main");
    doc.get_map(container::PARTS)
        .insert(part_key, part_val)
        .expect("media");
    if let Some((k, v)) = content_type_key {
        doc.get_map(container::TYPES).insert(k, v).expect("type");
    }
    doc.commit();
    doc
}

#[test]
fn corrupt_base64_in_word_parts_fails_closed() {
    let doc = make_v2_doc("/word/media/image1.png", "b64:!!!not-valid-b64!!!", None);
    let err = match inspect_word_room(&doc, AssetPolicy::default()) {
        Ok(_) => panic!("expected corrupt b64 to fail closed"),
        Err(err) => err,
    };
    assert!(
        matches!(err, OfficeRuntimeError::InvalidRoomState(ref msg) if msg.contains("invalid base64")),
        "unexpected error: {err:?}"
    );
}

#[test]
fn oversized_b64_asset_exceeding_policy_limit_returns_too_large() {
    let payload = vec![0x89_u8; 256];
    let encoded = format!("b64:{}", STANDARD.encode(&payload));
    let doc = make_v2_doc(
        "/word/media/huge.png",
        &encoded,
        Some(("default|png", "image/png")),
    );
    let tiny_policy = AssetPolicy::new(64, 128, 16).expect("valid policy");
    let err = match inspect_word_room(&doc, tiny_policy) {
        Ok(_) => panic!("expected oversized asset to be rejected"),
        Err(err) => err,
    };
    assert!(
        matches!(
            err,
            OfficeRuntimeError::Asset(OfficeAssetError::TooLarge {
                byte_len: 256,
                limit: 64
            })
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn word_parts_key_without_leading_slash_normalizes_to_canonical_opc_assets_key() {
    let png = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    let encoded = format!("b64:{}", STANDARD.encode(&png));
    let doc = make_v2_doc(
        "word/media/no_slash.png",
        &encoded,
        Some(("override|/word/media/no_slash.png", "image/png")),
    );

    let plan = inspect_word_room(&doc, AssetPolicy::default()).expect("inspect");
    let WordMigrationPlan::V2InPlace { b64_parts } = plan else {
        panic!("expected V2InPlace");
    };
    assert_eq!(b64_parts.len(), 1);
    assert_eq!(b64_parts[0].0, "word/media/no_slash.png");
    assert_eq!(b64_parts[0].1.as_str(), "image/png");

    let mut staged = block_on(async {
        let orchestrator = OfficeAssetOrchestrator::new(FakeAssetStore::default());
        let scope = AssetDocumentScope::parse("doc-no-slash").expect("scope");
        let items = b64_parts
            .iter()
            .map(|(k, ct, bytes)| (Some(k.clone()), ct.clone(), bytes.clone()))
            .collect();
        orchestrator
            .stage_blobs(&scope, items)
            .await
            .expect("stage")
    });
    let delta = build_v2_migration_update(&doc, &b64_parts, &mut staged).expect("migrate");
    assert!(!delta.is_empty());

    assert!(has_unified_office_schema(OfficeFormat::Word, &doc));
    assert!(
        doc.get_map(container::PARTS)
            .get("word/media/no_slash.png")
            .is_none(),
        "original key without leading slash must be deleted from wordParts"
    );
    let raw_desc = doc
        .get_map(container::OPC_ASSETS)
        .get("/word/media/no_slash.png")
        .expect("canonical key written to opcAssets")
        .into_value()
        .expect("value")
        .into_string()
        .expect("string");
    let desc: AssetDescriptor = serde_json::from_str(&raw_desc).expect("descriptor json");
    assert_eq!(desc.content_type.as_str(), "image/png");
    assert_eq!(desc.byte_len, png.len() as u64);
}

#[test]
fn v2_to_v3_migration_retries_after_409_conflict_and_succeeds() {
    block_on(async {
        let png = vec![0x89, 0x50, 0x4e, 0x47, 1, 2, 3, 4];
        let v2_doc = make_v2_doc(
            "/word/media/retry.png",
            &format!("b64:{}", STANDARD.encode(&png)),
            Some(("default|png", "image/png")),
        );
        let initial_snap = v2_doc.export(ExportMode::Snapshot).expect("snap");

        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-retry-v2".to_owned(),
            owner: Owner::User(test_actor()),
            file_type: Some("docx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ConvertedPdf),
        });
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        sync.seed_room("doc-retry-v2", &initial_snap);
        sync.force_conflicts(1);
        let assets = FakeAssetStore::default();

        let runtime = OfficeDocumentRuntime::new(
            repo,
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        let opened = runtime
            .open_office_document(&view_receipt(EntityType::Document, "doc-retry-v2"))
            .await
            .expect("retry after 409 conflict should succeed");
        assert_eq!(opened.outcome, UpgradeOutcome::MetadataReconciled);
        assert_eq!(legacy.read_calls(), 0, "must never touch v0 S3 archive");
        assert_eq!(sync.update_calls(), 2, "initial conflict + retry commit");
        assert!(assets.put_calls() >= 1, "asset staged before commit");

        let snap = sync
            .read_current_state("doc-retry-v2")
            .await
            .expect("read")
            .expect("present")
            .snapshot;
        let migrated = LoroDoc::new();
        migrated.import(&snap).expect("import migrated");
        assert!(has_unified_office_schema(OfficeFormat::Word, &migrated));
    });
}
