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
use crate::domain::ports::{
    DriveImportWriter, DriveTarget, ImportError, ImportVisibility, PrivateFilingRefused,
};
use crate::domain::service::WorkspaceImporter;
use model_file_type::FileType;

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
        can_download: true,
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
        _limit: u64,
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
    /// Whether its content was made ready; a process that dies after
    /// creating the row and before that leaves it pending.
    ready: bool,
}

/// The user's Macro in memory. Documents and files are keyed by id, and
/// creating one under a taken id fails, as Macro's does.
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
    /// Creating the item with this name leaves it pending (its row made,
    /// its content not ready), signals shutdown and fails, as a process
    /// dying mid-create would.
    stop_before_ready: Mutex<Option<(String, CancellationToken)>>,
    /// Every visibility asked for.
    visibilities: Mutex<Vec<ImportVisibility>>,
    /// Folders the owner shared with someone; what is inside is reachable.
    shared: Mutex<HashSet<Uuid>>,
    /// Folders with these names fail to be created, once each.
    failing_folders: Mutex<HashSet<String>>,
    /// Right before filing the item with the first name (after the import's
    /// own check), the owner shares the folder with the second name.
    share_before_filing: Mutex<Option<(String, String)>>,
}

impl Macro {
    /// The filing guard: the owner may share right before `name` is filed;
    /// filing into a folder anyone else can reach is refused.
    fn file(&self, name: &str, folder: Option<Uuid>) -> anyhow::Result<()> {
        let share = self
            .share_before_filing
            .lock()
            .unwrap()
            .take_if(|(item, _)| item == name);
        if let Some((_, shared)) = share {
            let shared = self.folder(&shared).id;
            self.shared.lock().unwrap().insert(shared);
        }
        if let Some(folder) = folder
            && self.reachable(folder)
        {
            return Err(PrivateFilingRefused.into());
        }
        Ok(())
    }

    /// Whether `folder` or a folder above it is shared.
    fn reachable(&self, folder: Uuid) -> bool {
        let folders = self.folders.lock().unwrap();
        let shared = self.shared.lock().unwrap();
        let mut current = Some(folder);
        while let Some(id) = current {
            if shared.contains(&id) {
                return true;
            }
            current = folders
                .iter()
                .find(|folder| folder.id == id)
                .and_then(|folder| folder.parent);
        }
        false
    }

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

    /// Store `made` under `id`, as the document service's create does.
    fn create(&self, id: Uuid, mut made: Made) -> anyhow::Result<Uuid> {
        let name = made.name.clone();
        self.file(&name, made.folder)?;
        let stop = self
            .stop_before_ready
            .lock()
            .unwrap()
            .take_if(|(stop, _)| *stop == name);
        made.ready = stop.is_none();
        {
            let mut documents = self.documents.lock().unwrap();
            if documents.contains_key(&id) {
                anyhow::bail!("conflict: a document already has this id");
            }
            documents.insert(id, made);
        }
        if let Some((_, shutdown)) = stop {
            shutdown.cancel();
            anyhow::bail!("the process died before the content was ready");
        }
        self.crash(&name)?;
        Ok(id)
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
    async fn prepare_target(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<DriveTarget> {
        let mut documents = self.documents.lock().unwrap();
        match documents.get(&id) {
            Some(made) if made.ready => Ok(DriveTarget::Complete),
            Some(_) => {
                documents.remove(&id);
                Ok(DriveTarget::Free)
            }
            None => Ok(DriveTarget::Free),
        }
    }
    async fn folder_has_explicit_grant(
        &self,
        _: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        Ok(self.reachable(folder))
    }
    async fn folder_exists(
        &self,
        _: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        Ok(self
            .folders
            .lock()
            .unwrap()
            .iter()
            .any(|made| made.id == folder))
    }
    fn name_limit(&self, folder: bool) -> usize {
        if folder { 100 } else { 200 }
    }
    fn file_type(&self, name: &str) -> Option<FileType> {
        let extension = name.rsplit_once('.')?.1.to_lowercase();
        ["pdf", "png", "xlsx", "pptx", "docx", "mp4"]
            .contains(&extension.as_str())
            .then(|| extension.parse().unwrap())
    }
    async fn create_folder(
        &self,
        _: &MacroUserIdStr<'static>,
        name: &str,
        parent: Option<Uuid>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        if self.failing_folders.lock().unwrap().remove(name) {
            anyhow::bail!("the project service is unavailable");
        }
        // The project service refuses longer names.
        if name.chars().count() > 100 {
            anyhow::bail!("the folder name is too long");
        }
        self.file(name, parent)?;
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
        self.create(
            id,
            Made {
                name: name.to_owned(),
                file_type: "md".to_owned(),
                body: markdown.as_bytes().to_vec(),
                folder,
                dates,
                ready: true,
            },
        )
    }
    async fn create_file(
        &self,
        _: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        file_type: FileType,
        bytes: Vec<u8>,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        self.create(
            id,
            Made {
                name: name.to_owned(),
                file_type: file_type.as_str().to_owned(),
                body: bytes,
                folder,
                dates,
                ready: true,
            },
        )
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
    let (report, started) = import_leaving_out(pool, reader, writer, owner, &[]).await;
    started.unwrap();
    report
}

/// Plan, present and approve, with the owner leaving the rows of these Drive
/// ids out; the report after the write, and how starting it went.
async fn import_leaving_out(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
    left_out: &[&str],
) -> (NotionImportReport, std::result::Result<(), ImportError>) {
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
    let mut excluded = Vec::new();
    for file in left_out {
        excluded.push(
            sqlx::query_scalar!(
                "SELECT id FROM import_entity WHERE user_id = $1 AND source = 'google_drive' AND foreign_id = $2",
                owner.as_ref(),
                file
            )
            .fetch_one(pool)
            .await
            .unwrap(),
        );
    }
    let started = service
        .start_workspace_write(
            owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices {
                excluded,
                ..NotionWriteChoices::default()
            },
        )
        .await
        .map(|_| ());
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    (report, started)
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

    // A second run of the same Drive completes and makes nothing new.
    let fetched = reader.fetched.lock().unwrap().len();
    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;
    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    // Projects, 2025, the Doc, the PDF and the Sheet.
    assert_eq!(report.drive.unwrap().already_imported, 5);
    assert_eq!(reader.fetched.lock().unwrap().len(), fetched);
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

/// Plan and approve `owner`'s Drive on a process that stops through
/// `shutdown`, and run its write until it does.
async fn write_until_stopped(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
    shutdown: CancellationToken,
) {
    let tracker = TaskTracker::new();
    let first = service(pool, Writer::default(), shutdown, tracker.clone())
        .with_drive(reader, writer)
        .with_import_rollout(Rollout::on());
    first
        .prepare_workspace_import(
            owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(pool, &first, owner).await;
    first
        .start_workspace_write(
            owner,
            ImportSource::GoogleDrive,
            review,
            NotionWriteChoices::default(),
        )
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
}

/// The next process adopts the stopped run on a report read and finishes it.
async fn adopt(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let tracker = TaskTracker::new();
    let next = drive_service(pool, reader, writer, tracker.clone());
    next.workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    next.workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_whose_content_was_never_ready_is_written_again_on_resume(pool: PgPool) {
    let owner = teammate(&pool, "drive-doc-pending", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_before_ready.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    assert!(!writer.made("Launch plan").ready);

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let doc = writer.made("Launch plan");
    assert!(doc.ready);
    assert!(doc.body.starts_with(b"# Launch plan"));
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_file_whose_upload_never_finished_is_written_again_on_resume(pool: PgPool) {
    let owner = teammate(&pool, "drive-file-pending", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_before_ready.lock().unwrap() = Some(("Brief.pdf".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    assert!(!writer.made("Brief.pdf").ready);

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let file = writer.made("Brief.pdf");
    assert!(file.ready);
    assert_eq!(file.body, b"%PDF\xff\x00");
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_doc_finished_before_the_stop_is_settled_without_reading_drive(pool: PgPool) {
    let owner = teammate(&pool, "drive-doc-done", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    assert!(writer.made("Launch plan").ready);
    // Drive can no longer give the Doc.
    reader
        .failing
        .lock()
        .unwrap()
        .insert("1DocPlan00000000001".to_owned());
    let fetched_before = reader.fetched.lock().unwrap().len();

    let report = adopt(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    assert!(
        !reader.fetched.lock().unwrap()[fetched_before..]
            .contains(&"1DocPlan00000000001".to_owned())
    );
    assert_eq!(writer.documents.lock().unwrap().len(), 3);
}

/// Whether anyone but the owner can reach what is filed in `folder`.
async fn reachable_by_others(writer: &Macro, folder: Option<Uuid>) -> bool {
    match folder {
        Some(folder) => writer
            .folder_has_explicit_grant(&owner_of_nothing(), folder)
            .await
            .unwrap(),
        None => false,
    }
}

fn owner_of_nothing() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|nobody@example.com").unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rerun_never_files_new_items_into_a_folder_the_owner_shared(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-rerun", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects");
    writer.shared.lock().unwrap().insert(projects.id);

    let mut grown = reader();
    grown.inventory.items.push(item(
        "1DocNotes000000001",
        "Kickoff notes",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    grown.exports.insert(
        ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
        b"# Kickoff notes\n".to_vec(),
    );
    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let notes = writer.made("Kickoff notes");
    assert_ne!(notes.folder, Some(projects.id));
    assert!(!reachable_by_others(&writer, notes.folder).await);
    // Filed in a private folder of the same name; the shared one is untouched.
    let twin = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .find(|folder| Some(folder.id) == notes.folder)
        .cloned()
        .unwrap();
    assert_eq!(twin.name, "Projects");
    assert_eq!(writer.made("Launch plan").folder, Some(projects.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_write_never_files_into_a_folder_shared_after_it_stopped(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-adopt", Uuid::now_v7()).await;
    let reader = Arc::new(reader());
    let writer = Arc::new(Macro::default());
    let shutdown = CancellationToken::new();
    *writer.stop_after_create.lock().unwrap() = Some(("Launch plan".into(), shutdown.clone()));
    write_until_stopped(&pool, reader.clone(), writer.clone(), &owner, shutdown).await;
    // The whole import's root folder is shared while no process runs.
    let root = writer.folder("Google Drive");
    writer.shared.lock().unwrap().insert(root.id);

    let report = adopt(&pool, reader, writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    for name in ["Brief.pdf", "Budget"] {
        let made = writer.made(name);
        assert!(made.folder.is_some(), "{name}");
        assert!(!reachable_by_others(&writer, made.folder).await, "{name}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_left_out_earlier_is_written_before_a_new_subfolder_in_it(pool: PgPool) {
    let owner = teammate(&pool, "drive-replan-order", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    // The first review leaves Projects out; what is in it goes to the top.
    import_leaving_out(
        &pool,
        Arc::new(reader()),
        writer.clone(),
        &owner,
        &["1FolderProjects0001"],
    )
    .await
    .1
    .unwrap();
    assert_eq!(writer.folder("2025").parent, None);
    assert!(
        writer
            .folders
            .lock()
            .unwrap()
            .iter()
            .all(|f| f.name != "Projects")
    );

    // Drive gains a subfolder of Projects; the next review keeps Projects.
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1FolderQ3000000001",
        "Q3",
        ItemKind::Folder,
        "application/vnd.google-apps.folder",
        Some("1FolderProjects0001"),
    ));
    grown.inventory.items.push(item(
        "1DocQ3Plan00000001",
        "Q3 plan",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderQ3000000001"),
    ));
    grown.exports.insert(
        ("1DocQ3Plan00000001".to_owned(), ExportFormat::Markdown),
        b"# Q3 plan\n".to_vec(),
    );
    let report = import(&pool, Arc::new(grown), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let projects = writer.folder("Projects");
    let q3 = writer.folder("Q3");
    assert_eq!(q3.parent, Some(projects.id));
    assert_eq!(writer.made("Q3 plan").folder, Some(q3.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn items_in_a_folder_that_failed_wait_for_the_next_run(pool: PgPool) {
    let owner = teammate(&pool, "drive-parent-failed", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    writer
        .failing_folders
        .lock()
        .unwrap()
        .insert("Projects".to_owned());

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;

    // Projects failed; nothing in it was filed at the top in its place.
    assert!(
        writer
            .folders
            .lock()
            .unwrap()
            .iter()
            .all(|f| f.name != "Projects")
    );
    assert!(writer.documents.lock().unwrap().is_empty(), "{report:?}");
    let failed: Vec<&str> = report.failures.iter().map(|f| f.title.as_str()).collect();
    assert!(failed.contains(&"Projects"), "{report:?}");
    assert!(failed.contains(&"Launch plan"), "{report:?}");

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    assert!(report.failures.is_empty(), "{report:?}");
    let projects = writer.folder("Projects");
    assert_eq!(writer.made("Launch plan").folder, Some(projects.id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn what_drive_will_not_let_the_user_download_or_size_is_skipped_with_its_loss(pool: PgPool) {
    let owner = teammate(&pool, "drive-restricted", Uuid::now_v7()).await;
    let mut reader = reader();
    for item in &mut reader.inventory.items {
        match item.name.as_str() {
            // Its owner turned off downloads.
            "Launch plan" => item.can_download = false,
            // Drive lists no size.
            "Brief.pdf" => item.size = None,
            _ => {}
        }
    }
    let reader = Arc::new(reader);
    let writer = Arc::new(Macro::default());

    let report = import(&pool, reader.clone(), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let losses = report.drive.unwrap().losses;
    assert!(
        losses.contains(&DriveLossCount {
            loss: DriveLoss::Restricted,
            count: 1
        }),
        "{losses:?}"
    );
    assert!(
        losses.contains(&DriveLossCount {
            loss: DriveLoss::UnknownSize,
            count: 1
        }),
        "{losses:?}"
    );
    let fetched = reader.fetched.lock().unwrap().clone();
    assert!(!fetched.contains(&"1DocPlan00000000001".to_owned()));
    assert!(!fetched.contains(&"1PdfBrief0000000001".to_owned()));
    assert_eq!(writer.documents.lock().unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_resumed_write_that_never_claimed_its_rows_fails_instead_of_completing(pool: PgPool) {
    let owner = teammate(&pool, "drive-unclaimed", Uuid::now_v7()).await;
    let service = drive_service(
        &pool,
        Arc::new(reader()),
        Arc::new(Macro::default()),
        TaskTracker::new(),
    );
    service
        .prepare_workspace_import(
            &owner,
            ImportSource::GoogleDrive,
            None,
            Duration::from_secs(60),
        )
        .await
        .unwrap();
    let review = present(&pool, &service, &owner).await;

    // The write was admitted, then its process died before claiming a row.
    let written = service
        .scoped(ImportSource::GoogleDrive)
        .write_drive(
            &owner,
            review,
            &crate::domain::service::workspace::run::JobControl::new(CancellationToken::new()),
        )
        .await;

    assert!(
        matches!(written, Err(ImportError::WriteNeverStarted)),
        "{written:?}"
    );
    let error = written.unwrap_err();
    assert_eq!(
        crate::domain::service::notion_workspace::failure_kind(&error),
        RunErrorKind::Interrupted
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_shared_between_the_check_and_the_filing_never_gets_the_item(pool: PgPool) {
    let owner = teammate(&pool, "drive-shared-race", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    // The owner shares Projects after the import checked it, right before
    // the PDF is filed there.
    *writer.share_before_filing.lock().unwrap() =
        Some(("Brief.pdf".to_owned(), "Projects".to_owned()));

    let report = import(&pool, Arc::new(reader()), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{report:?}");
    let brief = writer.made("Brief.pdf");
    assert_ne!(brief.folder, Some(writer.folder("Projects").id));
    assert!(!writer.reachable(brief.folder.unwrap()));
    // What was filed before the share stays where it was.
    assert_eq!(
        writer.made("Launch plan").folder,
        Some(writer.folder("Projects").id)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deleted_private_folder_is_replaced_once_for_every_new_item(pool: PgPool) {
    let owner = teammate(&pool, "drive-twin-deleted", Uuid::now_v7()).await;
    let writer = Arc::new(Macro::default());
    import(&pool, Arc::new(reader()), writer.clone(), &owner).await;
    let projects = writer.folder("Projects").id;
    writer.shared.lock().unwrap().insert(projects);
    let mut grown = reader();
    grown.inventory.items.push(item(
        "1DocNotes000000001",
        "Kickoff notes",
        ItemKind::Document,
        "application/vnd.google-apps.document",
        Some("1FolderProjects0001"),
    ));
    grown.exports.insert(
        ("1DocNotes000000001".to_owned(), ExportFormat::Markdown),
        b"# Kickoff notes\n".to_vec(),
    );
    import(&pool, Arc::new(grown), writer.clone(), &owner).await;
    let first_twin = writer.made("Kickoff notes").folder.unwrap();
    // The owner deletes the private folder.
    writer
        .folders
        .lock()
        .unwrap()
        .retain(|folder| folder.id != first_twin);

    let mut more = reader();
    for (file, name) in [
        ("1DocMore0000000001", "Agenda"),
        ("1DocMore0000000002", "Minutes"),
    ] {
        more.inventory.items.push(item(
            file,
            name,
            ItemKind::Document,
            "application/vnd.google-apps.document",
            Some("1FolderProjects0001"),
        ));
        more.exports.insert(
            (file.to_owned(), ExportFormat::Markdown),
            format!("# {name}\n").into_bytes(),
        );
    }
    let report = import(&pool, Arc::new(more), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let agenda = writer.made("Agenda").folder.unwrap();
    assert_eq!(writer.made("Minutes").folder, Some(agenda));
    assert_ne!(agenda, first_twin);
    assert!(!writer.reachable(agenda));
    let twins = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .filter(|folder| folder.name == "Projects" && folder.id != projects)
        .count();
    // The deleted twin and exactly one replacement.
    assert_eq!(twins, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_folder_name_longer_than_folders_take_is_cut_and_its_items_follow(pool: PgPool) {
    let owner = teammate(&pool, "drive-long-folder", Uuid::now_v7()).await;
    let long = "Quarterly planning ".repeat(6);
    let mut reader = reader();
    for item in &mut reader.inventory.items {
        if item.name == "Projects" {
            item.name = long.clone();
        }
    }
    let writer = Arc::new(Macro::default());

    let report = import(&pool, Arc::new(reader), writer.clone(), &owner).await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    let folder = writer
        .folders
        .lock()
        .unwrap()
        .iter()
        .find(|folder| folder.name.starts_with("Quarterly"))
        .cloned()
        .unwrap();
    assert_eq!(folder.name.chars().count(), 100);
    assert_eq!(writer.made("Launch plan").folder, Some(folder.id));
}
