use std::collections::HashMap;
use std::sync::Mutex;

use bot_id::BotId;
use chrono::TimeZone;
use entity_access::domain::models::{BotReceiptScope, EntityType};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::models::{
    Declares, NewReport, PublicLinkFacts, RemixOrigin, RuntimeVersion, Scene,
};
use crate::domain::ports::Attached;

mod data;
mod public;
mod remix;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";
/// The second artifact a fake creates: a remix of the first.
const REMIX: &str = "0190f5a0-0000-7000-8000-000000000002";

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

    async fn copy(
        &self,
        from_document_id: &str,
        to_document_id: &str,
        sha256: &str,
    ) -> Result<(), ArtifactError> {
        let mut objects = self.0.lock().unwrap();
        let bytes = objects
            .get(&(from_document_id.to_owned(), sha256.to_owned()))
            .cloned()
            .ok_or(ArtifactError::NotFound)?;
        objects.insert((to_document_id.to_owned(), sha256.to_owned()), bytes);
        Ok(())
    }
}

/// Artifact documents, owned by Ava unless someone else made them. The first
/// is `DOCUMENT`, the second `REMIX`.
#[derive(Default)]
struct FakeDocuments {
    documents: Mutex<HashMap<String, String>>,
    owners: Mutex<HashMap<String, MacroUserIdStr<'static>>>,
    discarded: Mutex<Vec<String>>,
    trashed: Mutex<Vec<String>>,
    links_turned_off: Mutex<Vec<String>>,
    /// People with a grant of their own (not the link).
    granted: Mutex<Vec<String>>,
}

impl ArtifactDocuments for FakeDocuments {
    async fn create(
        &self,
        principal: &CreationPrincipal,
        name: &str,
        _project_id: Option<uuid::Uuid>,
    ) -> Result<ArtifactDocument, ArtifactError> {
        let mut documents = self.documents.lock().unwrap();
        let document_id = if documents.contains_key(DOCUMENT) {
            REMIX
        } else {
            DOCUMENT
        };
        documents.insert(document_id.to_owned(), name.to_owned());
        let owner = principal.user().cloned().unwrap_or_else(ava);
        self.owners
            .lock()
            .unwrap()
            .insert(document_id.to_owned(), owner.clone());
        Ok(ArtifactDocument {
            document_id: document_id.to_owned(),
            name: name.to_owned(),
            owner: Some(owner),
            trashed: false,
        })
    }

    async fn discard(&self, document_id: &str) {
        self.documents.lock().unwrap().remove(document_id);
        self.discarded.lock().unwrap().push(document_id.to_owned());
    }

    async fn get(&self, document_id: &str) -> Result<Option<ArtifactDocument>, ArtifactError> {
        let trashed = self
            .trashed
            .lock()
            .unwrap()
            .iter()
            .any(|id| id == document_id);
        Ok(self
            .documents
            .lock()
            .unwrap()
            .get(document_id)
            .map(|name| ArtifactDocument {
                document_id: document_id.to_owned(),
                name: name.clone(),
                owner: Some(
                    self.owners
                        .lock()
                        .unwrap()
                        .get(document_id)
                        .cloned()
                        .unwrap_or_else(ava),
                ),
                trashed,
            }))
    }

    async fn granted_level(
        &self,
        _document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<
        Option<models_permissions::share_permission::access_level::AccessLevel>,
        ArtifactError,
    > {
        let granted = self
            .granted
            .lock()
            .unwrap()
            .iter()
            .any(|granted| granted == user.as_ref());
        Ok(
            granted
                .then_some(models_permissions::share_permission::access_level::AccessLevel::View),
        )
    }

    async fn turn_off_link(&self, document_id: &str) -> Result<(), ArtifactError> {
        self.links_turned_off
            .lock()
            .unwrap()
            .push(document_id.to_owned());
        Ok(())
    }
}

#[derive(Default)]
struct FakeRecords {
    databases: Mutex<HashMap<String, Option<uuid::Uuid>>>,
    remix_origins: Mutex<HashMap<String, RemixOrigin>>,
    public_links: Mutex<HashMap<String, PublicLinkFacts>>,
    teams: Mutex<HashMap<uuid::Uuid, TeamArtifactSettings>>,
    owner_teams: Mutex<HashMap<String, uuid::Uuid>>,
    reports: Mutex<Vec<(NewReport, bool)>>,
    /// People in the owner's team.
    members: Mutex<Vec<String>>,
}

impl ArtifactRecords for FakeRecords {
    async fn share_with_origin_channel(
        &self,
        _document_id: &str,
        _session_id: uuid::Uuid,
    ) -> Result<Option<uuid::Uuid>, ArtifactError> {
        Ok(None)
    }

    async fn insert(
        &self,
        document_id: &str,
        remixed_from: Option<&RemixOrigin>,
    ) -> Result<(), ArtifactError> {
        self.databases
            .lock()
            .unwrap()
            .entry(document_id.to_owned())
            .or_default();
        if let Some(origin) = remixed_from {
            self.remix_origins
                .lock()
                .unwrap()
                .insert(document_id.to_owned(), origin.clone());
        }
        Ok(())
    }

    async fn remix_origin(&self, document_id: &str) -> Result<Option<RemixOrigin>, ArtifactError> {
        Ok(self.remix_origins.lock().unwrap().get(document_id).cloned())
    }

    async fn database(&self, document_id: &str) -> Result<Option<uuid::Uuid>, ArtifactError> {
        Ok(self
            .databases
            .lock()
            .unwrap()
            .get(document_id)
            .copied()
            .flatten())
    }

    async fn attach_database(
        &self,
        document_id: &str,
        database_id: uuid::Uuid,
    ) -> Result<Attached, ArtifactError> {
        let mut databases = self.databases.lock().unwrap();
        if databases
            .iter()
            .any(|(other, kept)| other != document_id && *kept == Some(database_id))
        {
            return Ok(Attached::ToAnother);
        }
        let kept = databases.entry(document_id.to_owned()).or_default();
        match kept {
            Some(kept) => Ok(Attached::Already(*kept)),
            None => {
                *kept = Some(database_id);
                Ok(Attached::Now)
            }
        }
    }
}

impl ArtifactPolicies for FakeRecords {
    async fn public_link(
        &self,
        document_id: &str,
    ) -> Result<Option<PublicLinkFacts>, ArtifactError> {
        Ok(self.public_links.lock().unwrap().get(document_id).copied())
    }

    async fn team_settings(
        &self,
        team_id: uuid::Uuid,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        Ok(self
            .teams
            .lock()
            .unwrap()
            .get(&team_id)
            .copied()
            .unwrap_or_default())
    }

    async fn set_team_settings(
        &self,
        team_id: uuid::Uuid,
        settings: TeamArtifactSettings,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        self.teams.lock().unwrap().insert(team_id, settings);
        Ok(settings)
    }

    async fn in_owner_team(
        &self,
        _document_id: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<bool, ArtifactError> {
        Ok(self
            .members
            .lock()
            .unwrap()
            .iter()
            .any(|member| member == user.as_ref()))
    }

    async fn owned_in_team(
        &self,
        document_id: &str,
        team_id: uuid::Uuid,
    ) -> Result<bool, ArtifactError> {
        Ok(self.owner_teams.lock().unwrap().get(document_id) == Some(&team_id))
    }
}

impl ArtifactReports for FakeRecords {
    async fn insert_report(&self, report: &NewReport) -> Result<(), ArtifactError> {
        self.reports.lock().unwrap().push((report.clone(), false));
        Ok(())
    }

    async fn open_reports(&self, team_id: uuid::Uuid) -> Result<Vec<OpenReport>, ArtifactError> {
        let owner_teams = self.owner_teams.lock().unwrap();
        Ok(self
            .reports
            .lock()
            .unwrap()
            .iter()
            .filter(|(report, resolved)| {
                !resolved && owner_teams.get(&report.document_id) == Some(&team_id)
            })
            .map(|(report, _)| OpenReport {
                id: report.id,
                document_id: report.document_id.clone(),
                name: "Pipeline".to_owned(),
                version: report.version,
                reason: report.reason.clone(),
                created_at: now(),
            })
            .collect())
    }

    async fn resolve_reports(
        &self,
        document_id: &str,
        _resolved_by: &str,
    ) -> Result<u64, ArtifactError> {
        let mut closed = 0;
        for (report, resolved) in self.reports.lock().unwrap().iter_mut() {
            if report.document_id == document_id && !*resolved {
                *resolved = true;
                closed += 1;
            }
        }
        Ok(closed)
    }
}

/// Databases by owner, with the row batches written to them.
#[derive(Default)]
struct FakeDatabases {
    owners: Mutex<HashMap<uuid::Uuid, String>>,
    created: Mutex<Vec<uuid::Uuid>>,
    /// Structure copies: the source and the copy.
    duplicated: Mutex<Vec<(uuid::Uuid, uuid::Uuid)>>,
    /// Saved queries: each one's id and the database it was saved against.
    queries: Mutex<HashMap<uuid::Uuid, uuid::Uuid>>,
    discarded: Mutex<Vec<uuid::Uuid>>,
    writes: Mutex<Vec<(uuid::Uuid, String, usize)>>,
}

impl ArtifactDatabases for FakeDatabases {
    async fn create(
        &self,
        owner: &MacroUserIdStr<'static>,
        _acting_bot: Option<BotId>,
        _name: &str,
    ) -> Result<uuid::Uuid, ArtifactError> {
        let id = uuid::Uuid::now_v7();
        self.owners
            .lock()
            .unwrap()
            .insert(id, owner.as_ref().to_owned());
        self.created.lock().unwrap().push(id);
        Ok(id)
    }

    async fn duplicate_structure(
        &self,
        source: uuid::Uuid,
        owner: &MacroUserIdStr<'static>,
        _acting_bot: Option<BotId>,
        _name: &str,
    ) -> Result<uuid::Uuid, ArtifactError> {
        let id = uuid::Uuid::now_v7();
        self.owners
            .lock()
            .unwrap()
            .insert(id, owner.as_ref().to_owned());
        self.duplicated.lock().unwrap().push((source, id));
        Ok(id)
    }

    async fn duplicate_queries(
        &self,
        source: uuid::Uuid,
        copy: uuid::Uuid,
        _owner: &MacroUserIdStr<'static>,
        queries: Vec<uuid::Uuid>,
    ) -> Result<Vec<(uuid::Uuid, uuid::Uuid)>, ArtifactError> {
        let mut saved = self.queries.lock().unwrap();
        let mut copied = Vec::new();
        for query in queries {
            if saved.get(&query) == Some(&source) {
                let duplicate = uuid::Uuid::now_v7();
                saved.insert(duplicate, copy);
                copied.push((query, duplicate));
            }
        }
        Ok(copied)
    }

    async fn owner_of(&self, database_id: uuid::Uuid) -> Result<Option<String>, ArtifactError> {
        Ok(self.owners.lock().unwrap().get(&database_id).cloned())
    }

    async fn discard(&self, database_id: uuid::Uuid) {
        self.owners.lock().unwrap().remove(&database_id);
        self.discarded.lock().unwrap().push(database_id);
    }

    async fn apply_rows(
        &self,
        database_id: uuid::Uuid,
        viewer: databases::domain::models::Viewer,
        batch: OpBatch,
    ) -> Result<AppliedOps, ArtifactError> {
        self.writes.lock().unwrap().push((
            database_id,
            viewer.user_id.as_ref().to_owned(),
            batch.ops.len(),
        ));
        Ok(AppliedOps {
            results: Vec::new(),
            changes: Vec::new(),
        })
    }
}

struct FakeRollout(bool);

impl ArtifactsRollout for FakeRollout {
    async fn enabled_for(&self, _user_id: &MacroUserIdStr<'static>) -> bool {
        self.0
    }
}

type Service = ArtifactService<
    FakeVersions,
    FakeObjects,
    FakeDocuments,
    FakeRollout,
    FakeRecords,
    FakeDatabases,
>;

fn service_with(enabled: bool) -> Service {
    ArtifactService::new(
        ArtifactPorts {
            versions: FakeVersions::default(),
            objects: FakeObjects::default(),
            documents: FakeDocuments::default(),
            rollout: FakeRollout(enabled),
            records: FakeRecords::default(),
            databases: FakeDatabases::default(),
        },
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
                origin_session: None,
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
                origin_session: None,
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
                origin_session: None,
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
                origin_session: None,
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
