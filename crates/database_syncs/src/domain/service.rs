//! The syncs service: every decision beyond the receipt its caller minted,
//! over its ports. Runs live in `run`.

mod run;
#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::time::Duration;

use databases::domain::models::{DatabaseError, Viewer};
use databases::domain::ports::CreatorAccess;
use entity_access::domain::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, RequiredPermission,
};
use import_notion::domain::inventory::all_users;
use import_notion::domain::macro_cells::{PeopleMap, Person, capped_name};
use import_notion::domain::model::{NotionId, NotionPage, RowsNext, SearchHit, SearchObject};
use import_notion::domain::ports::{NotionApi, NotionConnections, NotionError};
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{DatabaseId, DatabaseOp, TableChange};

use crate::domain::columns::{WantedColumn, reconcile, unique_name};
use crate::domain::models::{
    AvailableSources, DatabaseSync, DatabaseSyncError, GranolaAvailability, NewSync, NewSyncRecord,
    NotionAvailability, NotionDataSourceSummary, SourceKind, SyncField, SyncId, SyncSource,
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

/// What a run read of its source.
struct SourceRead {
    wanted: Vec<WantedColumn>,
    items: Vec<SourceItem>,
    /// Whether every row was read in this run; only then may rows be
    /// deleted.
    complete: bool,
    /// Where the next run resumes reading, when this one stopped early.
    resume: Option<String>,
    /// Fields this read could not tell, whose cells stay as they are.
    unknown_fields: Vec<SyncField>,
}

/// A data source's rows as far as one run read them.
struct NotionRows {
    rows: Vec<NotionPage>,
    complete: bool,
    resume: Option<String>,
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

use self::run::database_error_class;

fn database_error(error: DatabaseError) -> DatabaseSyncError {
    match error {
        DatabaseError::NotFound => DatabaseSyncError::NotFound,
        other => DatabaseSyncError::Database(other),
    }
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
    /// The sync a retried create already made: one with the same id, source
    /// and creator (and database, when one is named). Another sync under the
    /// id refuses the create.
    async fn retried(
        &self,
        sync: &NewSync,
        creator: &MacroUserIdStr<'static>,
        database_id: Option<DatabaseId>,
    ) -> Result<Option<DatabaseSync>, DatabaseSyncError> {
        let Some(existing) = self
            .repository
            .sync(sync.id)
            .await
            .map_err(DatabaseSyncError::Repository)?
        else {
            return Ok(None);
        };

        let same_database = database_id.is_none_or(|id| id == existing.database_id);
        if existing.source == sync.source && &existing.created_by == creator && same_database {
            Ok(Some(existing))
        } else {
            Err(DatabaseSyncError::IdTaken)
        }
    }

    /// Remove a database this attempt made and no sync uses.
    async fn remove_database(&self, database_id: DatabaseId) {
        if let Err(error) = self.tables.delete_database(database_id).await {
            tracing::warn!(
                error_class = database_error_class(&error),
                database_id = %database_id,
                "the unused database of a synced create stayed"
            );
        }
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
                    complete: true,
                    resume: None,
                    unknown_fields: Vec::new(),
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
        let api = self.notion_api(user).await?;
        let data_source = api
            .data_source(data_source_id)
            .await
            .map_err(notion_error)?;
        if data_source.in_trash {
            return Err(SourceError::NotFound);
        }
        let columns = NotionColumns::new(sync_id, &data_source);
        let rows = notion_rows(&api, data_source_id, resume).await?;
        let (people, unknown_fields) = match self.people(&api, user).await? {
            Some(people) => (people, Vec::new()),
            None => (PeopleMap::new(), columns.people_fields().to_vec()),
        };
        Ok(SourceRead {
            wanted: columns.wanted().to_vec(),
            items: rows
                .rows
                .iter()
                .filter(|row| !row.in_trash)
                .map(|row| columns.item(row, &people))
                .collect(),
            complete: rows.complete,
            resume: rows.resume,
            unknown_fields,
        })
    }

    /// Notion users matched to the user's team by email, or `None` when
    /// Notion will not list users for the connection: people are then
    /// unknown, not absent, and their cells are left as they are.
    async fn people(
        &self,
        api: &Notion::Api,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<PeopleMap>, SourceError> {
        let notion_users = match all_users(api).await {
            Ok(users) => users,
            Err(NotionError::Forbidden) => return Ok(None),
            Err(error) => return Err(notion_error(error)),
        };
        let members = self
            .team
            .team_members(user)
            .await
            .map_err(SourceError::Internal)?;
        Ok(Some(
            notion_users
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
                .collect(),
        ))
    }

    /// Add the synced table to the database, then store the sync. A table an
    /// earlier attempt of this create made is taken up, not made twice; a
    /// table this attempt made whose sync cannot be stored is removed again.
    #[expect(
        clippy::too_many_arguments,
        reason = "a synced table needs its database, creator, source, name, columns and the ops riding along"
    )]
    async fn create_table(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        creator: &MacroUserIdStr<'static>,
        database_id: DatabaseId,
        sync: NewSync,
        name: String,
        wanted: Vec<WantedColumn>,
        extra_ops: Vec<DatabaseOp>,
    ) -> Result<DatabaseSync, DatabaseSyncError> {
        let viewer = Viewer {
            user_id: creator.clone(),
            acting_bot: None,
        };
        let database = self
            .tables
            .database(database_id)
            .await
            .map_err(database_error)?
            .ok_or(DatabaseSyncError::NotFound)?;
        let table = table_id(sync.id);

        let made_here = !database.tables.iter().any(|existing| existing.id == table);
        let columns = match database.tables.iter().find(|existing| existing.id == table) {
            Some(existing) => reconcile(table, &[], &[], &existing.columns, &wanted).columns,
            None => {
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
                .chain(extra_ops)
                .collect();
                self.tables
                    .apply(receipt.clone(), viewer.clone(), ops)
                    .await
                    .map_err(database_error)?;
                changes.columns
            }
        };

        let sync_id = sync.id;
        let source = sync.source.clone();
        let stored = self
            .repository
            .insert_sync(NewSyncRecord {
                id: sync.id,
                database_id,
                table_id: table,
                created_by: creator.clone(),
                source: sync.source,
                columns,
            })
            .await;
        if let Err(error) = stored {
            if !made_here {
                return Err(DatabaseSyncError::Repository(error));
            }
            let _ = self
                .tables
                .apply(
                    receipt,
                    viewer,
                    vec![DatabaseOp::Table {
                        table,
                        change: TableChange::Delete,
                    }],
                )
                .await
                .inspect_err(|undo| {
                    tracing::warn!(error_class = database_error_class(undo), sync_id = %sync_id, "the synced table of a failed create stayed");
                });
            return Err(DatabaseSyncError::Repository(error));
        }

        // The store keeps the first sync under the id: a parallel attempt's
        // may have won, so answer only one made for this database, source and
        // creator.
        let stored = self
            .repository
            .sync(sync_id)
            .await
            .map_err(DatabaseSyncError::Repository)?
            .ok_or_else(|| {
                DatabaseSyncError::Repository(rootcause::report!("a stored sync was not found"))
            })?;
        if stored.database_id != database_id
            || stored.source != source
            || &stored.created_by != creator
        {
            return Err(DatabaseSyncError::IdTaken);
        }
        Ok(stored)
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
    #[tracing::instrument(skip(self, receipt), fields(sync_id = %sync.id, source = sync.source.kind().as_ref()), err)]
    async fn create_sync(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        sync: NewSync,
    ) -> Result<DatabaseSync, DatabaseSyncError> {
        let database_id = receipt_database_id(&receipt)?;
        let Some(creator) = receipt.acting_user_id().cloned() else {
            return Err(DatabaseSyncError::Forbidden(
                "only a signed-in person can sync a table",
            ));
        };
        if let Some(existing) = self.retried(&sync, &creator, Some(database_id)).await? {
            return Ok(existing);
        }

        let (name, wanted) = self.source_columns(&creator, sync.id, &sync.source).await?;
        self.create_table(
            receipt,
            &creator,
            database_id,
            sync,
            name,
            wanted,
            Vec::new(),
        )
        .await
    }

    #[tracing::instrument(skip(self, user), fields(sync_id = %sync.id, source = sync.source.kind().as_ref()), err)]
    async fn create_synced_database(
        &self,
        user: &MacroUserIdStr<'static>,
        sync: NewSync,
    ) -> Result<DatabaseSync, DatabaseSyncError> {
        if let Some(existing) = self.retried(&sync, user, None).await? {
            return Ok(existing);
        }

        // Claim the create before making a database, so a retry, or an
        // attempt running alongside, finishes the database the first one
        // made instead of making another.
        let claim = self
            .repository
            .claim_create(sync.id, user, &sync.source)
            .await
            .map_err(DatabaseSyncError::Repository)?;
        if &claim.created_by != user || claim.source != sync.source {
            return Err(DatabaseSyncError::IdTaken);
        }

        let sync_id = sync.id;
        let (name, wanted) = self.source_columns(user, sync_id, &sync.source).await?;
        let (database_id, starter_table) = match claim.database {
            Some(made) => made,
            None => {
                let made = self
                    .tables
                    .create_database(user, name.clone())
                    .await
                    .map_err(database_error)?;
                let kept = self
                    .repository
                    .claim_database(sync_id, made.0, made.1)
                    .await;
                match kept {
                    Ok(Some(kept)) if kept == made => made,
                    // Another attempt gave the claim its database first: this
                    // attempt's is unused, and only this attempt knows it.
                    Ok(Some(kept)) => {
                        self.remove_database(made.0).await;
                        kept
                    }
                    Ok(None) => {
                        self.remove_database(made.0).await;
                        return Err(DatabaseSyncError::Repository(rootcause::report!(
                            "the create claim disappeared"
                        )));
                    }
                    Err(error) => {
                        self.remove_database(made.0).await;
                        return Err(DatabaseSyncError::Repository(error));
                    }
                }
            }
        };

        let receipt = self
            .access
            .edit_receipt(user, database_id)
            .await
            .map_err(DatabaseSyncError::Repository)?
            .ok_or(DatabaseSyncError::Forbidden(
                "the new database is not editable by its owner",
            ))?;
        // The synced table takes the starter table's place, unless an
        // earlier attempt already removed it.
        let starter_present = self
            .tables
            .database(database_id)
            .await
            .map_err(database_error)?
            .ok_or(DatabaseSyncError::NotFound)?
            .tables
            .iter()
            .any(|table| table.id == starter_table);
        let remove_starter = starter_present.then_some(DatabaseOp::Table {
            table: starter_table,
            change: TableChange::Delete,
        });
        let created = self
            .create_table(
                receipt,
                user,
                database_id,
                sync,
                name,
                wanted,
                remove_starter.into_iter().collect(),
            )
            .await?;
        // The sync is stored; a leftover claim only costs a row.
        if let Err(error) = self.repository.drop_claim(sync_id).await {
            tracing::warn!(error = ?error, sync_id = %sync_id, "a finished create kept its claim");
        }
        Ok(created)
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

/// A data source's rows, from `resume`, for at most [`READ_BUDGET`]. The
/// read is complete only when it started at the first row, reached the
/// last, and read every row it was given; a read that stops early says
/// where the next run resumes.
async fn notion_rows<Api: NotionApi>(
    api: &Api,
    data_source: &NotionId,
    resume: Option<String>,
) -> Result<NotionRows, SourceError> {
    let deadline = tokio::time::Instant::now() + READ_BUDGET;
    let mut complete = resume.is_none();
    let mut cursor = resume;
    let mut seen_rows: HashSet<NotionId> = HashSet::new();
    let mut seen_cursors: HashSet<String> = HashSet::new();
    let mut rows = Vec::new();
    loop {
        let page = api
            .query_data_source(data_source, cursor.take())
            .await
            .map_err(notion_error)?;
        if page.unread > 0 {
            complete = false;
        }
        // A query that restarts past Notion's result cap repeats the rows
        // created in the same instant as the last one it returned.
        rows.extend(
            page.rows
                .into_iter()
                .filter(|row| seen_rows.insert(row.id.clone())),
        );
        match page.next {
            RowsNext::End => {
                return Ok(NotionRows {
                    rows,
                    complete,
                    resume: None,
                });
            }
            RowsNext::Truncated => {
                return Ok(NotionRows {
                    rows,
                    complete: false,
                    resume: None,
                });
            }
            RowsNext::More { cursor: next } => {
                if !seen_cursors.insert(next.clone()) {
                    return Err(SourceError::Unavailable(rootcause::report!(
                        "Notion repeated a query cursor"
                    )));
                }
                if tokio::time::Instant::now() >= deadline {
                    return Ok(NotionRows {
                        rows,
                        complete: false,
                        resume: Some(next),
                    });
                }
                cursor = Some(next);
            }
        }
    }
}
