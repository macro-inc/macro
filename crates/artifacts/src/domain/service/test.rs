use std::collections::HashMap;
use std::sync::Mutex;

use bot_id::BotId;
use chrono::TimeZone;
use entity_access::domain::models::{BotReceiptScope, EntityType};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::models::{Declares, RuntimeVersion, Scene};
use crate::domain::ports::ArtifactDocument;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";

#[derive(Default)]
struct FakeVersions(Mutex<Vec<ArtifactVersion>>);

impl ArtifactVersions for FakeVersions {
    async fn current_number(
        &self,
        document_id: &str,
    ) -> Result<Option<VersionNumber>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|version| version.document_id == document_id)
            .map(|version| version.number)
            .max())
    }

    async fn version(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> Result<Option<ArtifactVersion>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|version| version.document_id == document_id && version.number == number)
            .cloned())
    }

    async fn summaries(&self, document_id: &str) -> Result<Vec<VersionSummary>, ArtifactError> {
        let mut summaries: Vec<_> = self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|version| version.document_id == document_id)
            .map(|version| VersionSummary {
                number: version.number,
                message: version.message.clone(),
                publisher: version.publisher.clone(),
                created_at: version.created_at,
                file_count: version.files.len() as u32,
                total_size: version.files.values().map(|file| file.size).sum(),
            })
            .collect();
        summaries.sort_by(|a, b| b.number.cmp(&a.number));
        Ok(summaries)
    }

    async fn insert_next(&self, version: &ArtifactVersion) -> Result<bool, ArtifactError> {
        let mut versions = self.0.lock().unwrap();
        let current = versions
            .iter()
            .filter(|existing| existing.document_id == version.document_id)
            .map(|existing| existing.number)
            .max()
            .unwrap_or(0);
        if current + 1 != version.number {
            return Ok(false);
        }
        versions.push(version.clone());
        Ok(true)
    }

    async fn references(
        &self,
        document_id: &str,
        sha256: &str,
    ) -> Result<Option<StoredFile>, ArtifactError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|version| version.document_id == document_id)
            .flat_map(|version| version.files.values())
            .find(|file| file.sha256 == sha256)
            .cloned())
    }
}

#[derive(Default)]
struct FakeObjects(Mutex<HashMap<(String, String), Vec<u8>>>);

impl ArtifactObjects for FakeObjects {
    async fn put(
        &self,
        document_id: &str,
        sha256: &str,
        _content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<(), ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .insert((document_id.to_owned(), sha256.to_owned()), bytes);
        Ok(())
    }

    async fn get(&self, document_id: &str, sha256: &str) -> Result<bytes::Bytes, ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .get(&(document_id.to_owned(), sha256.to_owned()))
            .cloned()
            .map(bytes::Bytes::from)
            .ok_or(ArtifactError::NotFound)
    }
}

#[derive(Default)]
struct FakeDocuments {
    documents: Mutex<HashMap<String, String>>,
    discarded: Mutex<Vec<String>>,
}

impl ArtifactDocuments for FakeDocuments {
    async fn create(
        &self,
        _principal: &CreationPrincipal,
        name: &str,
        _project_id: Option<uuid::Uuid>,
    ) -> Result<ArtifactDocument, ArtifactError> {
        self.documents
            .lock()
            .unwrap()
            .insert(DOCUMENT.to_owned(), name.to_owned());
        Ok(ArtifactDocument {
            document_id: DOCUMENT.to_owned(),
            name: name.to_owned(),
        })
    }

    async fn discard(&self, document_id: &str) {
        self.documents.lock().unwrap().remove(document_id);
        self.discarded.lock().unwrap().push(document_id.to_owned());
    }

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        Ok(self
            .documents
            .lock()
            .unwrap()
            .get(document_id)
            .map(|name| ArtifactDocument {
                document_id: document_id.to_owned(),
                name: name.clone(),
            }))
    }
}

struct FakeRollout(bool);

impl ArtifactsRollout for FakeRollout {
    async fn enabled_for(&self, _user_id: &MacroUserIdStr<'static>) -> bool {
        self.0
    }
}

type Service = ArtifactService<FakeVersions, FakeObjects, FakeDocuments, FakeRollout>;

fn service_with(enabled: bool) -> Service {
    ArtifactService::new(
        FakeVersions::default(),
        FakeObjects::default(),
        FakeDocuments::default(),
        FakeRollout(enabled),
        ContentTokens::new("secret"),
        ContentOrigins::new(
            "https",
            "artifacts.example.com",
            vec!["https://macro.com".to_owned()],
        ),
    )
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 30, 12, 0, 0).unwrap()
}

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn page(files: &[(&str, &str)]) -> PageInput {
    PageInput {
        files: files
            .iter()
            .map(|(path, text)| {
                (
                    (*path).to_owned(),
                    FileSource::Bytes(text.as_bytes().to_vec()),
                )
            })
            .collect(),
        scenes: Vec::new(),
        runtime: RuntimeVersion::V1,
        declares: Declares::default(),
        message: None,
    }
}

fn edit() -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        ava(),
        DOCUMENT,
        EntityType::Document,
    )
}

fn view() -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        ava(),
        DOCUMENT,
        EntityType::Document,
    )
}

async fn created(service: &Service) -> Artifact {
    service
        .create(
            &CreationPrincipal::User(ava()),
            CreateArtifact {
                name: "Pipeline".to_owned(),
                project_id: None,
                page: page(&[("index.html", "<p>one</p>"), ("app.js", "go()")]),
            },
            now(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn creating_saves_version_one_attributed_to_the_bot_and_its_person() {
    let service = service_with(true);
    let artifact = service
        .create(
            &CreationPrincipal::BotForUser {
                bot: BotId::TEST_A,
                user: ava(),
            },
            CreateArtifact {
                name: "Pipeline".to_owned(),
                project_id: None,
                page: page(&[("index.html", "<p>one</p>")]),
            },
            now(),
        )
        .await
        .unwrap();

    assert_eq!(artifact.current.number, 1);
    assert_eq!(artifact.current.publisher.user_id, ava());
    assert_eq!(artifact.current.publisher.bot_id, Some(BotId::TEST_A));
    let index = &artifact.current.files["index.html"];
    assert_eq!(index.content_type, "text/html; charset=utf-8");
    assert_eq!(index.size, 10);
}

#[tokio::test]
async fn artifacts_stay_off_for_people_without_the_flag() {
    let service = service_with(false);
    let result = service
        .create(
            &CreationPrincipal::User(ava()),
            CreateArtifact {
                name: "Pipeline".to_owned(),
                project_id: None,
                page: page(&[("index.html", "<p>one</p>")]),
            },
            now(),
        )
        .await;
    assert!(matches!(result, Err(ArtifactError::NotEnabled)));
    assert!(service.documents.documents.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_create_whose_version_fails_leaves_no_document() {
    let service = service_with(true);
    let mut input = page(&[("index.html", "<p>one</p>")]);
    input.files.insert(
        "big.js".to_owned(),
        FileSource::Bytes(vec![b'a'; (manifest::MAX_FILE_BYTES + 1) as usize]),
    );
    let result = service
        .create(
            &CreationPrincipal::User(ava()),
            CreateArtifact {
                name: "Pipeline".to_owned(),
                project_id: None,
                page: input,
            },
            now(),
        )
        .await;
    assert!(matches!(result, Err(ArtifactError::InvalidPage(_))));
    // Refused before the document was made.
    assert!(service.documents.documents.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_save_must_start_from_the_current_version() {
    let service = service_with(true);
    created(&service).await;

    let second = service
        .publish(&edit(), 1, page(&[("index.html", "<p>two</p>")]), now())
        .await
        .unwrap();
    assert_eq!(second.number, 2);

    let stale = service
        .publish(&edit(), 1, page(&[("index.html", "<p>other</p>")]), now())
        .await;
    assert!(matches!(
        stale,
        Err(ArtifactError::StaleBase {
            base: 1,
            current: 2
        })
    ));

    let ahead = service
        .publish(&edit(), 5, page(&[("index.html", "<p>other</p>")]), now())
        .await;
    assert!(matches!(ahead, Err(ArtifactError::StaleBase { .. })));
}

#[tokio::test]
async fn a_save_reuses_stored_files_of_this_artifact_only() {
    let service = service_with(true);
    let first = created(&service).await;
    let app = first.current.files["app.js"].clone();

    let mut input = page(&[("index.html", "<p>two</p>")]);
    input.files.insert(
        "app.js".to_owned(),
        FileSource::Stored {
            sha256: app.sha256.clone(),
        },
    );
    let second = service.publish(&edit(), 1, input, now()).await.unwrap();
    assert_eq!(second.files["app.js"], app);

    let mut input = page(&[("index.html", "<p>three</p>")]);
    input.files.insert(
        "other.js".to_owned(),
        FileSource::Stored {
            sha256: "b".repeat(64),
        },
    );
    let unknown = service.publish(&edit(), 2, input, now()).await;
    assert!(matches!(unknown, Err(ArtifactError::UnknownContent(_))));
}

#[tokio::test]
async fn restoring_saves_the_old_files_as_the_newest_version() {
    let service = service_with(true);
    let first = created(&service).await;
    service
        .publish(&edit(), 1, page(&[("index.html", "<p>two</p>")]), now())
        .await
        .unwrap();

    let restored = service.restore(&edit(), 1, 2, None, now()).await.unwrap();
    assert_eq!(restored.number, 3);
    assert_eq!(restored.files, first.current.files);
    assert_eq!(restored.message.as_deref(), Some("Restored version 1"));

    let versions = service.versions(&view()).await.unwrap();
    let numbers: Vec<_> = versions.iter().map(|version| version.number).collect();
    assert_eq!(numbers, vec![3, 2, 1]);
}

#[tokio::test]
async fn an_agent_reads_back_the_files_it_published() {
    let service = service_with(true);
    created(&service).await;

    let files = service.files(&view(), 1).await.unwrap();
    let read: Vec<_> = files
        .iter()
        .map(|file| {
            (
                file.path.as_str(),
                String::from_utf8(file.bytes.clone()).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        read,
        vec![
            ("app.js", "go()".to_owned()),
            ("index.html", "<p>one</p>".to_owned())
        ]
    );
}

#[tokio::test]
async fn a_view_serves_only_the_version_its_token_names() {
    let service = service_with(true);
    created(&service).await;
    service
        .publish(&edit(), 1, page(&[("index.html", "<p>two</p>")]), now())
        .await
        .unwrap();

    let old = service.view(&view(), Some(1), None, now()).await.unwrap();
    assert_eq!(old.version, 1);
    let served = service
        .content(DOCUMENT, &old.token, "", now())
        .await
        .unwrap();
    let html = String::from_utf8(served.bytes.to_vec()).unwrap();
    assert_eq!(
        html,
        "<script src=\"/__macro/runtime/1.js\"></script><p>one</p>"
    );
    // Version 2 has no app.js; version 1 does, and this token opens only 1.
    service
        .content(DOCUMENT, &old.token, "app.js", now())
        .await
        .unwrap();

    let current = service.view(&view(), None, None, now()).await.unwrap();
    assert_eq!(current.version, 2);
    assert!(matches!(
        service
            .content(DOCUMENT, &current.token, "app.js", now())
            .await,
        Err(ArtifactError::NotFound)
    ));
}

#[tokio::test]
async fn a_view_opens_a_scene_and_refuses_one_the_version_lacks() {
    let service = service_with(true);
    created(&service).await;
    let mut input = page(&[("index.html", "<p>two</p>"), ("empty.html", "<p>empty</p>")]);
    input.scenes = vec![Scene {
        id: "empty".to_owned(),
        title: "Empty state".to_owned(),
        path: "empty.html".to_owned(),
    }];
    service.publish(&edit(), 1, input, now()).await.unwrap();

    let scene = service
        .view(&view(), None, Some("empty".to_owned()), now())
        .await
        .unwrap();
    assert!(scene.page_url.ends_with("/empty.html"));
    assert!(matches!(
        service
            .view(&view(), Some(1), Some("empty".to_owned()), now())
            .await,
        Err(ArtifactError::SceneNotFound(_))
    ));
}

#[tokio::test]
async fn a_view_needs_a_signed_in_viewer() {
    let service = service_with(true);
    created(&service).await;
    let anonymous = EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_internal_user(
        DOCUMENT,
        EntityType::Document,
    );
    assert!(matches!(
        service.view(&anonymous, None, None, now()).await,
        Err(ArtifactError::NotFound)
    ));
}

#[tokio::test]
async fn a_team_bot_cannot_save() {
    let service = service_with(true);
    created(&service).await;
    let team_bot = EntityAccessReceipt::<EditAccessLevel>::dangerously_assert_bot(
        BotId::TEST_A.into_storage_id(),
        BotReceiptScope::Team {
            team_id: uuid::Uuid::nil(),
        },
        DOCUMENT,
        EntityType::Document,
    );
    assert!(matches!(
        service
            .publish(&team_bot, 1, page(&[("index.html", "x")]), now())
            .await,
        Err(ArtifactError::NoActingUser)
    ));
}

#[tokio::test]
async fn an_expired_token_is_refused() {
    let service = service_with(true);
    created(&service).await;
    let view = service.view(&view(), None, None, now()).await.unwrap();
    assert!(matches!(
        service
            .content(DOCUMENT, &view.token, "", view.expires_at)
            .await,
        Err(ArtifactError::InvalidToken)
    ));
}
