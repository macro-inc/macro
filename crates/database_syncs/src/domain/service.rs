//! The syncs service: every decision beyond the receipt its caller minted,
//! over its ports. Runs live in `run`.

mod run;
#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use databases::domain::models::{DatabaseError, Viewer};
use databases::domain::ports::CreatorAccess;
use entity_access::domain::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, RequiredPermission,
};
use import_notion::domain::inventory::all_users;
use import_notion::domain::macro_cells::{PeopleMap, Person, capped_name};
use import_notion::domain::model::{
    NotionId, NotionPage, NotionValue, ReferenceKind, RowsNext, SearchHit, SearchObject,
};
use import_notion::domain::ports::{NotionApi, NotionConnections, NotionError};
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{DatabaseId, DatabaseOp, TableChange};

use crate::domain::columns::{WantedColumn, reconcile, unique_name};
use crate::domain::models::{
    AvailableSources, DatabaseSync, DatabaseSyncError, FinishedClaim, GranolaAvailability, NewSync,
    NewSyncRecord, NotionAvailability, NotionDataSourceSummary, SourceClaim, SourceKind, SyncId,
    SyncSource,
};
use crate::domain::ports::{
    DatabaseSyncsRepo, DatabaseSyncsService, GranolaMeetings, SyncTables, TeamDirectory,
};
use crate::domain::source::{
    GRANOLA_TABLE_NAME, NotionColumns, SourceItem, granola_columns, granola_item, table_id,
};

/// How long a worker holds a sync; a run is cut off well before.
pub const LEASE: Duration = Duration::from_secs(15 * 60);

/// How often a Granola table syncs; new meetings also mark it due.
const GRANOLA_EVERY: Duration = Duration::from_secs(15 * 60);

/// How often a Notion table syncs.
const NOTION_EVERY: Duration = Duration::from_secs(30 * 60);

/// Name for a source with a blank title.
const UNTITLED: &str = "Untitled";

/// How long a run reads a Notion data source before it stops, writes what it
/// read, and leaves the rest to the next run, which resumes where it stopped.
/// Well inside the run's budget, so the writes always get their turn.
const READ_BUDGET: Duration = Duration::from_secs(LEASE.as_secs() / 5);

/// Pages of search results discovery reads before it stops; 100 each.
const DISCOVERY_PAGES: usize = 20;

/// How long a run spends reading one Notion row's cut-off people and
/// related pages before it gives the row up as unread for this scan: a
/// bound on how far one row can carry a read past its budget, and well
/// inside it, so every run reads at least one row.
const ROW_BUDGET: Duration = Duration::from_secs(READ_BUDGET.as_secs() / 3);

/// Times a synced table's create picks its name again after another table
/// took it first.
const TABLE_NAME_ATTEMPTS: u8 = 3;

/// How long a run reads Notion's user directory before it treats people as
/// unknown and leaves their cells as they are.
const DIRECTORY_BUDGET: Duration = Duration::from_secs(60);

/// The syncs service over its ports.
#[derive(Debug, Clone)]
pub struct DatabaseSyncsServiceImpl<Repository, Tables, Access, Granola, Notion, Team> {
    repository: Repository,
    tables: Tables,
    access: Access,
    granola: Granola,
    notion: Notion,
    team: Team,
}

impl<Repository, Tables, Access, Granola, Notion, Team>
    DatabaseSyncsServiceImpl<Repository, Tables, Access, Granola, Notion, Team>
{
    /// A service from its ports.
    pub fn new(
        repository: Repository,
        tables: Tables,
        access: Access,
        granola: Granola,
        notion: Notion,
        team: Team,
    ) -> Self {
        Self {
            repository,
            tables,
            access,
            granola,
            notion,
            team,
        }
    }
}

/// Why a source could not be read.
#[derive(Debug)]
enum SourceError {
    /// The user has not connected it.
    Disconnected,
    /// It is gone, or the connection may not read it.
    NotFound,
    /// It asked Macro to slow down, and retries ran out.
    RateLimited {
        /// How long it asked to wait, when it said.
        retry_after: Option<Duration>,
    },
    /// It could not be read just now.
    Unavailable(rootcause::Report),
    /// It refused the point a resumed read started from; the read starts
    /// over.
    ResumeRejected,
    /// Macro failed to read what the source needs.
    Internal(rootcause::Report),
}

impl From<SourceError> for DatabaseSyncError {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::Disconnected => DatabaseSyncError::SourceDisconnected,
            SourceError::NotFound => DatabaseSyncError::SourceNotFound,
            SourceError::RateLimited { retry_after } => {
                DatabaseSyncError::RateLimited { retry_after }
            }
            SourceError::Unavailable(report) => DatabaseSyncError::SourceUnavailable(report),
            SourceError::ResumeRejected => DatabaseSyncError::SourceUnavailable(
                rootcause::report!("the source refused where the read resumed"),
            ),
            SourceError::Internal(report) => DatabaseSyncError::Repository(report),
        }
    }
}

fn notion_error(error: NotionError) -> SourceError {
    match error {
        NotionError::NotFound | NotionError::Forbidden => SourceError::NotFound,
        NotionError::AccessLost | NotionError::ConnectionUnavailable => SourceError::Disconnected,
        NotionError::RateLimited { retry_after } => SourceError::RateLimited { retry_after },
        NotionError::Upstream { .. }
        | NotionError::Decode(_)
        | NotionError::IncompleteViewList
        | NotionError::Transport { .. } => {
            // Only the class: a Notion message or decode detail can quote
            // the workspace's content.
            let class = <&'static str>::from(error.class());
            SourceError::Unavailable(rootcause::report!("reading Notion failed ({class})"))
        }
    }
}

/// What a run read of its source: one part of a scan, or all of it.
struct SourceRead {
    wanted: Vec<WantedColumn>,
    items: Vec<SourceItem>,
    /// Whether this part read every row it was given; a scan with an
    /// unclean part deletes nothing.
    clean: bool,
    /// Where the next part starts, when this one stopped before the end.
    resume: Option<String>,
}

/// A data source's rows as far as one run read them.
struct NotionRows {
    rows: Vec<NotionPage>,
    clean: bool,
    resume: Option<NotionResume>,
}

/// Where a Notion read resumes: the query page it stopped in (`None` for
/// the first), and the rows of that page it already read.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct NotionResume {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    done: Vec<NotionId>,
}

/// The database a receipt was minted for.
fn receipt_database_id<Level: RequiredPermission>(
    receipt: &EntityAccessReceipt<Level>,
) -> Result<DatabaseId, DatabaseSyncError> {
    let entity = receipt.entity();
    if entity.entity_type != EntityType::Database {
        return Err(DatabaseSyncError::NotFound);
    }
    entity
        .entity_id
        .parse()
        .map_err(|_| DatabaseSyncError::NotFound)
}

fn database_error(error: DatabaseError) -> DatabaseSyncError {
    match error {
        DatabaseError::NotFound => DatabaseSyncError::NotFound,
        other => DatabaseSyncError::Database(other),
    }
}

/// Whether `stored` syncs `source` into the database: a Notion data source
/// for any editor, Granola meetings only for their creator.
fn same_source(
    stored: &DatabaseSync,
    database_id: DatabaseId,
    source: &SyncSource,
    creator: &MacroUserIdStr<'static>,
) -> bool {
    let creators_own = match source {
        SyncSource::GranolaMeetings => &stored.created_by == creator,
        SyncSource::NotionDataSource { .. } => true,
    };
    stored.database_id == database_id && &stored.source == source && creators_own
}

/// How a create was answered, for its span.
#[derive(Debug, Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum CreateOutcome {
    /// With the sync an earlier attempt under the same id made.
    Retried,
    /// With the source's live sync, which another request stored.
    Deduplicated,
    /// With a new sync under the requested id, which this request stored.
    Created,
    /// With a new sync this request stored under the id of another create's
    /// claim, which it finished.
    CompletedOther,
}

/// Who stored the sync a claimed table went to.
enum Finished {
    /// This request.
    Here(DatabaseSync),
    /// Another request, or another writer.
    Elsewhere(DatabaseSync),
}

/// When a sync of this kind runs next.
fn cadence(kind: SourceKind) -> Duration {
    match kind {
        SourceKind::GranolaMeetings => GRANOLA_EVERY,
        SourceKind::NotionDataSource => NOTION_EVERY,
    }
}

impl<Repository, Tables, Access, Granola, Notion, Team>
    DatabaseSyncsServiceImpl<Repository, Tables, Access, Granola, Notion, Team>
where
    Repository: DatabaseSyncsRepo,
    Tables: SyncTables,
    Access: CreatorAccess,
    Granola: GranolaMeetings,
    Notion: NotionConnections,
    Team: TeamDirectory,
{
    /// The sync a retried create already made: one with the same id, of the
    /// same source of the same database. Another sync under the id refuses
    /// the create.
    async fn retried(
        &self,
        sync: &NewSync,
        creator: &MacroUserIdStr<'static>,
        database_id: DatabaseId,
    ) -> Result<Option<DatabaseSync>, DatabaseSyncError> {
        let Some(existing) = self
            .repository
            .sync(sync.id)
            .await
            .map_err(DatabaseSyncError::Repository)?
        else {
            return Ok(None);
        };

        if same_source(&existing, database_id, &sync.source, creator) {
            Ok(Some(existing))
        } else {
            Err(DatabaseSyncError::IdTaken)
        }
    }

    /// The database's live sync of `source` (for Granola, `creator`'s), if any.
    async fn source_sync(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> Result<Option<DatabaseSync>, DatabaseSyncError> {
        self.repository
            .source_sync(database_id, source, creator)
            .await
            .map_err(DatabaseSyncError::Repository)
    }

    /// The user's Notion workspace.
    async fn notion_api(&self, user: &MacroUserIdStr<'static>) -> Result<Notion::Api, SourceError> {
        self.notion
            .for_user(user)
            .await
            .map_err(notion_error)?
            .ok_or(SourceError::Disconnected)
    }

    /// What a new table for the source is called, and its columns.
    async fn source_columns(
        &self,
        user: &MacroUserIdStr<'static>,
        sync_id: SyncId,
        source: &SyncSource,
    ) -> Result<(String, Vec<WantedColumn>), SourceError> {
        match source {
            SyncSource::GranolaMeetings => {
                let connected = self
                    .granola
                    .connected(user)
                    .await
                    .map_err(SourceError::Internal)?;
                if !connected {
                    return Err(SourceError::Disconnected);
                }
                Ok((GRANOLA_TABLE_NAME.to_string(), granola_columns(sync_id)))
            }
            SyncSource::NotionDataSource { data_source_id } => {
                let api = self.notion_api(user).await?;
                let data_source = api
                    .data_source(data_source_id)
                    .await
                    .map_err(notion_error)?;
                if data_source.in_trash {
                    return Err(SourceError::NotFound);
                }
                let mut name = capped_name(&data_source.title);
                if name.is_empty() {
                    name = UNTITLED.to_string();
                }
                let columns = NotionColumns::new(sync_id, &data_source);
                Ok((name, columns.wanted().to_vec()))
            }
        }
    }

    /// What the source holds now, from `resume` when the last run stopped
    /// reading early.
    async fn read_source(
        &self,
        user: &MacroUserIdStr<'static>,
        sync_id: SyncId,
        source: &SyncSource,
        resume: Option<String>,
    ) -> Result<SourceRead, SourceError> {
        match source {
            SyncSource::GranolaMeetings => {
                // Meetings already imported stay synced even when Granola is
                // disconnected; new ones stop arriving.
                let meetings = self
                    .granola
                    .meetings(user)
                    .await
                    .map_err(SourceError::Internal)?;
                Ok(SourceRead {
                    wanted: granola_columns(sync_id),
                    items: meetings.iter().map(granola_item).collect(),
                    clean: true,
                    resume: None,
                })
            }
            SyncSource::NotionDataSource { data_source_id } => {
                self.read_notion(user, sync_id, data_source_id, resume)
                    .await
            }
        }
    }

    async fn read_notion(
        &self,
        user: &MacroUserIdStr<'static>,
        sync_id: SyncId,
        data_source_id: &NotionId,
        resume: Option<String>,
    ) -> Result<SourceRead, SourceError> {
        let resume = match resume {
            Some(resume) => Some(
                serde_json::from_str::<NotionResume>(&resume)
                    .map_err(|_| SourceError::ResumeRejected)?,
            ),
            None => None,
        };
        let deadline = tokio::time::Instant::now() + READ_BUDGET;
        let api = self.notion_api(user).await?;
        let data_source = api
            .data_source(data_source_id)
            .await
            .map_err(notion_error)?;
        if data_source.in_trash {
            return Err(SourceError::NotFound);
        }
        let columns = NotionColumns::new(sync_id, &data_source);
        let rows = notion_rows(&api, data_source_id, resume, deadline).await?;
        // People are unknown, and their cells stay, unless the directory
        // places them: read it only when a column names people.
        let people = if columns.needs_people() && !rows.rows.is_empty() {
            self.people(&api, user).await?
        } else {
            PeopleMap::new()
        };
        let resume = rows
            .resume
            .map(|resume| {
                serde_json::to_string(&resume).map_err(|error| SourceError::Internal(error.into()))
            })
            .transpose()?;
        Ok(SourceRead {
            wanted: columns.wanted().to_vec(),
            items: rows
                .rows
                .iter()
                .filter(|row| !row.in_trash)
                .map(|row| columns.item(row, &people))
                .collect(),
            clean: rows.clean,
            resume,
        })
    }

    /// Notion users matched to the user's team by email. Empty when Notion
    /// will not list users for the connection, or the listing takes longer
    /// than [`DIRECTORY_BUDGET`]: people are then unknown, not absent, and
    /// their cells are left as they are.
    async fn people(
        &self,
        api: &Notion::Api,
        user: &MacroUserIdStr<'static>,
    ) -> Result<PeopleMap, SourceError> {
        let notion_users = match tokio::time::timeout(DIRECTORY_BUDGET, all_users(api)).await {
            Ok(Ok(users)) => users,
            Ok(Err(NotionError::Forbidden)) => return Ok(PeopleMap::new()),
            Ok(Err(error)) => return Err(notion_error(error)),
            Err(_) => {
                tracing::warn!("Notion's user directory took too long; people stay as they are");
                return Ok(PeopleMap::new());
            }
        };
        let members = self
            .team
            .team_members(user)
            .await
            .map_err(SourceError::Internal)?;
        Ok(notion_users
            .into_iter()
            .map(|notion_user| {
                let email = notion_user.email.map(|email| email.to_lowercase());
                let macro_user = email.as_ref().and_then(|email| {
                    members
                        .iter()
                        .find(|member| member.email_str() == email.as_str())
                        .cloned()
                });
                (notion_user.id, Person { email, macro_user })
            })
            .collect())
    }

    /// Add the claimed sync's table to the database, then store the sync. A
    /// table an earlier attempt of the claim made is taken up, not made
    /// twice; a claim that ended meanwhile writes nothing.
    async fn create_table(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        creator: &MacroUserIdStr<'static>,
        sync: NewSync,
        name: String,
        wanted: Vec<WantedColumn>,
    ) -> Result<Finished, DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        let viewer = Viewer {
            user_id: creator.clone(),
            acting_bot: None,
        };
        let table = table_id(sync.id);
        let mut attempts = 0;
        let columns = loop {
            let database = self
                .tables
                .database(database_id)
                .await
                .map_err(database_error)?
                .ok_or(DatabaseSyncError::NotFound)?;
            if let Some(existing) = database.tables.iter().find(|existing| existing.id == table) {
                // Only the columns the table has: a field the source gained
                // since the table was made gets its column on the first run.
                let present: HashSet<_> = existing.columns.iter().map(|column| column.id).collect();
                break reconcile(table, &[], &[], &existing.columns, &wanted)
                    .columns
                    .into_iter()
                    .filter(|column| present.contains(&column.column))
                    .collect();
            }
            let taken = database
                .tables
                .iter()
                .map(|existing| existing.name.to_lowercase())
                .collect();
            let changes = reconcile(table, &[], &[], &[], &wanted);
            let ops = std::iter::once(DatabaseOp::Table {
                table,
                change: TableChange::Create {
                    name: unique_name(&name, &taken),
                },
            })
            .chain(changes.ops)
            .collect();
            match self
                .tables
                .apply_claimed(receipt.clone(), viewer.clone(), ops, sync.id)
                .await
            {
                Ok(_) => break changes.columns,
                // Another table took the name between the read and the write:
                // read again and pick another.
                Err(DatabaseError::InvalidOp(refusal))
                    if refusal.op == 0 && attempts < TABLE_NAME_ATTEMPTS =>
                {
                    attempts += 1;
                }
                // The claim was finished or stopped since it was read.
                Err(DatabaseError::SyncLeaseLost) => {
                    return self.ended_claim(database_id, &sync.source, creator).await;
                }
                Err(error) => return Err(database_error(error)),
            }
        };

        let source = sync.source.clone();
        // A table made here whose sync cannot be stored stays, and so does
        // the claim: the next create of the source takes both up.
        match self
            .repository
            .finish_claim(NewSyncRecord {
                id: sync.id,
                database_id,
                table_id: table,
                created_by: creator.clone(),
                source: sync.source,
                columns,
            })
            .await
            .map_err(DatabaseSyncError::Repository)?
        {
            FinishedClaim::Stored(stored) => Ok(Finished::Here(stored)),
            FinishedClaim::Live(live) => Ok(Finished::Elsewhere(live)),
            FinishedClaim::Ended => self.ended_claim(database_id, &source, creator).await,
            FinishedClaim::Busy => Err(DatabaseSyncError::SlotBusy),
            FinishedClaim::Interrupted => Err(DatabaseSyncError::CreateInterrupted),
        }
    }

    /// Answer a create whose claim ended before it stored the sync: with the
    /// source's live sync, which another create stored, else
    /// [`DatabaseSyncError::ClaimEnded`].
    async fn ended_claim(
        &self,
        database_id: DatabaseId,
        source: &SyncSource,
        creator: &MacroUserIdStr<'static>,
    ) -> Result<Finished, DatabaseSyncError> {
        self.source_sync(database_id, source, creator)
            .await?
            .map(Finished::Elsewhere)
            .ok_or(DatabaseSyncError::ClaimEnded)
    }

    /// Answer a create, and how.
    async fn create(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync: NewSync,
    ) -> Result<(DatabaseSync, CreateOutcome), DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        let Some(creator) = receipt.acting_user_id().cloned() else {
            return Err(DatabaseSyncError::Forbidden(
                "only a signed-in person can sync a table",
            ));
        };
        if let Some(existing) = self.retried(&sync, &creator, database_id).await? {
            return Ok((existing, CreateOutcome::Retried));
        }
        // A database keeps one live sync per source (for Granola, per
        // creator): a create for a source it already mirrors, under any id,
        // answers that sync.
        if let Some(existing) = self
            .source_sync(database_id, &sync.source, &creator)
            .await?
        {
            return Ok((existing, CreateOutcome::Deduplicated));
        }

        // The claim is stored before any table is made, and whichever create
        // of the source comes next finishes it, under its id and so its
        // table: a create that stops after making its table leaves the table
        // for the next one, never a second table beside it. No step holds a
        // connection past its own short transaction, and none waits long for
        // another create's.
        let claimed = match self
            .repository
            .claim_source(database_id, &sync.source, &creator, sync.id)
            .await
            .map_err(DatabaseSyncError::Repository)?
        {
            SourceClaim::Live(existing) => return Ok((existing, CreateOutcome::Deduplicated)),
            SourceClaim::IdTaken => return Err(DatabaseSyncError::IdTaken),
            SourceClaim::Busy => return Err(DatabaseSyncError::SlotBusy),
            SourceClaim::Gone => return Err(DatabaseSyncError::NotFound),
            SourceClaim::Interrupted => return Err(DatabaseSyncError::CreateInterrupted),
            SourceClaim::Pending(claimed) => claimed,
        };
        let (name, wanted) = self.source_columns(&creator, claimed, &sync.source).await?;
        let claimed_sync = NewSync {
            id: claimed,
            source: sync.source,
        };
        Ok(
            match self
                .create_table(receipt, &creator, claimed_sync, name, wanted)
                .await?
            {
                Finished::Here(made) if claimed == sync.id => (made, CreateOutcome::Created),
                Finished::Here(made) => (made, CreateOutcome::CompletedOther),
                Finished::Elsewhere(live) => (live, CreateOutcome::Deduplicated),
            },
        )
    }
}

impl<Repository, Tables, Access, Granola, Notion, Team> DatabaseSyncsService
    for DatabaseSyncsServiceImpl<Repository, Tables, Access, Granola, Notion, Team>
where
    Repository: DatabaseSyncsRepo,
    Tables: SyncTables,
    Access: CreatorAccess,
    Granola: GranolaMeetings,
    Notion: NotionConnections,
    Team: TeamDirectory,
{
    #[tracing::instrument(
        skip(self, receipt),
        fields(
            sync_id = %sync.id,
            source = sync.source.kind().as_ref(),
            resolved_sync_id = tracing::field::Empty,
            outcome = tracing::field::Empty,
        ),
        err
    )]
    async fn create_sync(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync: NewSync,
    ) -> Result<DatabaseSync, DatabaseSyncError> {
        let (answered, outcome) = self.create(receipt, sync).await?;
        let span = tracing::Span::current();
        span.record("resolved_sync_id", tracing::field::display(answered.id));
        span.record("outcome", outcome.as_ref());
        Ok(answered)
    }

    #[tracing::instrument(skip(self, receipt), err)]
    async fn list_syncs(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> Result<Vec<DatabaseSync>, DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        self.repository
            .database_syncs(database_id)
            .await
            .map_err(DatabaseSyncError::Repository)
    }

    #[tracing::instrument(skip(self, receipt), err)]
    async fn sync_now(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync_id: SyncId,
    ) -> Result<(), DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        let marked = self
            .repository
            .mark_due(database_id, sync_id)
            .await
            .map_err(DatabaseSyncError::Repository)?;
        if marked {
            Ok(())
        } else {
            Err(DatabaseSyncError::NotFound)
        }
    }

    #[tracing::instrument(skip(self, receipt), err)]
    async fn delete_sync(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync_id: SyncId,
    ) -> Result<(), DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        let deleted = self
            .repository
            .delete_sync(database_id, sync_id)
            .await
            .map_err(DatabaseSyncError::Repository)?;
        if deleted {
            Ok(())
        } else {
            Err(DatabaseSyncError::NotFound)
        }
    }

    #[tracing::instrument(skip_all, fields(data_sources, discovery_capped), err)]
    async fn sources(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<AvailableSources, DatabaseSyncError> {
        let granola = GranolaAvailability {
            connected: self
                .granola
                .connected(user)
                .await
                .map_err(DatabaseSyncError::Repository)?,
        };
        let notion = match self.notion.for_user(user).await.map_err(notion_error)? {
            None => NotionAvailability {
                connected: false,
                data_sources: Vec::new(),
            },
            Some(api) => NotionAvailability {
                connected: true,
                data_sources: notion_data_sources(&api).await?,
            },
        };
        tracing::Span::current().record("data_sources", notion.data_sources.len());
        Ok(AvailableSources { granola, notion })
    }

    #[tracing::instrument(skip(self, user), err)]
    async fn source_changed(
        &self,
        user: &MacroUserIdStr<'static>,
        kind: SourceKind,
    ) -> Result<(), DatabaseSyncError> {
        self.repository
            .mark_source_due(user, kind)
            .await
            .map_err(DatabaseSyncError::Repository)
    }

    async fn run_due(&self) -> Result<bool, DatabaseSyncError> {
        let Some(claimed) = self
            .repository
            .claim_due(LEASE)
            .await
            .map_err(DatabaseSyncError::Repository)?
        else {
            return Ok(false);
        };
        self.run_claimed(claimed).await?;
        Ok(true)
    }
}

/// The data sources the connection can read, most recently edited first,
/// as far as [`DISCOVERY_PAGES`] pages of search reach.
async fn notion_data_sources<Api: NotionApi>(
    api: &Api,
) -> Result<Vec<NotionDataSourceSummary>, SourceError> {
    let mut summaries = Vec::new();
    let mut cursor: Option<String> = None;
    let mut seen_cursors: HashSet<String> = HashSet::new();
    for _ in 0..DISCOVERY_PAGES {
        let page = api
            .search(SearchObject::DataSource, cursor.take())
            .await
            .map_err(notion_error)?;
        for hit in page.results {
            let SearchHit::DataSource(source) = hit else {
                continue;
            };
            if source.in_trash {
                continue;
            }
            let mut title = capped_name(&source.title);
            if title.is_empty() {
                title = UNTITLED.to_string();
            }
            summaries.push(NotionDataSourceSummary {
                id: source.id,
                title,
            });
        }
        match page.next_cursor {
            Some(next) if !seen_cursors.insert(next.clone()) => {
                return Err(SourceError::Unavailable(rootcause::report!(
                    "Notion repeated a search cursor"
                )));
            }
            Some(next) => cursor = Some(next),
            None => return Ok(summaries),
        }
    }
    tracing::Span::current().record("discovery_capped", true);
    Ok(summaries)
}

/// A data source's rows, from `resume`, until `deadline`. The deadline cuts
/// every request short, so a read stops on time and says where the next
/// resumes, down to the rows of the page it stopped in. A row's cut-off
/// references get [`ROW_BUDGET`]; a row that outlasts it is given up as
/// unread for this scan (its cells stay, and the scan deletes nothing), as
/// is a row whose references keep failing. The first row of a run gets its
/// full row budget even past the deadline, so every run moves forward. A
/// failed query page, or a rate limit, after rows were read keeps them: the
/// read stops there, as at the deadline. It is clean when every
/// row it was given could be read.
async fn notion_rows<Api: NotionApi>(
    api: &Api,
    data_source: &NotionId,
    resume: Option<NotionResume>,
    deadline: tokio::time::Instant,
) -> Result<NotionRows, SourceError> {
    let resumed = resume.is_some();
    let mut position = resume.unwrap_or_default();
    let mut clean = true;
    let mut seen_cursors: HashSet<String> = position.page.iter().cloned().collect();
    // A query that restarts past Notion's result cap repeats the rows
    // created in the same instant as the last one it returned: keep each
    // once, at its newest edit.
    let mut rows: Vec<NotionPage> = Vec::new();
    let mut row_index: HashMap<NotionId, usize> = HashMap::new();
    let mut progressed = false;
    let mut first_request = true;
    loop {
        macro_rules! stop {
            () => {
                return Ok(NotionRows {
                    rows,
                    clean,
                    resume: Some(position),
                })
            };
        }
        // A transient failure keeps what was read; before any row, it fails
        // the run, which retries on its schedule.
        macro_rules! transient {
            ($error:expr) => {{
                let error = $error;
                if progressed && transient(&error) {
                    tracing::warn!(
                        error_class = <&'static str>::from(error.class()),
                        "a Notion read stopped early on a transient failure"
                    );
                    stop!();
                }
                return Err(notion_error(error));
            }};
        }
        let Ok(page) =
            tokio::time::timeout_at(deadline, api.query_rows(data_source, position.page.clone()))
                .await
        else {
            if progressed {
                stop!();
            }
            return Err(SourceError::Unavailable(rootcause::report!(
                "a Notion query outlasted the read's budget"
            )));
        };
        let page = match page {
            Ok(page) => page,
            // A resumed read whose starting point Notion no longer takes
            // starts over.
            Err(NotionError::Upstream { status: 400, .. }) if resumed && first_request => {
                return Err(SourceError::ResumeRejected);
            }
            Err(error) => transient!(error),
        };
        first_request = false;
        if page.unread > 0 {
            clean = false;
        }
        for mut row in page.rows {
            if position.done.contains(&row.id) {
                continue;
            }
            let row_deadline = tokio::time::Instant::now() + ROW_BUDGET;
            // The first row of a run may run past the read's deadline, up
            // to its own.
            let until = if progressed {
                row_deadline.min(deadline)
            } else {
                row_deadline
            };
            let mut readable = true;
            'references: for cut in page.cut.iter().filter(|cut| cut.page == row.id) {
                let mut references = Vec::new();
                let mut cursor = None;
                let mut seen = HashSet::new();
                loop {
                    let listed = tokio::time::timeout_at(
                        until,
                        api.page_references(&row.id, &cut.property_id, cut.kind, cursor.take()),
                    )
                    .await;
                    let listed = match listed {
                        Ok(Ok(listed)) => listed,
                        // The row is gone, or its listing is unreadable: the
                        // row is unread, the rows beside it are not.
                        Ok(Err(NotionError::NotFound | NotionError::Decode(_))) => {
                            readable = false;
                            break 'references;
                        }
                        // Notion asks to slow down: the read stops here (or,
                        // before any row, fails) and resumes at this row.
                        Ok(Err(error @ NotionError::RateLimited { .. })) => transient!(error),
                        // This row's listing keeps failing: the row is
                        // unread for this scan, the rows after it are not
                        // held back.
                        Ok(Err(error)) if transient(&error) => {
                            tracing::warn!(
                                page = %row.id,
                                error_class = <&'static str>::from(error.class()),
                                "a Notion row's references could not be read; it stays as it is"
                            );
                            readable = false;
                            break 'references;
                        }
                        Ok(Err(error)) => return Err(notion_error(error)),
                        // The row outlasted its own budget: given up for
                        // this scan.
                        Err(_) if tokio::time::Instant::now() >= row_deadline => {
                            tracing::warn!(
                                page = %row.id,
                                "a Notion row's references outlasted its budget; it stays as it is"
                            );
                            readable = false;
                            break 'references;
                        }
                        // The read's budget ran out: the row is read next run.
                        Err(_) => stop!(),
                    };
                    references.extend(listed.results);
                    match listed.next_cursor {
                        Some(next) if seen.insert(next.clone()) => cursor = Some(next),
                        Some(_) => {
                            readable = false;
                            break 'references;
                        }
                        None => break,
                    }
                }
                let value = match cut.kind {
                    ReferenceKind::People => NotionValue::People(references),
                    ReferenceKind::Relation => NotionValue::Relation(references),
                };
                row.properties.insert(cut.property.clone(), value);
            }
            position.done.push(row.id.clone());
            progressed = true;
            if !readable {
                clean = false;
                continue;
            }
            match row_index.get(&row.id) {
                Some(&at) => {
                    if rows[at].last_edited < row.last_edited {
                        rows[at] = row;
                    }
                }
                None => {
                    row_index.insert(row.id.clone(), rows.len());
                    rows.push(row);
                }
            }
        }
        match page.next {
            RowsNext::End => {
                return Ok(NotionRows {
                    rows,
                    clean,
                    resume: None,
                });
            }
            RowsNext::Truncated => {
                return Ok(NotionRows {
                    rows,
                    clean: false,
                    resume: None,
                });
            }
            RowsNext::More { cursor: next } => {
                if !seen_cursors.insert(next.clone()) {
                    return Err(SourceError::Unavailable(rootcause::report!(
                        "Notion repeated a query cursor"
                    )));
                }
                position = NotionResume {
                    page: Some(next),
                    done: Vec::new(),
                };
                if tokio::time::Instant::now() >= deadline {
                    stop!();
                }
            }
        }
    }
}

/// Whether a Notion failure may pass with time: one the next run retries.
fn transient(error: &NotionError) -> bool {
    matches!(
        error,
        NotionError::RateLimited { .. }
            | NotionError::Upstream { .. }
            | NotionError::Transport { .. }
    )
}
