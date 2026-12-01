//! A Google Drive import against the real ledger, a scripted Drive and an
//! in-memory Macro: plan, approve, write, re-run, a failed item, a crash
//! mid-write, and an unconnected user.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use import_drive::domain::{
    DriveConnections, DriveError, ExportFormat, FileId, Inventory, Item, ItemKind, ReadProgress,
};

use super::*;
use crate::domain::models::{DriveLoss, DriveLossCount, NotionImportReport};
use crate::domain::ports::{DriveImportWriter, ImportError, ImportVisibility};
use crate::domain::service::WorkspaceImporter;

const ROOT: &str = "0AFakeRootFolder01Uk9PVA";

fn id(value: &str) -> FileId {
    FileId::try_from(value.to_owned()).unwrap()
}

fn item(file: &str, name: &str, kind: ItemKind, mime: &str, parent: Option<&str>) -> Item {
    Item {
        id: id(file),
        name: name.to_owned(),
        kind,
        mime_type: mime.to_owned(),
        parent: parent.map(id),
        size: None,
        created: Some("2026-01-02T10:00:00Z".to_owned()),
        modified: Some("2026-03-04T10:00:00Z".to_owned()),
    }
}

fn sized(mut item: Item, size: u64) -> Item {
    item.size = Some(size);
    item
}

/// A scripted My Drive with one of each case the write must handle, parents
/// first as the reader lists it.
fn drive() -> Inventory {
    Inventory {
        root: id(ROOT),
        items: vec![
            item(
                "1FolderProjects0001",
                "Projects",
                ItemKind::Folder,
                "application/vnd.google-apps.folder",
                None,
            ),
            item(
                "1ShortcutToBrief01",
                "Brief (shortcut)",
                ItemKind::Shortcut,
                "application/vnd.google-apps.shortcut",
                None,
            ),
            item(
                "1FormSignup0000001",
                "Signup form",
                ItemKind::OtherGoogle,
                "application/vnd.google-apps.form",
                None,
            ),
            item(
                "1DocPlan00000000001",
                "Launch plan",
                ItemKind::Document,
                "application/vnd.google-apps.document",
                Some("1FolderProjects0001"),
            ),
            sized(
                item(
                    "1PdfBrief0000000001",
                    "Brief.pdf",
                    ItemKind::File,
                    "application/pdf",
                    Some("1FolderProjects0001"),
                ),
                6,
            ),
            item(
                "1SheetBudget000001",
                "Budget",
                ItemKind::Spreadsheet,
                "application/vnd.google-apps.spreadsheet",
                Some("1FolderProjects0001"),
            ),
            item(
                "1Folder2025000001",
                "2025",
                ItemKind::Folder,
                "application/vnd.google-apps.folder",
                Some("1FolderProjects0001"),
            ),
            sized(
                item(
                    "1VideoLarge000001",
                    "Recording.mp4",
                    ItemKind::File,
                    "video/mp4",
                    Some("1Folder2025000001"),
                ),
                60 * 1024 * 1024,
            ),
            sized(
                item(
                    "1OddFile000000001",
                    "data.xyz",
                    ItemKind::File,
                    "application/octet-stream",
                    Some("1Folder2025000001"),
                ),
                3,
            ),
        ],
        outside_my_drive: 2,
        warnings: Vec::new(),
    }
}

/// A scripted Drive: the inventory, and what each export or download answers.
struct Reader {
    inventory: Inventory,
    exports: HashMap<(String, ExportFormat), Vec<u8>>,
    downloads: HashMap<String, Vec<u8>>,
    /// Items whose next export or download fails, once each.
    failing: Mutex<HashSet<String>>,
    /// Items Google refuses to export as too large.
    too_large: HashSet<String>,
    connected: bool,
    /// Every export and download asked for.
    fetched: Mutex<Vec<String>>,
    /// How many times My Drive was listed.
    listings: Mutex<usize>,
}

fn reader() -> Reader {
    Reader {
        inventory: drive(),
        exports: HashMap::from([
            (
                ("1DocPlan00000000001".to_owned(), ExportFormat::Markdown),
                b"# Launch plan\n\nShip it.\n\n![][image1]\n\n[image1]: <data:image/png;base64,iVBORw0KGgo=>\n"
                    .to_vec(),
            ),
            (
                ("1SheetBudget000001".to_owned(), ExportFormat::Xlsx),
                b"PK\x03\x04sheet".to_vec(),
            ),
        ]),
        downloads: HashMap::from([(
            "1PdfBrief0000000001".to_owned(),
            b"%PDF\xff\x00".to_vec(),
        )]),
        failing: Mutex::default(),
        too_large: HashSet::new(),
        connected: true,
        fetched: Mutex::default(),
        listings: Mutex::default(),
    }
}

impl Reader {
    fn fetch(&self, file: &FileId) -> std::result::Result<(), DriveError> {
        self.fetched.lock().unwrap().push(file.to_string());
        if self.failing.lock().unwrap().remove(file.as_str()) {
            return Err(DriveError::Unavailable);
        }
        Ok(())
    }
}

#[async_trait]
impl DriveConnections for Reader {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, DriveError> {
        Ok(self.connected)
    }
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<Inventory, DriveError> {
        *self.listings.lock().unwrap() += 1;
        if !self.connected {
            return Err(DriveError::NotConnected);
        }
        progress(ReadProgress {
            items: self.inventory.items.len(),
        });
        Ok(self.inventory.clone())
    }
    async fn export(
        &self,
        _: &MacroUserIdStr<'static>,
        file: &FileId,
        format: ExportFormat,
    ) -> std::result::Result<Vec<u8>, DriveError> {
        self.fetch(file)?;
        if self.too_large.contains(file.as_str()) {
            return Err(DriveError::ExportTooLarge);
        }
        Ok(self.exports[&(file.to_string(), format)].clone())
    }
    async fn download(
        &self,
        _: &MacroUserIdStr<'static>,
        file: &FileId,
        limit: u64,
    ) -> std::result::Result<Vec<u8>, DriveError> {
        self.fetch(file)?;
        let bytes = self.downloads[file.as_str()].clone();
        assert!(bytes.len() as u64 <= limit);
        Ok(bytes)
    }
}

/// A folder as made.
#[derive(Debug, Clone, PartialEq)]
struct MadeFolder {
    id: Uuid,
    name: String,
    parent: Option<Uuid>,
}

/// A document or file as made.
#[derive(Debug, Clone, PartialEq)]
struct Made {
    name: String,
    file_type: String,
    body: Vec<u8>,
    folder: Option<Uuid>,
    dates: Option<SourceDates>,
}

/// The user's Macro in memory. Documents and files are keyed by id, so a
/// repeat with the same id finds the earlier one, as Macro's would.
#[derive(Default)]
struct Macro {
    folders: Mutex<Vec<MadeFolder>>,
    documents: Mutex<HashMap<Uuid, Made>>,
    /// Items with these names are created, then the call fails, as a crash
    /// between creating and recording would; once each.
    crash_after_create: Mutex<HashSet<String>>,
    /// Creating the item with this name signals shutdown after it is made,
    /// then fails, as a process stopping mid-call would.
    stop_after_create: Mutex<Option<(String, CancellationToken)>>,
    /// Every visibility asked for.
    visibilities: Mutex<Vec<ImportVisibility>>,
}

impl Macro {
    fn crash(&self, name: &str) -> anyhow::Result<()> {
        if self.crash_after_create.lock().unwrap().remove(name) {
            anyhow::bail!("the process stopped");
        }
        let stop = self
            .stop_after_create
            .lock()
            .unwrap()
            .take_if(|(stop, _)| stop == name);
        if let Some((_, shutdown)) = stop {
            shutdown.cancel();
            anyhow::bail!("the process is stopping");
        }
        Ok(())
    }

    fn folder(&self, name: &str) -> MadeFolder {
        self.folders
            .lock()
            .unwrap()
            .iter()
            .find(|folder| folder.name == name)
            .unwrap()
            .clone()
    }

    fn made(&self, name: &str) -> Made {
        self.documents
            .lock()
            .unwrap()
            .values()
            .find(|made| made.name == name)
            .unwrap()
            .clone()
    }
}

#[async_trait]
impl DriveImportWriter for Macro {
    fn file_type(&self, name: &str, _mime_type: &str) -> Option<String> {
        let extension = name.rsplit_once('.')?.1.to_lowercase();
        ["pdf", "png", "xlsx", "pptx", "docx", "mp4"]
            .contains(&extension.as_str())
            .then_some(extension)
    }
    async fn create_folder(
        &self,
        _: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        let id = Uuid::now_v7();
        self.folders.lock().unwrap().push(MadeFolder {
            id,
            name: name.to_owned(),
            parent,
        });
        self.crash(name)?;
        Ok(id)
    }
    async fn create_markdown(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        self.documents
            .lock()
            .unwrap()
            .entry(id)
            .or_insert_with(|| Made {
                name: name.to_owned(),
                file_type: "md".to_owned(),
                body: markdown.as_bytes().to_vec(),
                folder,
                dates,
            });
        self.crash(name)?;
        Ok(id)
    }
    async fn create_file(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        file_type: &str,
        bytes: Vec<u8>,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        self.documents
            .lock()
            .unwrap()
            .entry(id)
            .or_insert_with(|| Made {
                name: name.to_owned(),
                file_type: file_type.to_owned(),
                body: bytes,
                folder,
                dates,
            });
        self.crash(name)?;
        Ok(id)
    }
}

/// The `enable-google-drive-import` rollout as a switch a test can flip.
struct Rollout(std::sync::atomic::AtomicBool);

impl Rollout {
    fn on() -> Arc<Self> {
        Arc::new(Self(true.into()))
    }
    fn turn_off(&self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[async_trait]
impl crate::domain::ports::ImportRollout for Rollout {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, source: ImportSource) -> bool {
        assert_eq!(source, ImportSource::GoogleDrive);
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn drive_service(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    tracker: TaskTracker,
) -> Service {
    service(pool, Writer::default(), CancellationToken::new(), tracker)
        .with_drive(reader, writer)
        .with_import_rollout(Rollout::on())
}

/// A review for `owner`'s Drive plan, as the agent presents it.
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
            ImportSource::GoogleDrive,
            review,
            AgentSessionId::new_from_uuid(session),
        )
        .await
        .unwrap();
    review
}

/// Plan, present, approve and finish writing one Drive import.
async fn import(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let tracker = TaskTracker::new();
    let service = drive_service(pool, reader, writer, tracker.clone());
    let planned = service
        .prepare_workspace_import(
            owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    match service
        .start_workspace_write(
            owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
    {
        Ok(_) => {}
        // A re-run whose plan holds nothing new.
        Err(ImportError::NotReady(_)) => {}
        Err(error) => panic!("{error:?}"),
    }
    tracker.close();
    tracker.wait().await;
    service
        .workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn writes_my_drive_into_folders_documents_and_files_and_reruns_add_nothing(pool: PgPool) {
    let owner = teammate(&pool, "drive-owner", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);

    // The tree, under one folder for My Drive.
    let root = writer.folder("Google Drive");
    assert_eq!(root.parent, None);
    let projects = writer.folder("Projects");
    assert_eq!(projects.parent, Some(root.id));
    assert_eq!(writer.folder("2025").parent, Some(projects.id));
    assert_eq!(writer.folders.lock().unwrap().len(), 3);

    // A Doc becomes markdown without its embedded image, in its folder, with
    // Drive's dates.
    let plan = writer.made("Launch plan");
    assert_eq!(plan.file_type, "md");
    assert_eq!(
        String::from_utf8(plan.body).unwrap(),
        "# Launch plan\n\nShip it.\n\n\n\n"
    );
    assert_eq!(plan.folder, Some(projects.id));
    let dates = plan.dates.unwrap();
    assert_eq!(dates.created.to_rfc3339(), "2026-01-02T10:00:00+00:00");
    assert_eq!(dates.last_edited.to_rfc3339(), "2026-03-04T10:00:00+00:00");

    // An upload keeps its bytes; a Sheet is exported to a workbook.
    let brief = writer.made("Brief.pdf");
    assert_eq!(brief.file_type, "pdf");
    assert_eq!(brief.body, b"%PDF\xff\x00");
    assert_eq!(brief.folder, Some(projects.id));
    let budget = writer.made("Budget");
    assert_eq!(budget.file_type, "xlsx");
    assert_eq!(budget.body, b"PK\x03\x04sheet");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);

    // Everything goes to the user's own Macro.
    assert!(
        writer
            .visibilities
            .lock()
            .unwrap()
            .iter()
            .all(|visibility| *visibility == ImportVisibility::Personal)
    );
    // Skipped items are never fetched.
    let fetched = reader.fetched.lock().unwrap().clone();
    assert!(!fetched.iter().any(|file| file == "1VideoLarge000001"));
    assert!(!fetched.iter().any(|file| file == "1OddFile000000001"));

    let drive = report.drive.unwrap();
    assert_eq!((drive.folders, drive.documents, drive.files), (3, 1, 2));
    assert_eq!(drive.bytes, 6);
    assert_eq!(drive.outside_my_drive, 2);
    assert_eq!(drive.file_limit, 50 * 1024 * 1024);
    assert_eq!(
        drive.losses,
        [
            DriveLossCount {
                loss: DriveLoss::TooLarge,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::UnsupportedFileType,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::UnsupportedGoogleType,
                count: 1
            },
            DriveLossCount {
                loss: DriveLoss::Shortcut,
                count: 1
            },
        ]
    );

    // A second run of the same Drive makes nothing new.
    import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_failed_item_is_reported_and_the_next_run_writes_only_it(pool: PgPool) {
    let owner = teammate(&pool, "drive-retry", Uuid::now_v7()).await;
    let reader = reader();
    reader
        .failing
        .lock()
        .unwrap()
        .insert("1PdfBrief0000000001".to_owned());
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(report.failures[0].title, "Brief.pdf");
    assert_eq!(
        report.error.as_deref(),
        Some("1 objects could not be imported. Plan again to retry them.")
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 2);

    let fetched_before = reader.fetched.lock().unwrap().len();
    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{report:?}");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    // Only the failed file was fetched again.
    assert_eq!(
        reader.fetched.lock().unwrap()[fetched_before..],
        ["1PdfBrief0000000001".to_owned()]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_cut_short_by_shutdown_is_finished_by_the_next_process_without_duplicates(
    pool: PgPool,
) {
    let owner = teammate(&pool, "drive-handover", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    let tracker = TaskTracker::new();
    let first = service(&pool, Writer::default(), shutdown, tracker.clone())
        .with_drive(reader.clone(), writer.clone())
        .with_import_rollout(Rollout::on());
    first
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(&pool, &first, &owner).await;
    first
        .start_workspace_write(
            &owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    // The first process made the folders and the Doc, then stopped.
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 1);

    // The next process adopts the run on a report read and finishes it.
    let tracker = TaskTracker::new();
    let next = drive_service(&pool, reader, writer.clone(), tracker.clone());
    next.workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    let report = next
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    // Folders resumed through their markers, the Doc through its id.
    assert_eq!(writer.folders.lock().unwrap().len(), 3);
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_google_will_not_export_fails_with_a_reason_the_card_can_show(pool: PgPool) {
    let owner = teammate(&pool, "drive-big-doc", Uuid::now_v7()).await;
    let mut reader = reader();
    reader.too_large.insert("1DocPlan00000000001".to_owned());
    let writer = Arc::new(Macro::default());

    let report = import(&pool, Arc::new(reader), writer.clone(), &owner).await;

    assert_eq!(report.failures.len(), 1, "{report:?}");
    assert_eq!(
        report.failures[0].reason.as_deref(),
        Some("Google Drive would not export this Doc because it is too large.")
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_a_connection_the_user_is_asked_to_connect_and_no_import_fails(pool: PgPool) {
    let owner = teammate(&pool, "drive-unconnected", Uuid::now_v7()).await;
    let mut reader = reader();
    reader.connected = false;
    let service = drive_service(
        &pool,
        Arc::new(reader),
        Arc::new(Macro::default()),
        TaskTracker::new(),
    );

    let result = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;

    assert!(
        matches!(result, Err(ImportError::Drive(DriveError::NotConnected))),
        "{result:?}"
    );
    let report = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_the_rollout_flag_nothing_is_planned_or_read(pool: PgPool) {
    let owner = teammate(&pool, "drive-flag-off", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    // A host without a flag client: the Drive import is off.
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_drive(reader.clone(), Arc::new(Macro::default()));

    let result = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(5),
        )
        .await;

    assert!(
        matches!(
            result,
            Err(ImportError::NotRolledOut(ImportSource::GoogleDrive))
        ),
        "{result:?}"
    );
    assert_eq!(*reader.listings.lock().unwrap(), 0);
    let report = service
        .workspace_import_report(&owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    assert_eq!(report.status, None, "{report:?}");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_write_approved_after_the_flag_went_off_reads_nothing_from_drive(pool: PgPool) {
    let owner = teammate(&pool, "drive-flag-turned-off", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let rollout = Rollout::on();
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_drive(reader.clone(), writer.clone())
    .with_import_rollout(rollout.clone());
    let planned = service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(&pool, &service, &owner).await;

    rollout.turn_off();
    let started = service
        .start_workspace_write(
            &owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await;
    tracker.close();
    tracker.wait().await;

    assert!(
        matches!(
            started,
            Err(ImportError::NotRolledOut(ImportSource::GoogleDrive))
        ),
        "{started:?}"
    );
    assert!(reader.fetched.lock().unwrap().is_empty());
    assert!(writer.documents.lock().unwrap().is_empty());
}
