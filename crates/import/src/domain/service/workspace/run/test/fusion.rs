//! A Fusion import end to end against the real ledger, read from an
//! in-memory Fusion account (synthetic hubs, folders and files) and written
//! through the recording writer.

use std::collections::HashMap;
use std::time::Duration;

use import_fusion::domain::{
    ConnectionCheck, Folder, FusionConnections, FusionError, FusionFile, Inventory, NodeId,
    Read as FusionRead, ReadProgress, StorageObject,
};
use model_file_type::FileType;

use super::writer::WrittenFile;
use super::*;
use crate::domain::models::NotionImportReport;
use crate::domain::ports::ImportVisibility;
use crate::domain::service::WorkspaceImporter;

/// A synthetic Autodesk account: its tree, each file's bytes (or the
/// failure its download meets), and whether its connection still stands
/// when a plan is staged.
#[derive(Default)]
struct Account {
    inventory: Inventory,
    bytes: HashMap<String, std::result::Result<Vec<u8>, FusionError>>,
    disconnected: bool,
    lost_before_staging: bool,
    downloads: Mutex<Vec<String>>,
}

struct StillThere(bool);

#[async_trait::async_trait]
impl ConnectionCheck for StillThere {
    async fn still_current(&self) -> std::result::Result<(), FusionError> {
        match self.0 {
            true => Ok(()),
            false => Err(FusionError::NotConnected),
        }
    }
}

#[async_trait::async_trait]
impl FusionConnections for Account {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, FusionError> {
        Ok(!self.disconnected)
    }

    async fn read(
        &self,
        _: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<FusionRead, FusionError> {
        progress(ReadProgress {
            folders: self.inventory.folders.len(),
            files: self.inventory.files.len(),
        });
        Ok(FusionRead {
            inventory: self.inventory.clone(),
            connection: Box::new(StillThere(!self.lost_before_staging)),
        })
    }

    async fn download(
        &self,
        _: &MacroUserIdStr<'static>,
        file: &FusionFile,
    ) -> std::result::Result<Vec<u8>, FusionError> {
        self.downloads.lock().unwrap().push(file.item_id.clone());
        self.bytes
            .get(&file.item_id)
            .cloned()
            .unwrap_or(Err(FusionError::NotFound))
    }
}

fn file(item: &str, folder: &str, name: &str, file_type: &str) -> FusionFile {
    FusionFile {
        item_id: item.into(),
        folder: NodeId::Folder(folder.into()),
        version_id: format!("{item}?version=3"),
        version_number: Some(3),
        name: name.into(),
        file_type: Some(file_type.into()),
        size: Some(3),
        storage: Some(StorageObject {
            bucket: "wip.dm.prod".into(),
            object: format!("{item}.bin"),
        }),
    }
}

/// One hub, one project and its top folder with a subfolder: a design and
/// a drawing (no stored file) on top, a STEP export below.
fn account() -> Account {
    Account {
        inventory: Inventory {
            folders: vec![
                Folder {
                    id: NodeId::Hub("a.hub".into()),
                    parent: None,
                    name: "Synthetic hub".into(),
                },
                Folder {
                    id: NodeId::Project("a.project".into()),
                    parent: Some(NodeId::Hub("a.hub".into())),
                    name: "Bracket project".into(),
                },
                Folder {
                    id: NodeId::Folder("urn:top".into()),
                    parent: Some(NodeId::Project("a.project".into())),
                    name: "Project Files".into(),
                },
                Folder {
                    id: NodeId::Folder("urn:sub".into()),
                    parent: Some(NodeId::Folder("urn:top".into())),
                    name: "Exports".into(),
                },
            ],
            files: vec![
                file("urn:design", "urn:top", "Bracket", "f3d"),
                FusionFile {
                    storage: None,
                    ..file("urn:drawing", "urn:top", "Bracket drawing", "f2d")
                },
                file("urn:step", "urn:sub", "Bracket.step", "step"),
            ],
            warnings: vec!["1 item skipped: its latest version was not listed.".into()],
        },
        bytes: HashMap::from([
            ("urn:design".to_owned(), Ok(b"f3d".to_vec())),
            ("urn:step".to_owned(), Ok(b"stp".to_vec())),
        ]),
        ..Account::default()
    }
}

fn fusion_service(
    pool: &PgPool,
    writer: Arc<Writer>,
    account: Arc<Account>,
    tracker: TaskTracker,
) -> ImportServiceImpl<
    PgImportRepo,
    NoConnector,
    Writer,
    crate::domain::service::NoSlackSource,
    Connected,
> {
    ImportServiceImpl::new(
        PgImportRepo::new(pool.clone()),
        no_connections(),
        writer,
        Arc::new(ai_usage::NoOpUsageRecorder),
    )
    .with_notion_connections(Arc::new(Connected))
    .with_job_shutdown(CancellationToken::new(), tracker)
    .with_fusion(account)
}

/// A review for `owner`'s Fusion plan, as the agent presents it.
async fn present(pool: &PgPool, service: &Service, owner: &MacroUserIdStr<'static>) -> Uuid {
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(pool)
    .await
    .unwrap();
    service
        .attach_workspace_review(
            owner,
            ImportSource::Fusion,
            review,
            AgentSessionId::new_from_uuid(session),
        )
        .await
        .unwrap();
    review
}

/// Plan, present, approve and finish writing one Fusion import; the plan's
/// report and the final one.
async fn import(
    pool: &PgPool,
    writer: Arc<Writer>,
    account: Arc<Account>,
    owner: &MacroUserIdStr<'static>,
    sharing: Option<NotionSharing>,
) -> (NotionImportReport, NotionImportReport) {
    let tracker = TaskTracker::new();
    let service = fusion_service(pool, writer, account, tracker.clone());
    let planned = service
        .prepare_workspace_import(
            owner,
            ImportSource::Fusion,
            sharing,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    match service
        .start_workspace_write(
            owner,
            ImportSource::Fusion,
            review,
            NotionWriteChoices::default(),
        )
        .await
    {
        Ok(_) => {}
        // A re-run whose plan holds nothing new.
        Err(ImportError::RunNotReviewable(_)) => {}
        Err(error) => panic!("{error:?}"),
    }
    tracker.close();
    tracker.wait().await;
    let done = service
        .workspace_import_report(owner, ImportSource::Fusion)
        .await
        .unwrap();
    (planned, done)
}

/// The folder the writer made with `name`, and its parent.
fn made(writer: &Writer, name: &str) -> (Uuid, Option<Uuid>) {
    let records = writer.folder_records.lock().unwrap();
    let (id, _, parent) = records
        .iter()
        .find(|(_, found, _)| found == name)
        .unwrap_or_else(|| panic!("no folder {name}: {records:?}"));
    (*id, *parent)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn imports_the_tree_as_folders_and_files_and_a_rerun_adds_nothing(pool: PgPool) {
    let owner = user("fusion-owner");
    let writer = Arc::new(Writer::default());
    let account = Arc::new(account());

    let (planned, report) = import(&pool, writer.clone(), account.clone(), &owner, None).await;

    // The plan: four folders and two files copied, the drawing left out.
    assert_eq!(planned.projects, 4, "{planned:?}");
    assert_eq!(planned.pages, 3);
    assert_eq!(planned.documents, 2);
    assert_eq!(planned.skip, 1);
    assert!(!planned.on_team);
    assert_eq!(
        planned.warnings,
        ["1 item skipped: its latest version was not listed."]
    );

    // One Macro folder per node, nested as in Fusion, kept personal.
    let (hub, hub_parent) = made(&writer, "Synthetic hub");
    let (project, project_parent) = made(&writer, "Bracket project");
    let (top, top_parent) = made(&writer, "Project Files");
    let (sub, sub_parent) = made(&writer, "Exports");
    assert_eq!(hub_parent, None);
    assert_eq!(project_parent, Some(hub));
    assert_eq!(top_parent, Some(project));
    assert_eq!(sub_parent, Some(top));
    assert!(
        writer
            .folder_visibilities
            .lock()
            .unwrap()
            .iter()
            .all(|(_, visibility)| *visibility == ImportVisibility::Personal)
    );

    // Each file its own type, in its folder, named without its extension.
    let mut files = writer.files.lock().unwrap().clone();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    let summary: Vec<(String, FileType, usize, Option<Uuid>)> = files
        .iter()
        .map(|file: &WrittenFile| (file.name.clone(), file.file_type, file.bytes, file.folder))
        .collect();
    assert_eq!(
        summary,
        [
            ("Bracket".to_owned(), FileType::F3d, 3, Some(top)),
            ("Bracket".to_owned(), FileType::Step, 3, Some(sub)),
        ]
    );
    assert!(writer.shares.lock().unwrap().is_empty());
    // The drawing is never downloaded.
    let mut downloads = account.downloads.lock().unwrap().clone();
    downloads.sort();
    assert_eq!(downloads, ["urn:design", "urn:step"]);

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.imported, 6);
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Fusion), None)
        .await
        .unwrap();
    let design = rows
        .iter()
        .find(|row| row.foreign_id == "urn:design")
        .unwrap();
    assert_eq!(design.status, ImportStatus::Imported);
    assert_eq!(design.entity_type.as_deref(), Some("document"));
    assert_eq!(design.team_id, None);
    let drawing = rows
        .iter()
        .find(|row| row.foreign_id == "urn:drawing")
        .unwrap();
    assert_eq!(drawing.status, ImportStatus::Discarded);

    // Again: what was imported stays imported, and nothing is downloaded or
    // made twice. The new plan holds only the drawing it leaves out again,
    // and never counts the earlier import's rows as its own.
    let (replanned, _) = import(&pool, writer.clone(), account.clone(), &owner, None).await;
    assert_eq!(
        (
            replanned.projects,
            replanned.pages,
            replanned.documents,
            replanned.skip,
            replanned.imported,
            replanned.review_id,
        ),
        (0, 1, 0, 1, 0, None),
        "{replanned:?}"
    );
    assert_eq!(writer.files.lock().unwrap().len(), 2);
    assert_eq!(writer.folder_records.lock().unwrap().len(), 4);
    assert_eq!(account.downloads.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_file_whose_download_fails_is_reported_and_the_rest_are_written(pool: PgPool) {
    let owner = user("fusion-owner");
    let writer = Arc::new(Writer::default());
    let mut failing = account();
    failing
        .bytes
        .insert("urn:design".into(), Err(FusionError::TooLarge));
    failing.bytes.insert(
        "urn:step".into(),
        Err(FusionError::Unavailable { status: 503 }),
    );
    failing
        .inventory
        .files
        .push(file("urn:part", "urn:sub", "Part.iges", "iges"));
    failing.bytes.insert("urn:part".into(), Ok(b"igs".to_vec()));
    let (_, report) = import(&pool, writer.clone(), Arc::new(failing), &owner, None).await;

    let files = writer.files.lock().unwrap().clone();
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(files[0].file_type, FileType::Iges);
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert_eq!(report.failure_count, 2, "{:?}", report.failures);
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Fusion), None)
        .await
        .unwrap();
    let error = |key: &str| {
        rows.iter()
            .find(|row| row.foreign_id == key)
            .unwrap()
            .last_error
            .clone()
    };
    assert_eq!(
        error("urn:design").as_deref(),
        Some("It is larger than the 100 MiB an import downloads.")
    );
    assert_eq!(
        error("urn:step").as_deref(),
        Some("Autodesk Fusion couldn't be reached.")
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_user_without_autodesk_is_refused_before_a_run_starts(pool: PgPool) {
    let owner = user("fusion-owner");
    let service = fusion_service(
        &pool,
        Arc::new(Writer::default()),
        Arc::new(Account {
            disconnected: true,
            ..account()
        }),
        TaskTracker::new(),
    );
    let refused = service
        .prepare_workspace_import(&owner, ImportSource::Fusion, None, Duration::from_secs(5))
        .await;
    assert!(
        matches!(refused, Err(ImportError::Fusion(FusionError::NotConnected))),
        "{refused:?}"
    );
    let report = service
        .workspace_import_report(&owner, ImportSource::Fusion)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_connection_gone_before_staging_stages_nothing(pool: PgPool) {
    let owner = user("fusion-owner");
    let tracker = TaskTracker::new();
    let service = fusion_service(
        &pool,
        Arc::new(Writer::default()),
        Arc::new(Account {
            lost_before_staging: true,
            ..account()
        }),
        tracker.clone(),
    );
    service
        .prepare_workspace_import(&owner, ImportSource::Fusion, None, Duration::from_secs(60))
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Fusion)
        .await
        .unwrap();
    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(report.error_kind, Some(RunErrorKind::NotConnected));
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Fusion), None)
        .await
        .unwrap();
    assert!(rows.is_empty(), "{rows:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_team_plan_shares_its_folders_and_links_a_teammates_files(pool: PgPool) {
    let team = Uuid::now_v7();
    let first = teammate(&pool, "fusion-first", team).await;
    let second = teammate(&pool, "fusion-second", team).await;
    let account = Arc::new(account());

    let first_writer = Arc::new(Writer::default());
    let (_, report) = import(
        &pool,
        first_writer.clone(),
        account.clone(),
        &first,
        Some(NotionSharing::Team),
    )
    .await;
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(
        first_writer
            .files
            .lock()
            .unwrap()
            .iter()
            .all(|file| file.visibility == ImportVisibility::Shared)
    );
    let shares = first_writer.shares.lock().unwrap().clone();
    assert_eq!(
        shares
            .iter()
            .filter(|share| matches!(share, SharedEntity::Folder(_)))
            .count(),
        4
    );
    assert_eq!(
        shares
            .iter()
            .filter(|share| matches!(share, SharedEntity::Document(_)))
            .count(),
        2
    );

    // The teammate's plan links every copy the first one made.
    let second_writer = Arc::new(Writer::default());
    let (planned, report) = import(
        &pool,
        second_writer.clone(),
        account.clone(),
        &second,
        Some(NotionSharing::Team),
    )
    .await;
    assert_eq!(planned.already_in_macro, 6, "{planned:?}");
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(second_writer.files.lock().unwrap().is_empty());
    assert!(second_writer.folder_records.lock().unwrap().is_empty());
    assert_eq!(account.downloads.lock().unwrap().len(), 2);
}
