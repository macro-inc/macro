//! A Google Drive import against the real ledger, a scripted Drive and an
//! in-memory Macro. This module holds the fixtures; each child module holds
//! the tests of one behaviour.

mod access;
mod fence;
mod order;
mod privacy;
mod resume;
mod write;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use import_drive_core::{
    DriveConnections, DriveError, ExportFormat, FileId, Inventory, Item, ItemKind, ReadProgress,
};

use super::*;
use documents_outbound::import_copies::test_support as copies;
use import_core::models::{DriveLoss, DriveLossCount, NotionImportReport};
use import_core::ports::{
    DriveImportWriter, DriveTarget, ImportError, ImportVisibility, PrivateFilingRefused,
};
use import_core::service::WorkspaceImporter;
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
    /// Items whose every export or download fails with this error.
    errors: Mutex<HashMap<String, fn() -> DriveError>>,
    /// Items Google refuses to export as too large.
    too_large: HashSet<String>,
    connected: bool,
    /// Every export and download asked for.
    fetched: Mutex<Vec<String>>,
    /// How many times My Drive was listed.
    listings: Mutex<usize>,
    /// After this many exports and downloads, the grant stops working (401).
    lost_after: Option<usize>,
    /// What reads answer once the grant stopped working.
    lost_with: fn() -> DriveError,
    /// What listing My Drive answers instead of the inventory.
    listing_error: Option<fn() -> DriveError>,
    /// Listing My Drive takes this long.
    listing_delay: Option<Duration>,
    /// Listing My Drive pauses here, once.
    listing_pause: Mutex<Option<Arc<Pause>>>,
    /// Reading (exporting or downloading) the file with this id pauses
    /// here, once.
    download_pauses: Mutex<HashMap<String, Arc<Pause>>>,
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
        errors: Mutex::default(),
        too_large: HashSet::new(),
        connected: true,
        fetched: Mutex::default(),
        listings: Mutex::default(),
        lost_after: None,
        lost_with: || DriveError::AccessLost,
        listing_error: None,
        listing_delay: None,
        listing_pause: Mutex::default(),
        download_pauses: Mutex::default(),
    }
}

impl Reader {
    fn fetch(&self, file: &FileId) -> std::result::Result<(), DriveError> {
        if self
            .lost_after
            .is_some_and(|after| self.fetched.lock().unwrap().len() >= after)
        {
            return Err((self.lost_with)());
        }
        self.fetched.lock().unwrap().push(file.to_string());
        if self.failing.lock().unwrap().remove(file.as_str()) {
            return Err(DriveError::Unavailable);
        }
        if let Some(error) = self.errors.lock().unwrap().get(file.as_str()) {
            return Err(error());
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
        _: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<Inventory, DriveError> {
        *self.listings.lock().unwrap() += 1;
        if !self.connected {
            return Err(DriveError::NotConnected);
        }
        if let Some(delay) = self.listing_delay {
            tokio::time::sleep(delay).await;
        }
        let pause = self.listing_pause.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.release.notified().await;
        }
        if let Some(error) = self.listing_error {
            return Err(error());
        }
        progress(ReadProgress {
            items: self.inventory.items.len(),
        });
        Ok(self.inventory.clone())
    }
    async fn export(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        file: &FileId,
        format: ExportFormat,
        limit: u64,
    ) -> std::result::Result<Vec<u8>, DriveError> {
        // Google exports up to 10 MB, apart from the 50 MB download cap.
        assert_eq!(
            limit,
            import_core::service::drive_workspace::EXPORT_LIMIT,
            "an export asks for Google's export cap"
        );
        let pause = self.download_pauses.lock().unwrap().remove(file.as_str());
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.release.notified().await;
        }
        self.fetch(file)?;
        if self.too_large.contains(file.as_str()) {
            return Err(DriveError::ExportTooLarge);
        }
        Ok(self.exports[&(file.to_string(), format)].clone())
    }
    async fn download(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &str,
        file: &FileId,
        limit: u64,
    ) -> std::result::Result<Vec<u8>, DriveError> {
        let pause = self.download_pauses.lock().unwrap().remove(file.as_str());
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.release.notified().await;
        }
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
    /// Whether it is published (ready), as the documents table says (the
    /// import publishes it; read back by [`Macro::refresh`]).
    ready: bool,
    /// Whether its content is stored (a process that dies before the
    /// content write leaves a row without it).
    stored: bool,
    /// Whether it is in its owner's trash, as the documents table says.
    trashed: bool,
}

/// A create held mid-upload until the test releases it.
#[derive(Default)]
struct Pause {
    reached: tokio::sync::Notify,
    release: tokio::sync::Notify,
    /// Whether the upload fails once released.
    fails: std::sync::atomic::AtomicBool,
    /// Pause before the document row is made instead of after.
    before_row: std::sync::atomic::AtomicBool,
}

impl Pause {
    /// Hold the next create of `name` on `writer`.
    fn on(writer: &Macro, name: &str) -> Arc<Self> {
        let pause = Arc::new(Self::default());
        writer
            .pauses
            .lock()
            .unwrap()
            .entry(name.to_owned())
            .or_default()
            .push_back(pause.clone());
        pause
    }

    /// Hold the next create of `name` on `writer` before its row is made.
    fn before_row(writer: &Macro, name: &str) -> Arc<Self> {
        let pause = Self::on(writer, name);
        pause
            .before_row
            .store(true, std::sync::atomic::Ordering::SeqCst);
        pause
    }

    /// Hold the next read of Drive file `file` on `reader`.
    fn on_download(reader: &Reader, file: &str) -> Arc<Self> {
        let pause = Arc::new(Self::default());
        reader
            .download_pauses
            .lock()
            .unwrap()
            .insert(file.to_owned(), pause.clone());
        pause
    }
}

/// The user's Macro in memory. Documents and files are keyed by id, and
/// creating one under a taken id fails, as Macro's does. Each document also
/// gets a row in the test database's documents table, created Pending, which
/// the import's fenced repo statements publish or remove; [`Macro::refresh`]
/// reads that back.
#[derive(Default)]
struct Macro {
    /// The test database, set by [`Macro::attach`].
    pool: std::sync::OnceLock<PgPool>,
    folders: Mutex<Vec<MadeFolder>>,
    documents: Mutex<HashMap<Uuid, Made>>,
    /// Items with these names are created, then the call fails, as a crash
    /// between creating and recording would; once each.
    crash_after_create: Mutex<HashSet<String>>,
    /// Creating the item with this name signals shutdown after it is made,
    /// then fails, as a process stopping mid-call would.
    stop_after_create: Mutex<Option<(String, CancellationToken)>>,
    /// Creating the item with this name leaves it pending (its row made and
    /// its content stored, not marked ready), signals shutdown and fails,
    /// as a process dying between storing and marking would.
    stop_before_ready: Mutex<Option<(String, CancellationToken)>>,
    /// Creating the item with this name leaves its row made with no content
    /// stored, signals shutdown and fails, as a process dying before the
    /// content write would.
    stop_before_store: Mutex<Option<(String, CancellationToken)>>,
    /// Content stored under these ids for documents that were removed.
    orphans: Mutex<HashSet<Uuid>>,
    /// Items with these names are made Ready by the upload finalizer as soon
    /// as their row and bytes are in (an object under the ordinary key).
    finalized_on_upload: Mutex<HashSet<String>>,
    /// Creating an item with this name pauses at each of these, in turn,
    /// once its row is made and before its content is stored (an upload in
    /// flight).
    pauses: Mutex<HashMap<String, std::collections::VecDeque<Arc<Pause>>>>,
    /// Creating the item with this name fails before anything is stored
    /// (an upload or validation failure), once each.
    failing_creates: Mutex<HashSet<String>>,
    /// Every visibility asked for.
    visibilities: Mutex<Vec<ImportVisibility>>,
    /// Folders the owner shared with someone; what is inside is reachable.
    shared: Mutex<HashSet<Uuid>>,
    /// Folders with these names fail to be created, once each.
    failing_folders: Mutex<HashSet<String>>,
    /// Right before filing the item with the first name (after the import's
    /// own check), the owner shares the folder with the second name.
    share_before_filing: Mutex<Option<(String, String)>>,
    /// Right after the item with this name is filed, the owner shares the
    /// folder it was filed in.
    share_after_filing: Mutex<Option<String>>,
    /// At the given filing of the item with this name (counting from 1),
    /// after the import's own check, the owner shares the folder it is
    /// about to be filed in.
    share_destination_at_filing: Mutex<Option<(String, usize)>>,
    /// Right after the item with this name is filed, the owner deletes the
    /// folder it was filed in.
    delete_after_filing: Mutex<Option<String>>,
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
        let share_destination = {
            let mut at = self.share_destination_at_filing.lock().unwrap();
            match at.as_mut() {
                Some((item, filing)) if item == name && *filing <= 1 => {
                    *at = None;
                    true
                }
                Some((item, filing)) if item == name => {
                    *filing -= 1;
                    false
                }
                _ => false,
            }
        };
        if let (true, Some(folder)) = (share_destination, folder) {
            self.shared.lock().unwrap().insert(folder);
        }
        if let Some(folder) = folder
            && self.reachable(folder)
        {
            return Err(PrivateFilingRefused.into());
        }
        let share = self
            .share_after_filing
            .lock()
            .unwrap()
            .take_if(|item| item == name);
        if let (Some(_), Some(folder)) = (share, folder) {
            self.shared.lock().unwrap().insert(folder);
        }
        let delete = self
            .delete_after_filing
            .lock()
            .unwrap()
            .take_if(|item| item == name);
        if let (Some(_), Some(folder)) = (delete, folder) {
            self.folders
                .lock()
                .unwrap()
                .retain(|made| made.id != folder);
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

    /// Use `pool` as Macro's documents table.
    fn attach(&self, pool: &PgPool) {
        let _ = self.pool.set(pool.clone());
    }

    fn pool(&self) -> &PgPool {
        self.pool
            .get()
            .expect("the fake Macro is attached to the test database")
    }

    /// Read back what the import's statements did to the documents table:
    /// published copies are ready, trashed ones trashed, removed ones gone
    /// (their stored content an orphan).
    async fn refresh(&self) {
        let ids: Vec<Uuid> = self.documents.lock().unwrap().keys().copied().collect();
        for id in ids {
            let row = copies::read(self.pool(), id).await.unwrap();
            let mut documents = self.documents.lock().unwrap();
            match row {
                Some(row) => {
                    if let Some(made) = documents.get_mut(&id) {
                        made.ready = row.ready;
                        made.trashed = row.trashed;
                    }
                }
                None => {
                    if let Some(made) = documents.remove(&id)
                        && made.stored
                        && made.file_type == "md"
                    {
                        self.orphans.lock().unwrap().insert(id);
                    }
                }
            }
        }
    }

    /// Leave only the content of document `id`: its row is removed, as a
    /// creator's cleanup after a failed create would.
    async fn orphan(&self, id: Uuid) {
        self.documents.lock().unwrap().remove(&id);
        self.orphans.lock().unwrap().insert(id);
        copies::remove_row(self.pool(), id).await.unwrap();
    }

    /// Store `made` under `id`, Pending, as the import's create does.
    async fn create(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        mut made: Made,
    ) -> anyhow::Result<Uuid> {
        let name = made.name.clone();
        self.file(&name, made.folder)?;
        if self.failing_creates.lock().unwrap().remove(&name) {
            anyhow::bail!("the upload failed");
        }
        let unstored = self
            .stop_before_store
            .lock()
            .unwrap()
            .take_if(|(stop, _)| *stop == name);
        let stop = self
            .stop_before_ready
            .lock()
            .unwrap()
            .take_if(|(stop, _)| *stop == name)
            .or(unstored.clone());
        let pause = self
            .pauses
            .lock()
            .unwrap()
            .get_mut(&name)
            .and_then(std::collections::VecDeque::pop_front);
        // A create held before its row is made goes on as an ordinary one.
        let pause = match pause {
            Some(pause) if pause.before_row.load(std::sync::atomic::Ordering::SeqCst) => {
                pause.reached.notify_one();
                pause.release.notified().await;
                None
            }
            pause => pause,
        };
        made.ready = false;
        made.stored = unstored.is_none() && pause.is_none();
        if self.orphans.lock().unwrap().contains(&id) {
            anyhow::bail!("conflict: content is already stored under this id");
        }
        if self.documents.lock().unwrap().contains_key(&id) {
            anyhow::bail!("conflict: a document already has this id");
        }
        copies::insert_pending(
            self.pool(),
            id,
            &made.name,
            user.as_ref(),
            &made.file_type,
            made.folder,
            (made.file_type != "md").then_some(made.body.as_slice()),
        )
        .await?;
        if self.finalized_on_upload.lock().unwrap().contains(&name) {
            copies::finalize_upload(self.pool(), id).await?;
        }
        self.documents.lock().unwrap().insert(id, made);
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.release.notified().await;
            // The upload lands now, whatever happened to the row meanwhile.
            if pause.fails.load(std::sync::atomic::Ordering::SeqCst) {
                anyhow::bail!("the upload failed");
            }
            match self.documents.lock().unwrap().get_mut(&id) {
                Some(made) => made.stored = true,
                None => {
                    self.orphans.lock().unwrap().insert(id);
                }
            }
        }
        if let Some((_, shutdown)) = stop {
            shutdown.cancel();
            anyhow::bail!("the process died before the copy was published");
        }
        self.crash(&name)?;
        Ok(id)
    }

    fn made(&self, name: &str) -> Made {
        self.documents
            .lock()
            .unwrap()
            .values()
            .find(|made| made.name == name && !made.trashed)
            .unwrap()
            .clone()
    }

    /// How many documents are made and not in the trash.
    fn live(&self) -> usize {
        self.documents
            .lock()
            .unwrap()
            .values()
            .filter(|made| !made.trashed)
            .count()
    }
}

#[async_trait]
impl DriveImportWriter for Macro {
    async fn prepare_target(
        &self,
        user: &MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<DriveTarget> {
        let row = copies::read(self.pool(), id).await?;
        let Some(row) = row else {
            return Ok(if self.orphans.lock().unwrap().contains(&id) {
                DriveTarget::Unfinished
            } else {
                DriveTarget::Free
            });
        };
        anyhow::ensure!(row.owner == user.as_ref(), "another owner's document");
        if row.trashed {
            return Ok(DriveTarget::Trashed);
        }
        if row.ready {
            return Ok(DriveTarget::Complete);
        }
        let documents = self.documents.lock().unwrap();
        // Only markdown has stored content to publish as it is.
        Ok(match documents.get(&id) {
            Some(made) if made.stored && made.file_type == "md" => DriveTarget::Stored {
                folder: made.folder,
            },
            _ => DriveTarget::Unfinished,
        })
    }
    async fn folder_is_shared(
        &self,
        _: &MacroUserIdStr<'static>,
        folder: Uuid,
    ) -> anyhow::Result<bool> {
        // As the projects service does, a folder that is gone is an error.
        anyhow::ensure!(
            self.folders
                .lock()
                .unwrap()
                .iter()
                .any(|made| made.id == folder),
            "the folder is unavailable"
        );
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
    fn copy_name(&self, name: &str, _: Option<FileType>) -> String {
        name.to_owned()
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
        user: &MacroUserIdStr<'static>,
        id: Uuid,
        name: &str,
        markdown: &str,
        folder: Option<Uuid>,
        dates: Option<SourceDates>,
        visibility: ImportVisibility,
    ) -> anyhow::Result<Uuid> {
        self.visibilities.lock().unwrap().push(visibility);
        self.create(
            user,
            id,
            Made {
                name: name.to_owned(),
                file_type: "md".to_owned(),
                body: markdown.as_bytes().to_vec(),
                folder,
                dates,
                ready: false,
                stored: true,
                trashed: false,
            },
        )
        .await
    }
    async fn create_file(
        &self,
        user: &MacroUserIdStr<'static>,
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
            user,
            id,
            Made {
                name: name.to_owned(),
                file_type: file_type.as_str().to_owned(),
                body: bytes,
                folder,
                dates,
                ready: false,
                stored: true,
                trashed: false,
            },
        )
        .await
    }
}

/// The `enable-google-drive-import` rollout as a switch a test can flip.
struct Rollout(std::sync::atomic::AtomicBool, Mutex<Option<Arc<Pause>>>);

impl Rollout {
    fn on() -> Arc<Self> {
        Arc::new(Self(true.into(), Mutex::default()))
    }
    /// On, with its first check (a plan's start) held at the returned pause.
    fn on_pausing() -> (Arc<Self>, Arc<Pause>) {
        let pause = Arc::new(Pause::default());
        (
            Arc::new(Self(true.into(), Mutex::new(Some(pause.clone())))),
            pause,
        )
    }
    fn turn_off(&self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[async_trait]
impl import_core::ports::ImportRollout for Rollout {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, source: ImportSource) -> bool {
        assert_eq!(source, ImportSource::GoogleDrive);
        let pause = self.1.lock().unwrap().take();
        if let Some(pause) = pause {
            pause.reached.notify_one();
            pause.release.notified().await;
        }
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

fn drive_service(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    tracker: TaskTracker,
) -> Service {
    writer.attach(pool);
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
    let service = drive_service(pool, reader, writer.clone(), tracker.clone());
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
    writer.refresh().await;
    (report, started)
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
    writer.attach(pool);
    let first = service(pool, Writer::default(), shutdown, tracker.clone())
        .with_drive(reader, writer.clone())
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
    writer.refresh().await;
}

/// The next process adopts the stopped run on a report read and finishes it.
async fn adopt(
    pool: &PgPool,
    reader: Arc<Reader>,
    writer: Arc<Macro>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let tracker = TaskTracker::new();
    let next = drive_service(pool, reader, writer.clone(), tracker.clone());
    next.workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap();
    tracker.close();
    tracker.wait().await;
    writer.refresh().await;
    next.workspace_import_report(owner, ImportSource::GoogleDrive)
        .await
        .unwrap()
}

/// Whether anyone but the owner can reach what is filed in `folder`.
async fn reachable_by_others(writer: &Macro, folder: Option<Uuid>) -> bool {
    match folder {
        Some(folder) => writer
            .folder_is_shared(&owner_of_nothing(), folder)
            .await
            .unwrap(),
        None => false,
    }
}

fn owner_of_nothing() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|nobody@example.com").unwrap()
}
