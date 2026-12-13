use documents_core::content::{DocumentContent, DocumentContentLocation};
use entity_access_core::models::EntityType;
use futures::executor::block_on;
use loro::{ExportMode, LoroDoc};
use model_owner::Owner;
use office_assets_core::{
    AssetDocumentScope, AssetPolicy, OfficeAssetError, OfficeAssetOrchestrator,
};
use opc_core::AssetDescriptor;
use pptx_engine::Presentation;
use pptx_engine::collab::loro::{format, has_inline_binaries, write_changes};
use pptx_engine::collab::{Layout, container};

use super::{SlidesMigrationPlan, build_slides_migration_update, inspect_slides_room};
use crate::error::OfficeRuntimeError;
use crate::format::{OfficeFormat, has_unified_office_schema};
use crate::models::UpgradeOutcome;
use crate::ports::{OfficeDocumentRecord, OfficeSyncRoomPort};
use crate::service::OfficeDocumentRuntime;
use crate::test_support::{
    FakeAssetStore, FakeDocumentRepo, FakeLegacyArchiveStore, FakeSyncRoom,
    build_slides_pptx_with_media, test_actor, view_receipt,
};

/// A room as an older editor seeded it from `build_slides_pptx_with_media`, in `layout`, with
/// its binary parts inline.
fn legacy_room(layout: Layout) -> LoroDoc {
    let mut seeding = Presentation::open(build_slides_pptx_with_media()).expect("open pptx");
    seeding.enable_collab_with(1, layout);
    let doc = LoroDoc::new();
    write_changes(&doc, &seeding.collab_changes().expect("changes")).expect("write");
    doc.commit();
    doc
}

fn stage(
    pending: &[(Option<String>, opc_core::ContentType, Vec<u8>)],
) -> office_assets_core::StagedAssetStore {
    block_on(async {
        let orchestrator = OfficeAssetOrchestrator::new(FakeAssetStore::default());
        let scope = AssetDocumentScope::parse("doc-slides-migration").expect("scope");
        orchestrator
            .stage_blobs(&scope, pending.to_vec())
            .await
            .expect("stage")
    })
}

#[test]
fn format_two_room_with_inline_binaries_migrates_to_format_three() {
    let doc = legacy_room(Layout::Text);
    assert_eq!(format(&doc), Some(2));
    assert!(has_inline_binaries(&doc));
    assert!(!has_unified_office_schema(OfficeFormat::Slides, &doc));

    let plan = inspect_slides_room(&doc, AssetPolicy::default()).expect("inspect");
    let SlidesMigrationPlan::InPlace {
        entries,
        changes,
        pending,
    } = plan
    else {
        panic!("expected an in-place migration");
    };
    assert!(!pending.is_empty());
    for (part, content_type, _) in &pending {
        let part = part.as_deref().expect("part name");
        assert!(part.starts_with('/'), "{part}");
        assert_ne!(
            content_type.media_type(),
            "application/octet-stream",
            "{part}"
        );
    }

    let mut staged = stage(&pending);
    let delta =
        build_slides_migration_update(&doc, &entries, changes, &mut staged).expect("migrate");
    assert!(!delta.is_empty());
    assert!(has_unified_office_schema(OfficeFormat::Slides, &doc));
    for (part, content_type, bytes) in &pending {
        let part = part.as_deref().expect("part name");
        assert!(
            doc.get_map(container::PARTS).get(part).is_none(),
            "{part} left inline"
        );
        let raw = doc
            .get_map(container::OPC_ASSETS)
            .get(part)
            .expect("descriptor written")
            .into_value()
            .expect("value")
            .into_string()
            .expect("string");
        let descriptor: AssetDescriptor = serde_json::from_str(&raw).expect("descriptor json");
        assert_eq!(&descriptor.content_type, content_type);
        assert_eq!(descriptor.byte_len, bytes.len() as u64);
    }
    assert!(matches!(
        inspect_slides_room(&doc, AssetPolicy::default()).expect("inspect again"),
        SlidesMigrationPlan::Current
    ));
}

#[test]
fn oversized_inline_binary_returns_too_large() {
    let doc = legacy_room(Layout::Shapes);
    let tiny_policy = AssetPolicy::new(4, 128, 16).expect("valid policy");
    let err = match inspect_slides_room(&doc, tiny_policy) {
        Ok(_) => panic!("expected oversized asset to be rejected"),
        Err(err) => err,
    };
    assert!(
        matches!(
            err,
            OfficeRuntimeError::Asset(OfficeAssetError::TooLarge { limit: 4, .. })
        ),
        "unexpected error: {err:?}"
    );
}

#[test]
fn corrupt_inline_binary_fails_closed() {
    let doc = legacy_room(Layout::Text);
    let parts = doc.get_map(container::PARTS);
    let key = parts
        .keys()
        .map(|k| k.to_string())
        .find(|k| k.starts_with("/ppt/media/"))
        .expect("inline media part");
    parts.insert(&key, "b64:!!!not-base64!!!").expect("corrupt");
    doc.commit();
    assert!(inspect_slides_room(&doc, AssetPolicy::default()).is_err());
}

#[test]
fn room_without_pptx_meta_is_unrecognized() {
    let doc = LoroDoc::new();
    doc.get_map("slidesMeta")
        .insert("schema_version", 1)
        .expect("meta");
    doc.commit();
    assert!(matches!(
        inspect_slides_room(&doc, AssetPolicy::default()).expect("inspect"),
        SlidesMigrationPlan::Unrecognized
    ));
}

#[test]
fn format_one_room_migrates_in_place_on_open_after_a_409_conflict() {
    block_on(async {
        let legacy_doc = legacy_room(Layout::Shapes);
        let initial_snap = legacy_doc.export(ExportMode::Snapshot).expect("snap");

        let repo = FakeDocumentRepo::default();
        repo.insert(OfficeDocumentRecord {
            document_id: "doc-retry-pptx".to_owned(),
            owner: Owner::User(test_actor()),
            file_type: Some("pptx".to_owned()),
            content: DocumentContent::ready(DocumentContentLocation::ConvertedPdf),
        });
        let legacy = FakeLegacyArchiveStore::default();
        let sync = FakeSyncRoom::default();
        sync.seed_room("doc-retry-pptx", &initial_snap);
        sync.force_conflicts(1);
        let assets = FakeAssetStore::default();

        let runtime = OfficeDocumentRuntime::new(
            repo,
            legacy.clone(),
            sync.clone(),
            OfficeAssetOrchestrator::new(assets.clone()),
        );

        let opened = runtime
            .open_office_document(&view_receipt(EntityType::Document, "doc-retry-pptx"))
            .await
            .expect("retry after 409 conflict should succeed");
        assert_eq!(opened.outcome, UpgradeOutcome::MetadataReconciled);
        assert_eq!(legacy.read_calls(), 0, "must never touch v0 S3 archive");
        assert_eq!(sync.update_calls(), 2, "initial conflict + retry commit");
        assert!(assets.put_calls() >= 1, "assets staged before commit");

        let snap = sync
            .read_current_state("doc-retry-pptx")
            .await
            .expect("read")
            .expect("present")
            .snapshot;
        let migrated = LoroDoc::new();
        migrated.import(&snap).expect("import migrated");
        assert!(has_unified_office_schema(OfficeFormat::Slides, &migrated));
        assert!(
            !migrated.get_map(container::TEXT).is_empty(),
            "format 1 shapes moved their text bodies to rich text"
        );
    });
}
