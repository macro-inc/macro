//! The syncs service: every decision beyond the receipt its caller minted,
//! over its ports. Runs live in `run`.

mod run;
#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use tracing::Instrument;

use databases::domain::models::{DatabaseError, Viewer};
use databases::domain::ports::CreatorAccess;
use entity_access::domain::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, RequiredPermission,
};
use import_notion::domain::inventory::all_users;
use import_notion::domain::macro_cells::{PeopleMap, Person, capped_name, derived_id};
use import_notion::domain::model::{
    CutReferences, NotionId, NotionPage, NotionValue, ReferenceKind, RowsNext, SearchHit,
    SearchObject,
};
use import_notion::domain::ports::{NotionApi, NotionConnections, NotionError};
use macro_user_id::user_id::MacroUserIdStr;
use models_databases::{DatabaseId, DatabaseOp, TableChange};

use crate::domain::columns::{WantedColumn, reconcile, unique_name};
use crate::domain::models::{
    AvailableSources, DatabaseSync, DatabaseSyncError, GranolaAvailability, NewSync, NewSyncRecord,
    NotionAvailability, NotionDataSourceSummary, SourceKind, SyncId, SyncSource,
};
use crate::domain::ports::{
    CreateClaim, DatabaseSyncsRepo, DatabaseSyncsService, GranolaMeetings, SyncTables,
    TeamDirectory,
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

/// Requests a run spends reading one Notion row's cut-off people and
/// related pages before it gives the row up as unread: a bound on how far
/// one row can carry a read past its budget.
const ROW_REFERENCE_REQUESTS: usize = 300;

/// How long the worker waits before finishing an abandoned synced create
/// again.
const ABANDONED_CREATE_RETRY: Duration = Duration::from_secs(10 * 60);

/// How long the worker keeps trying to finish an abandoned synced create.
const ABANDONED_CREATE_GIVE_UP: Duration = Duration::from_secs(24 * 60 * 60);

/// The database a synced create makes, derived from its sync's id so every
/// attempt names the same one.
fn synced_database_id(sync_id: SyncId) -> DatabaseId {
    DatabaseId::from_uuid(derived_id(sync_id, "database"))
}

/// A content-free name for a sync use case's failure.
fn sync_error_class(error: &DatabaseSyncError) -> &'static str {
    match error {
        DatabaseSyncError::NotFound => "not_found",
        DatabaseSyncError::Forbidden(_) => "forbidden",
        DatabaseSyncError::IdTaken => "id_taken",
        DatabaseSyncError::SourceDisconnected => "source_disconnected",
        DatabaseSyncError::SourceNotFound => "source_not_found",
        DatabaseSyncError::SourceUnavailable(_) => "source_unavailable",
        DatabaseSyncError::RateLimited { .. } => "rate_limited",
        DatabaseSyncError::Database(error) => database_error_class(error),
        DatabaseSyncError::Repository(_) => "repository",
    }
}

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

    /// Finish a create its request left: make or find its database and
    /// table and store its sync, as a retry would. A create that cannot
    /// finish for good (its source is gone or disconnected, its id taken),
    /// or that is still unfinished after [`ABANDONED_CREATE_GIVE_UP`], is
    /// dropped; a database it made stays with its owner, who sees it like
    /// any other.
    async fn finish_abandoned_create(&self, sync_id: SyncId, claim: CreateClaim) {
        let span = tracing::info_span!(
            "database_sync.finish_abandoned_create",
            sync_id = %sync_id,
            source = claim.source.kind().as_ref(),
            outcome = tracing::field::Empty,
        );
        let finished = self
            .create_synced_database(
                &claim.created_by,
                NewSync {
                    id: sync_id,
                    source: claim.source.clone(),
                },
            )
            .instrument(span.clone())
            .await;
        let error = match finished {
            Ok(_) => {
                span.record("outcome", "finished");
                return;
            }
            Err(error) => error,
        };
        let give_up = match &error {
            DatabaseSyncError::SourceDisconnected
            | DatabaseSyncError::SourceNotFound
            | DatabaseSyncError::IdTaken
            | DatabaseSyncError::Forbidden(_) => true,
            _ => {
                chrono::Utc::now() - claim.created_at
                    > chrono::Duration::from_std(ABANDONED_CREATE_GIVE_UP)
                        .unwrap_or(chrono::Duration::MAX)
            }
        };
        span.in_scope(|| {
            tracing::warn!(
                error_class = sync_error_class(&error),
                give_up,
                "an abandoned synced create did not finish"
            );
        });
        if !give_up {
            span.record("outcome", "retry_later");
            return;
        }
        span.record("outcome", "dropped");
        if let Err(error) = self
            .repository
            .drop_claim(sync_id)
            .instrument(span.clone())
            .await
        {
            span.in_scope(|| {
                tracing::warn!(error = ?error, "an abandoned synced create kept its claim");
            });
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

        // Claim the create before making anything, freezing who makes it and
        // from what. The database's id derives from the sync's, so a retry,
        // a parallel attempt, or the worker finishing an abandoned create
        // makes or finds that one database; none is made twice or removed.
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
        let database_id = synced_database_id(sync_id);
        let starter_table = self
            .tables
            .create_database(user, database_id, name.clone())
            .await
            .map_err(|error| match error {
                // The id names a database the user does not own, or one they
                // trashed.
                DatabaseError::Unauthorized => DatabaseSyncError::IdTaken,
                other => database_error(other),
            })?;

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
        if let Some((sync_id, claim)) = self
            .repository
            .abandoned_create(ABANDONED_CREATE_RETRY)
            .await
            .map_err(DatabaseSyncError::Repository)?
        {
            self.finish_abandoned_create(sync_id, claim).await;
            return Ok(true);
        }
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

/// A data source's rows, from `resume`, until `deadline`. Every request,
/// for a page of rows or of one row's cut-off references, checks the
/// deadline first, so a read stops at most one row past it (a row's
/// references are bounded by [`ROW_REFERENCE_REQUESTS`]); once a row is
/// read, a read never stops without progress. A read that stops says where
/// the next resumes, down to the rows of the page it stopped in. It is clean
/// when every row it was given could be read.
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
    let out_of_time = |progressed: bool| progressed && tokio::time::Instant::now() >= deadline;
    let mut first_request = true;
    loop {
        if out_of_time(progressed) {
            return Ok(NotionRows {
                rows,
                clean,
                resume: Some(position),
            });
        }
        let page = match api.query_rows(data_source, position.page.clone()).await {
            Ok(page) => page,
            // A resumed read whose starting point Notion no longer takes
            // starts over.
            Err(NotionError::Upstream { status: 400, .. }) if resumed && first_request => {
                return Err(SourceError::ResumeRejected);
            }
            Err(error) => return Err(notion_error(error)),
        };
        first_request = false;
        if page.unread > 0 {
            clean = false;
        }
        for mut row in page.rows {
            if position.done.contains(&row.id) {
                continue;
            }
            let cut: Vec<&CutReferences> =
                page.cut.iter().filter(|cut| cut.page == row.id).collect();
            let mut requests = 0;
            let mut readable = true;
            'references: for cut in cut {
                let mut references = Vec::new();
                let mut cursor = None;
                let mut seen = HashSet::new();
                loop {
                    if out_of_time(progressed) {
                        return Ok(NotionRows {
                            rows,
                            clean,
                            resume: Some(position),
                        });
                    }
                    requests += 1;
                    if requests > ROW_REFERENCE_REQUESTS {
                        readable = false;
                        break 'references;
                    }
                    let listed = match api
                        .page_references(&row.id, &cut.property_id, cut.kind, cursor.take())
                        .await
                    {
                        Ok(listed) => listed,
                        // The row is gone, or its listing is unreadable: the
                        // row is unread, the rows beside it are not.
                        Err(NotionError::NotFound | NotionError::Decode(_)) => {
                            readable = false;
                            break 'references;
                        }
                        Err(error) => return Err(notion_error(error)),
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
            }
        }
    }
}
