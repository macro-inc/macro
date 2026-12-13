//! Pure in-memory fakes and Office fixture builders for `office_runtime_core` unit tests.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use documents_core::content::{DocumentContent, DocumentContentLocation};
use entity_access_core::models::{
    EditAccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ViewAccessLevel,
};
use loro::{ExportMode, LoroDoc};
use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::user_id::MacroUserIdStr;
use office_assets_core::{
    AssetDocumentScope, AsyncAssetBlobStore, OfficeAssetError, StoredAssetBlob,
};
use opc_core::{
    BlobRef, ContentType, OpcPackage, PartPath, RelSource, RelType, Relationships, Sha256Hex,
};
use permissions_types::share_permission::access_level::AccessLevel;
use sheets_core::{WORKBOOK_CONTENT_TYPE, WORKSHEET_CONTENT_TYPE, WORKSHEET_REL_TYPE};
use slides_core::{PRESENTATION_CONTENT_TYPE, SLIDE_CONTENT_TYPE, SLIDE_REL_TYPE};
use word_core::{DOCUMENT_CONTENT_TYPE, IMAGE_REL_TYPE, STYLES_CONTENT_TYPE, STYLES_REL_TYPE};

use crate::error::OfficeRuntimeError;
use crate::format::OfficeFormat;
use crate::ports::{
    InitRoomOutcome, LegacyArchiveBytes, LegacyArchiveStorePort, OfficeDocumentRecord,
    OfficeDocumentRepoPort, OfficeSyncRoomPort, RoomSnapshot, RoomUpdateOutcome, SignedRoomState,
};

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

pub(crate) fn test_actor() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("actor@example.com").expect("valid user id")
}

pub(crate) fn test_token() -> DocumentPermissionToken {
    DocumentPermissionToken::from("test-scoped-jwt".to_owned())
}

pub(crate) fn view_receipt(
    entity_type: EntityType,
    entity_id: &str,
) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(test_actor()),
        Entity {
            entity_id: entity_id.to_owned(),
            entity_type,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .expect("valid view receipt")
}

pub(crate) fn edit_receipt(
    entity_type: EntityType,
    entity_id: &str,
) -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::try_new(
        EntityAccessAuth::Authenticated(test_actor()),
        Entity {
            entity_id: entity_id.to_owned(),
            entity_type,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Edit,
        },
    )
    .expect("valid edit receipt")
}

pub(crate) fn build_word_docx_with_media() -> Vec<u8> {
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

pub(crate) fn build_slides_pptx_with_media() -> Vec<u8> {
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
    pkg.write_part(
        image1_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 5, 6, 7],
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

pub(crate) fn build_sheets_xlsx_with_media() -> Vec<u8> {
    let mut pkg = OpcPackage::new();
    let wb_path = PartPath::parse("/xl/workbook.xml").expect("valid");
    let s1_path = PartPath::parse("/xl/worksheets/sheet1.xml").expect("valid");
    let image_path = PartPath::parse("/xl/media/image1.png").expect("valid");

    pkg.content_types_mut()
        .ensure_default("png", ContentType::parse("image/png").expect("valid"))
        .expect("default");

    let wb_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Summary" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    );
    let s1_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1"><v>42</v></c></row></sheetData></worksheet>"#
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
    pkg.write_part(
        image_path.clone(),
        vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 9, 8, 7],
        None,
    )
    .expect("img");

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

    let mut s1_rels = Relationships::empty(RelSource::Part(s1_path));
    s1_rels.add_internal(RelType::parse(IMAGE_REL).expect("valid"), &image_path, None);
    pkg.set_rels(&s1_rels);

    pkg.save().expect("save xlsx")
}

#[derive(Clone, Default)]
pub(crate) struct FakeDocumentRepo {
    records: Arc<Mutex<HashMap<String, OfficeDocumentRecord>>>,
    mark_synced_calls: Arc<AtomicUsize>,
}

impl FakeDocumentRepo {
    pub(crate) fn insert(&self, record: OfficeDocumentRecord) {
        self.records
            .lock()
            .expect("lock")
            .insert(record.document_id.clone(), record);
    }

    pub(crate) fn content(&self, document_id: &str) -> Option<DocumentContent> {
        self.records
            .lock()
            .expect("lock")
            .get(document_id)
            .map(|r| r.content.clone())
    }

    pub(crate) fn mark_synced_calls(&self) -> usize {
        self.mark_synced_calls.load(Ordering::SeqCst)
    }
}

impl OfficeDocumentRepoPort for FakeDocumentRepo {
    async fn get_document(
        &self,
        document_id: &str,
    ) -> Result<Option<OfficeDocumentRecord>, OfficeRuntimeError> {
        Ok(self.records.lock().expect("lock").get(document_id).cloned())
    }

    async fn mark_synced(&self, document_id: &str) -> Result<(), OfficeRuntimeError> {
        self.mark_synced_calls.fetch_add(1, Ordering::SeqCst);
        let mut records = self.records.lock().expect("lock");
        let record = records
            .get_mut(document_id)
            .ok_or(OfficeRuntimeError::NotFound)?;
        record.content = DocumentContent::ready(DocumentContentLocation::SyncService);
        Ok(())
    }
}

#[derive(Clone, Default)]
pub(crate) struct FakeLegacyArchiveStore {
    archives: Arc<Mutex<HashMap<String, LegacyArchiveBytes>>>,
    read_calls: Arc<AtomicUsize>,
}

impl FakeLegacyArchiveStore {
    pub(crate) fn insert(&self, document_id: &str, archive: LegacyArchiveBytes) {
        self.archives
            .lock()
            .expect("lock")
            .insert(document_id.to_owned(), archive);
    }

    pub(crate) fn snapshot_bytes(&self, document_id: &str) -> Option<Vec<u8>> {
        match self.archives.lock().expect("lock").get(document_id) {
            Some(LegacyArchiveBytes::Ready(bytes)) => Some(bytes.clone()),
            _ => None,
        }
    }

    pub(crate) fn read_calls(&self) -> usize {
        self.read_calls.load(Ordering::SeqCst)
    }
}

impl LegacyArchiveStorePort for FakeLegacyArchiveStore {
    async fn read_legacy_archive(
        &self,
        record: &OfficeDocumentRecord,
        _format: OfficeFormat,
    ) -> Result<LegacyArchiveBytes, OfficeRuntimeError> {
        self.read_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .archives
            .lock()
            .expect("lock")
            .get(&record.document_id)
            .cloned()
            .unwrap_or(LegacyArchiveBytes::Missing))
    }
}

#[derive(Clone)]
struct FakeRoomEntry {
    doc: LoroDoc,
    version_seq: usize,
}

#[derive(Clone, Default)]
pub(crate) struct FakeSyncRoom {
    rooms: Arc<Mutex<HashMap<String, FakeRoomEntry>>>,
    events: Arc<Mutex<Vec<String>>>,
    init_calls: Arc<AtomicUsize>,
    update_calls: Arc<AtomicUsize>,
    remaining_forced_conflicts: Arc<AtomicUsize>,
    simulate_concurrent_init_race: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl FakeSyncRoom {
    pub(crate) fn with_events(events: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            events,
            ..Self::default()
        }
    }

    pub(crate) fn seed_room(&self, document_id: &str, snapshot: &[u8]) {
        let doc = LoroDoc::new();
        doc.import(snapshot).expect("seed snapshot");
        self.rooms.lock().expect("lock").insert(
            document_id.to_owned(),
            FakeRoomEntry {
                doc,
                version_seq: 1,
            },
        );
    }

    pub(crate) fn force_conflicts(&self, count: usize) {
        self.remaining_forced_conflicts
            .store(count, Ordering::SeqCst);
    }

    pub(crate) fn arm_init_race(&self, document_id: &str, winning_snapshot: Vec<u8>) {
        self.simulate_concurrent_init_race
            .lock()
            .expect("lock")
            .insert(document_id.to_owned(), winning_snapshot);
    }

    pub(crate) fn init_calls(&self) -> usize {
        self.init_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn update_calls(&self) -> usize {
        self.update_calls.load(Ordering::SeqCst)
    }
}

impl OfficeSyncRoomPort for FakeSyncRoom {
    async fn room_exists(&self, document_id: &str) -> Result<bool, OfficeRuntimeError> {
        Ok(self.rooms.lock().expect("lock").contains_key(document_id))
    }

    async fn room_version(&self, document_id: &str) -> Result<Option<String>, OfficeRuntimeError> {
        let rooms = self.rooms.lock().expect("lock");
        Ok(rooms
            .get(document_id)
            .map(|entry| format!("v{}", entry.version_seq)))
    }

    async fn initialize_room(
        &self,
        document_id: &str,
        snapshot: Vec<u8>,
    ) -> Result<InitRoomOutcome, OfficeRuntimeError> {
        self.init_calls.fetch_add(1, Ordering::SeqCst);
        self.events
            .lock()
            .expect("lock")
            .push(format!("init_room:{document_id}"));

        if let Some(winning) = self
            .simulate_concurrent_init_race
            .lock()
            .expect("lock")
            .remove(document_id)
        {
            let doc = LoroDoc::new();
            doc.import(&winning).expect("winning snapshot");
            self.rooms.lock().expect("lock").insert(
                document_id.to_owned(),
                FakeRoomEntry {
                    doc,
                    version_seq: 1,
                },
            );
            return Ok(InitRoomOutcome::AlreadyExists);
        }

        let mut rooms = self.rooms.lock().expect("lock");
        if rooms.contains_key(document_id) {
            return Ok(InitRoomOutcome::AlreadyExists);
        }
        let doc = LoroDoc::new();
        doc.import(&snapshot)
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
        rooms.insert(
            document_id.to_owned(),
            FakeRoomEntry {
                doc,
                version_seq: 1,
            },
        );
        Ok(InitRoomOutcome::Initialized)
    }

    async fn read_current_state(
        &self,
        document_id: &str,
    ) -> Result<Option<RoomSnapshot>, OfficeRuntimeError> {
        let rooms = self.rooms.lock().expect("lock");
        let Some(entry) = rooms.get(document_id) else {
            return Ok(None);
        };
        let snapshot = entry
            .doc
            .export(ExportMode::state_only(None))
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
        Ok(Some(RoomSnapshot {
            snapshot,
            version: Some(format!("v{}", entry.version_seq)),
        }))
    }

    async fn read_signed_state(
        &self,
        document_id: &str,
        _token: &DocumentPermissionToken,
    ) -> Result<SignedRoomState, OfficeRuntimeError> {
        let rooms = self.rooms.lock().expect("lock");
        let entry = rooms.get(document_id).ok_or(OfficeRuntimeError::NotFound)?;
        let snapshot = entry
            .doc
            .export(ExportMode::Snapshot)
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
        let revision = entry.doc.oplog_vv().encode();
        Ok(SignedRoomState { snapshot, revision })
    }

    async fn apply_signed_update(
        &self,
        document_id: &str,
        _token: &DocumentPermissionToken,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> Result<RoomUpdateOutcome, OfficeRuntimeError> {
        self.update_calls.fetch_add(1, Ordering::SeqCst);
        let prev = self.remaining_forced_conflicts.load(Ordering::SeqCst);
        if prev > 0
            && self
                .remaining_forced_conflicts
                .compare_exchange(prev, prev - 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            return Ok(RoomUpdateOutcome::Conflict);
        }

        let mut rooms = self.rooms.lock().expect("lock");
        let entry = rooms
            .get_mut(document_id)
            .ok_or(OfficeRuntimeError::NotFound)?;
        let current_rev = entry.doc.oplog_vv().encode();
        if current_rev != expected_revision {
            return Ok(RoomUpdateOutcome::Conflict);
        }
        entry
            .doc
            .import(&update)
            .map_err(|err| OfficeRuntimeError::InvalidRoomState(err.to_string()))?;
        entry.version_seq += 1;
        Ok(RoomUpdateOutcome::Applied {
            revision: entry.doc.oplog_vv().encode(),
        })
    }

    async fn read_migration_state(
        &self,
        document_id: &str,
    ) -> Result<SignedRoomState, OfficeRuntimeError> {
        self.read_signed_state(document_id, &test_token()).await
    }

    async fn apply_migration_update(
        &self,
        document_id: &str,
        expected_revision: Vec<u8>,
        update: Vec<u8>,
    ) -> Result<RoomUpdateOutcome, OfficeRuntimeError> {
        self.apply_signed_update(document_id, &test_token(), expected_revision, update)
            .await
    }
}

#[derive(Clone, Default)]
pub(crate) struct FakeAssetStore {
    blobs: Arc<Mutex<HashMap<(AssetDocumentScope, BlobRef), StoredAssetBlob>>>,
    events: Arc<Mutex<Vec<String>>>,
    scopes: Arc<Mutex<Vec<String>>>,
    put_calls: Arc<AtomicUsize>,
    get_calls: Arc<AtomicUsize>,
}

impl FakeAssetStore {
    pub(crate) fn with_events(events: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            events,
            ..Self::default()
        }
    }

    pub(crate) fn put_calls(&self) -> usize {
        self.put_calls.load(Ordering::SeqCst)
    }

    pub(crate) fn recorded_scopes(&self) -> Vec<String> {
        self.scopes.lock().expect("lock").clone()
    }
}

impl AsyncAssetBlobStore for FakeAssetStore {
    async fn put_blob(
        &self,
        scope: &AssetDocumentScope,
        sha256: &Sha256Hex,
        content_type: &ContentType,
        bytes: Vec<u8>,
    ) -> Result<BlobRef, OfficeAssetError> {
        self.put_calls.fetch_add(1, Ordering::SeqCst);
        self.scopes
            .lock()
            .expect("lock")
            .push(scope.as_str().to_owned());
        let blob_ref = BlobRef::from_document_sha256(sha256);
        self.events.lock().expect("lock").push(format!(
            "put_blob:{}:{}",
            scope.as_str(),
            sha256.as_str()
        ));
        self.blobs.lock().expect("lock").insert(
            (scope.clone(), blob_ref.clone()),
            StoredAssetBlob {
                bytes,
                content_type: content_type.clone(),
            },
        );
        Ok(blob_ref)
    }

    async fn get_blob(
        &self,
        scope: &AssetDocumentScope,
        blob_ref: &BlobRef,
        max_bytes: usize,
    ) -> Result<StoredAssetBlob, OfficeAssetError> {
        self.get_calls.fetch_add(1, Ordering::SeqCst);
        let stored = self
            .blobs
            .lock()
            .expect("lock")
            .get(&(scope.clone(), blob_ref.clone()))
            .cloned()
            .ok_or_else(|| OfficeAssetError::NotFound(blob_ref.clone()))?;
        if stored.bytes.len() > max_bytes {
            return Err(OfficeAssetError::TooLarge {
                byte_len: stored.bytes.len() as u64,
                limit: max_bytes as u64,
            });
        }
        Ok(stored)
    }
}
