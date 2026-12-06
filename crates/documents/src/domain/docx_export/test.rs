use super::*;
use entity_access::domain::models::{Entity, EntityPermission};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::AccessLevel;
use std::sync::Mutex;

/// A room: whether the flag is on, its version, the exports stored by
/// version, and what a build finds. Records the builds it was asked for.
struct LiveFake {
    enabled: bool,
    version: Option<&'static str>,
    stored: Vec<(&'static str, &'static str)>,
    build: fn() -> LiveBuild,
    builds: Mutex<usize>,
}

impl LiveFake {
    fn off() -> Self {
        Self {
            enabled: false,
            version: Some("4@1"),
            stored: vec![],
            build: || panic!("an export with the flag off never builds"),
            builds: Mutex::new(0),
        }
    }

    fn room(version: &'static str, build: fn() -> LiveBuild) -> Self {
        Self {
            enabled: true,
            version: Some(version),
            stored: vec![],
            build,
            builds: Mutex::new(0),
        }
    }
}

impl DocxLiveCopy for LiveFake {
    type Err = std::io::Error;

    async fn enabled(&self, document_id: &str) -> bool {
        assert_eq!(document_id, "document-id");
        self.enabled
    }

    async fn version(&self, document_id: &str) -> Result<Option<String>, Self::Err> {
        assert_eq!(document_id, "document-id");
        Ok(self.version.map(str::to_owned))
    }

    async fn cached(&self, document_id: &str, version: &str) -> Result<Option<String>, Self::Err> {
        assert_eq!(document_id, "document-id");
        Ok(self
            .stored
            .iter()
            .find(|(stored, _)| *stored == version)
            .map(|(_, url)| (*url).to_owned()))
    }

    async fn build(&self, document_id: &str) -> Result<LiveBuild, Self::Err> {
        assert_eq!(document_id, "document-id");
        *self.builds.lock().unwrap() += 1;
        Ok((self.build)())
    }
}

/// An upload whose parts are stored: what the export served before rooms.
fn uploaded() -> MockDocxExportStore {
    let mut store = MockDocxExportStore::new();
    store.expect_parts().returning(|_| {
        Box::pin(async {
            Ok(vec![BomPart {
                id: "part-id".into(),
                path: "word/document.xml".into(),
                sha: "upload-sha".into(),
            }])
        })
    });
    store
        .expect_export_parts()
        .returning(|_, _| Box::pin(async { Ok("https://download/upload.docx".into()) }));
    store
}

#[tokio::test]
async fn a_document_edited_in_macro_exports_its_live_copy() {
    let live = LiveFake::room("9@3", || {
        LiveBuild::Ready("https://download/live-version-9.docx".into())
    });

    assert_eq!(
        export_docx(&uploaded(), &live, receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Ready("https://download/live-version-9.docx".into())
    );
    assert_eq!(*live.builds.lock().unwrap(), 1);
}

#[tokio::test]
async fn an_export_of_the_same_version_is_reused() {
    let mut live = LiveFake::room("9@3", || panic!("a stored version is not built again"));
    live.stored = vec![
        ("8@3", "https://download/live-version-8.docx"),
        ("9@3", "https://download/live-version-9.docx"),
    ];

    assert_eq!(
        export_docx(&uploaded(), &live, receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Ready("https://download/live-version-9.docx".into())
    );
}

#[tokio::test]
async fn the_upload_is_the_document_until_someone_seeds_its_room() {
    let no_room = LiveFake {
        version: None,
        ..LiveFake::room("unused", || panic!("no room, nothing to build"))
    };
    let unseeded = LiveFake::room("1@5", || LiveBuild::Unseeded);

    for live in [no_room, unseeded] {
        assert_eq!(
            export_docx(&uploaded(), &live, receipt(EntityType::Document))
                .await
                .unwrap(),
            DocxExport::Ready("https://download/upload.docx".into())
        );
    }
}

#[tokio::test]
async fn the_flag_off_exports_the_upload() {
    assert_eq!(
        export_docx(&uploaded(), &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Ready("https://download/upload.docx".into())
    );
}

#[tokio::test]
async fn a_busy_or_oversized_build_is_reported_not_replaced_by_the_upload() {
    let busy = LiveFake::room("9@3", || LiveBuild::Busy);
    let too_large = LiveFake::room("9@3", || LiveBuild::TooLarge);

    assert_eq!(
        export_docx(&uploaded(), &busy, receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Processing
    );
    assert_eq!(
        export_docx(&uploaded(), &too_large, receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::TooLarge
    );
}

fn receipt(entity_type: EntityType) -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        MacroUserIdStr::try_from("macro|docx-test@example.com".to_owned()).unwrap(),
        Entity {
            entity_type,
            entity_id: "document-id".to_owned(),
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::View,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn early_open_waits_without_exporting_then_succeeds_after_extraction() {
    let mut store = MockDocxExportStore::new();
    let mut sequence = mockall::Sequence::new();
    store
        .expect_parts()
        .withf(|id| id == "document-id")
        .times(1)
        .in_sequence(&mut sequence)
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    store
        .expect_without_parts()
        .withf(|id| id == "document-id")
        .times(1)
        .in_sequence(&mut sequence)
        .returning(|_| Box::pin(async { Ok(not_kept(TimeDelta::seconds(5))) }));
    store
        .expect_parts()
        .times(1)
        .in_sequence(&mut sequence)
        .returning(|_| {
            Box::pin(async {
                Ok(vec![BomPart {
                    id: "part-id".into(),
                    path: "word/document.xml".into(),
                    sha: "content-sha".into(),
                }])
            })
        });
    store
        .expect_export_parts()
        .withf(|id, parts| {
            id == "document-id" && parts.len() == 1 && parts[0].path == "word/document.xml"
        })
        .times(1)
        .in_sequence(&mut sequence)
        .returning(|_, _| Box::pin(async { Ok("https://download/complete.docx".into()) }));

    assert_eq!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Processing
    );
    assert_eq!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Ready("https://download/complete.docx".into())
    );
}

#[tokio::test]
async fn database_failure_is_not_reported_as_processing() {
    let mut store = MockDocxExportStore::new();
    store
        .expect_parts()
        .times(1)
        .returning(|_| Box::pin(async { Err(std::io::Error::other("database unavailable")) }));
    store.expect_export_parts().never();
    assert!(matches!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document)).await,
        Err(DocumentError::Internal(_))
    ));
}

#[tokio::test]
async fn unrelated_entity_receipt_cannot_export_a_document() {
    let store = MockDocxExportStore::new();
    assert!(matches!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Project)).await,
        Err(DocumentError::Unauthorized)
    ));
}

#[tokio::test]
async fn an_upload_without_parts_downloads_its_kept_original() {
    let mut store = MockDocxExportStore::new();
    store
        .expect_parts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    store
        .expect_without_parts()
        .withf(|id| id == "document-id")
        .times(1)
        .returning(|_| {
            Box::pin(async {
                Ok(UploadWithoutParts::KeptOriginal(
                    "https://download/original.docx".into(),
                ))
            })
        });
    store.expect_export_parts().never();

    assert_eq!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Ready("https://download/original.docx".into())
    );
}

/// A document without a kept original, created this long ago.
fn not_kept(age: TimeDelta) -> UploadWithoutParts {
    UploadWithoutParts::NotKept {
        created_at: Utc::now() - age,
    }
}

#[tokio::test]
async fn an_old_upload_without_parts_or_original_is_unavailable() {
    let mut store = MockDocxExportStore::new();
    store
        .expect_parts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    store
        .expect_without_parts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(not_kept(UPLOAD_RETENTION + TimeDelta::hours(1))) }));
    store.expect_export_parts().never();

    assert_eq!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Unavailable
    );
}

#[tokio::test]
async fn a_recent_upload_without_parts_or_original_still_waits() {
    let mut store = MockDocxExportStore::new();
    store
        .expect_parts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(vec![]) }));
    store
        .expect_without_parts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(not_kept(UPLOAD_RETENTION - TimeDelta::hours(1))) }));

    assert_eq!(
        export_docx(&store, &LiveFake::off(), receipt(EntityType::Document))
            .await
            .unwrap(),
        DocxExport::Processing
    );
}
