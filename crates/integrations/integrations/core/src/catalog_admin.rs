//! The one write path to the catalog tables: checks a change against the
//! sources' own catalogs and the catalog's rules, then writes it with its
//! history ([`CatalogWriter`]). Operators reach it through internal routes
//! (`docs/runbooks/connector-catalog.md`); hand-edited SQL is a bug.
//!
//! The catalog is one table for every user. A change is refused when:
//! - a row names a source this process does not register, or a row that
//!   will serve names an app its source does not list;
//! - the serving row the change gives an integration doesn't provide every
//!   endpoint the serving row it had provided (what importers and agents
//!   depend on): the check that would have refused moving Notion's and
//!   Linear's imports off their API;
//! - a row is part of an integration that is itself part of another, or a
//!   row part of another serves while its parent's row on that source does
//!   not (its connections are made through the parent's);
//! - the tables it leaves break the catalog's rules (two serving rows of one
//!   integration, two integrations on one source app, a `part_of` with no
//!   row on its source);
//! - it names a product (an integration `part_of` another): only the
//!   integration a user connects has a name of its own.
//!
//! Writes are serialized on one lock, and a checked change is written only
//! if the tables still equal the ones it was checked against (else
//! [`CatalogAdminError::Changed`]): two concurrent changes never both pass
//! their checks against tables the other one changes.

use crate::models::ConnectorId;
use crate::ports::{CatalogChange, CatalogChanged, CatalogStore, CatalogWriter};
use crate::serving::{
    CatalogInvalid, CatalogTable, EndpointName, Icon, IntegrationApp, IntegrationRow,
    ServingStatus, SourceApp, SourceAppId,
};
use crate::source::{SourceId, SourceSet};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// The most rows one change puts: it holds a lock on each until it commits.
const MAX_ROWS_PER_CHANGE: usize = 200;

/// Why a catalog change was refused or failed.
#[derive(Debug, thiserror::Error)]
pub enum CatalogAdminError {
    /// No source of this id is registered here, so its rows can't be
    /// checked.
    #[error("`{0}` is not a source this process registers")]
    UnknownSource(String),
    /// The source does not list the app a serving row names.
    #[error("{on} does not list `{source_app}`")]
    NotListed {
        /// The source.
        on: SourceId,
        /// The app it does not list.
        source_app: SourceAppId,
    },
    /// A row that will serve lacks endpoints the integration's serving row
    /// provided.
    #[error("{integration} on {on} would not provide {missing:?}, which it has on {previous}")]
    MissingEndpoints {
        /// The integration.
        integration: ConnectorId,
        /// The row's source.
        on: SourceId,
        /// The serving row's source before the change.
        previous: SourceId,
        /// What it would no longer provide.
        missing: BTreeSet<EndpointName>,
    },
    /// A row is part of an integration that is itself part of another.
    #[error("{integration} on {on} is part of {part_of}, which is part of another integration")]
    NestedPartOf {
        /// The integration.
        integration: ConnectorId,
        /// The source.
        on: SourceId,
        /// The integration it names.
        part_of: ConnectorId,
    },
    /// A row part of another would serve while its parent's row on that
    /// source does not.
    #[error(
        "{integration} on {on} would serve, but {part_of}, which it is part of, does not serve there"
    )]
    PartOfNotServing {
        /// The integration.
        integration: ConnectorId,
        /// The source.
        on: SourceId,
        /// The integration it names.
        part_of: ConnectorId,
    },
    /// The tables the change leaves break the catalog's rules.
    #[error(transparent)]
    Invalid(#[from] CatalogInvalid),
    /// The change names a product: an integration reached through another's
    /// connection has no name of its own.
    #[error("{integration} is part of {part_of}: name {part_of} instead")]
    AppIsPartOf {
        /// The integration named.
        integration: ConnectorId,
        /// The integration it is part of.
        part_of: ConnectorId,
    },
    /// Another change was written between this one's checks and its write;
    /// nothing was written. Sending it again checks it against the new
    /// tables.
    #[error("the catalog changed while this change was checked: send it again")]
    Changed,
    /// No serving row to move the integration from, or nothing to change.
    #[error("{0}")]
    BadRequest(&'static str),
    /// The tables, a source's catalog, or the write failed.
    #[error("the catalog could not be read or written")]
    Internal(rootcause::Report),
}

/// Where to move an integration: its new serving row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveTarget {
    /// The new source.
    pub source: SourceId,
    /// The source's id for the app.
    pub source_app: SourceAppId,
    /// The integration on the new source whose connection it is reached
    /// through, if it is part of one there.
    pub part_of: Option<ConnectorId>,
    /// Macro endpoint name → the source's name, where they differ.
    pub endpoints: BTreeMap<EndpointName, String>,
    /// What users of the old row are told (the nudge); none when `None`.
    pub user_copy: Option<String>,
}

/// What users are to call an integration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppNames {
    /// Its name.
    pub name: String,
    /// One line on what connecting it reaches; none when absent or blank.
    pub description: Option<String>,
    /// Its icon over its source's; its source's when `None`.
    pub icon: Option<Icon>,
}

/// Who made a change, and why; both recorded in the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeNote {
    /// An operator, or `migration:<name>`.
    pub set_by: String,
    /// Why.
    pub reason: String,
}

/// The catalog's one write path, over the process's registered sources.
pub struct CatalogAdmin<S, St> {
    sources: Arc<SourceSet<S>>,
    writer: Arc<dyn CatalogWriter>,
    store: St,
}

impl<S: Send + Sync + 'static, St: CatalogStore> CatalogAdmin<S, St> {
    /// The write path over the registered sources (whose own catalogs,
    /// `Source::apps`, check the rows), the writer, and a store read fresh
    /// for every change (not the serving cache).
    pub fn new(sources: Arc<SourceSet<S>>, writer: Arc<dyn CatalogWriter>, store: St) -> Self {
        Self {
            sources,
            writer,
            store,
        }
    }

    /// The registered source whose `sources.id` is `id`.
    pub fn source(&self, id: &str) -> Result<SourceId, CatalogAdminError> {
        self.sources
            .parse(id)
            .ok_or_else(|| CatalogAdminError::UnknownSource(id.to_owned()))
    }

    /// The tables as they stand.
    pub async fn table(&self) -> Result<Arc<CatalogTable>, CatalogAdminError> {
        self.store.read().await.map_err(CatalogAdminError::Internal)
    }

    /// Set a source's status and copy. It applies to every row on it.
    #[tracing::instrument(name = "connectors.catalog.set_source", skip(self, user_copy, note), fields(source = %source, status = %status), err)]
    pub async fn set_source(
        &self,
        source: SourceId,
        status: ServingStatus,
        user_copy: Option<String>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        check_note(note)?;
        if self.sources.get(source).is_none() {
            return Err(CatalogAdminError::UnknownSource(source.to_string()));
        }
        self.writer
            .write(
                CatalogChange::SourceStatus {
                    source,
                    status,
                    user_copy: clean_copy(user_copy),
                },
                None,
                &note.set_by,
                &note.reason,
            )
            .await
            .map_err(write_error)
    }

    /// Insert or update rows (status, copy, parent, endpoints, source app),
    /// in the order given, after checking them.
    #[tracing::instrument(name = "connectors.catalog.put_rows", skip_all, fields(rows = rows.len()), err)]
    pub async fn put_rows(
        &self,
        rows: Vec<IntegrationRow>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        check_note(note)?;
        if rows.is_empty() {
            return Err(CatalogAdminError::BadRequest("no rows to put"));
        }
        if rows.len() > MAX_ROWS_PER_CHANGE {
            return Err(CatalogAdminError::BadRequest(
                "too many rows in one change: at most 200",
            ));
        }
        let rows: Vec<IntegrationRow> = rows
            .into_iter()
            .map(|mut row| {
                row.user_copy = clean_copy(row.user_copy.take());
                row
            })
            .collect();
        let table = self.table().await?;
        let new_apps = self.check(&table, &rows, &note.set_by).await?;
        self.writer
            .write(
                CatalogChange::Rows { rows, new_apps },
                Some(&table),
                &note.set_by,
                &note.reason,
            )
            .await
            .map_err(write_error)
    }

    /// Move `integration` to a new source in one change: its serving row on
    /// another source goes `deprecating` (its connections keep working,
    /// with a nudge), then the new row comes in `healthy`. An integration
    /// with no serving row (listed unavailable) gets one.
    #[tracing::instrument(name = "connectors.catalog.move", skip(self, target, note), fields(integration = %integration, to = %target.source), err)]
    pub async fn move_integration(
        &self,
        integration: &ConnectorId,
        target: MoveTarget,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        check_note(note)?;
        let table = self.table().await?;
        let existing = table.row(integration, target.source);
        if existing.is_some_and(|row| {
            row.status == ServingStatus::Healthy
                && row.source_app == target.source_app
                && row.part_of == target.part_of
                && row.endpoints == target.endpoints
        }) {
            return Err(CatalogAdminError::BadRequest(
                "the integration already serves there",
            ));
        }

        let mut rows: Vec<IntegrationRow> = table
            .rows_of(integration)
            .filter(|row| row.status.serves_new() && row.source != target.source)
            .map(|row| IntegrationRow {
                status: ServingStatus::Deprecating,
                user_copy: target.user_copy.clone().or_else(|| row.user_copy.clone()),
                ..row.clone()
            })
            .collect();
        rows.push(IntegrationRow {
            integration: integration.clone(),
            source: target.source,
            source_app: target.source_app,
            status: ServingStatus::Healthy,
            user_copy: None,
            part_of: target.part_of,
            endpoints: target.endpoints,
            status_since: existing.map_or_else(chrono::Utc::now, |row| row.status_since),
            status_set_by: note.set_by.clone(),
        });
        let rows: Vec<IntegrationRow> = rows
            .into_iter()
            .map(|mut row| {
                row.user_copy = clean_copy(row.user_copy.take());
                row
            })
            .collect();

        let new_apps = self.check(&table, &rows, &note.set_by).await?;
        self.writer
            .write(
                CatalogChange::Rows { rows, new_apps },
                Some(&table),
                &note.set_by,
                &note.reason,
            )
            .await
            .map_err(write_error)
    }

    /// Set what users call `integration` (name, description, icon), which
    /// browsing shows over its source's and catalog search matches.
    #[tracing::instrument(name = "connectors.catalog.put_app", skip(self, names, note), fields(integration = %integration), err)]
    pub async fn put_app(
        &self,
        integration: &ConnectorId,
        names: AppNames,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        check_note(note)?;
        let name = names.name.trim();
        if name.is_empty() {
            return Err(CatalogAdminError::BadRequest(
                "say what it is called (name)",
            ));
        }
        let table = self.table().await?;
        if let Some(part_of) = table.part_of(integration) {
            return Err(CatalogAdminError::AppIsPartOf {
                integration: integration.clone(),
                part_of: part_of.clone(),
            });
        }
        let app = IntegrationApp {
            id: integration.clone(),
            name: name.to_owned(),
            description: clean_copy(names.description),
            icon: names.icon,
            // The writer sets both.
            set_at: chrono::Utc::now(),
            set_by: note.set_by.clone(),
        };
        self.writer
            .write(
                CatalogChange::App(app),
                Some(&table),
                &note.set_by,
                &note.reason,
            )
            .await
            .map_err(write_error)
    }

    /// Every check on `rows` against `table`, the tables before the change.
    /// Answers what users call each integration the rows name that the
    /// catalog names nowhere yet, by `set_by` (see `new_apps`).
    async fn check(
        &self,
        table: &CatalogTable,
        rows: &[IntegrationRow],
        set_by: &str,
    ) -> Result<Vec<IntegrationApp>, CatalogAdminError> {
        // Each involved source's catalog, read once: the rows' and the
        // serving rows they replace.
        let mut listings: HashMap<SourceId, Vec<SourceApp>> = HashMap::new();
        let involved: BTreeSet<SourceId> = rows
            .iter()
            .map(|row| row.source)
            .chain(rows.iter().filter_map(|row| {
                serving_row(table, &row.integration).map(|previous| previous.source)
            }))
            .collect();
        for source in involved {
            let registered = self
                .sources
                .get(source)
                .ok_or_else(|| CatalogAdminError::UnknownSource(source.to_string()))?;
            let apps = registered
                .source()
                .apps()
                .await
                .map_err(CatalogAdminError::Internal)?;
            listings.insert(source, apps);
        }
        let listed = |source: SourceId, app: &SourceAppId| {
            listings
                .get(&source)
                .and_then(|apps| apps.iter().find(|listed| listed.id == *app))
        };

        // A row is offered only where its source lists its app; one that
        // no longer serves may name an app its source dropped.
        for row in rows.iter().filter(|row| row.status.serves_new()) {
            if listed(row.source, &row.source_app).is_none() {
                return Err(CatalogAdminError::NotListed {
                    on: row.source,
                    source_app: row.source_app.clone(),
                });
            }
        }

        // The tables after the change: the rules hold.
        let after = CatalogTable::new(table.sources().cloned(), apply(table, rows))?;
        check_part_of(&after, rows)?;

        // Where the change hands an integration's new connections to
        // another serving row, that row provides every endpoint the one it
        // had did.
        let integrations: BTreeSet<&ConnectorId> =
            rows.iter().map(|row| &row.integration).collect();
        for integration in integrations {
            let (Some(before), Some(now)) = (
                serving_row(table, integration),
                serving_row(&after, integration),
            ) else {
                continue;
            };
            let same = before.source == now.source
                && before.source_app == now.source_app
                && before.endpoints == now.endpoints;
            if same {
                continue;
            }
            let had = provided(before, listed(before.source, &before.source_app));
            let provides = provided(now, listed(now.source, &now.source_app));
            let missing: BTreeSet<EndpointName> = had.difference(&provides).cloned().collect();
            if !missing.is_empty() {
                return Err(CatalogAdminError::MissingEndpoints {
                    integration: integration.clone(),
                    on: now.source,
                    previous: before.source,
                    missing,
                });
            }
        }
        Ok(new_apps(table, &after, rows, set_by, |row| {
            listed(row.source, &row.source_app).and_then(|app| app.name.clone())
        }))
    }
}

/// What users call each integration `rows` name that `before` names
/// nowhere and that is not a product in `after`: the first of its rows'
/// source names that is a valid name, else its id. Connections reference
/// `integration_apps`, so an integration put on a source gets its row there
/// in the same change.
fn new_apps(
    before: &CatalogTable,
    after: &CatalogTable,
    rows: &[IntegrationRow],
    set_by: &str,
    source_name: impl Fn(&IntegrationRow) -> Option<String>,
) -> Vec<IntegrationApp> {
    let unnamed: BTreeSet<&ConnectorId> = rows
        .iter()
        .map(|row| &row.integration)
        .filter(|integration| {
            before.app(integration).is_none() && after.part_of(integration).is_none()
        })
        .collect();
    unnamed
        .into_iter()
        .map(|integration| {
            let name = rows
                .iter()
                .filter(|row| row.integration == *integration)
                .filter_map(&source_name)
                .find(|name| !name.is_empty() && name.trim() == name)
                .unwrap_or_else(|| integration.as_str().to_owned());
            IntegrationApp {
                set_by: set_by.to_owned(),
                ..IntegrationApp::named(integration.clone(), &name)
            }
        })
        .collect()
}

/// The row of `integration` whose own status serves new connections,
/// whatever its source's status: a source's outage or deprecation is not a
/// reason to drop an endpoint the row provides.
fn serving_row<'a>(
    table: &'a CatalogTable,
    integration: &ConnectorId,
) -> Option<&'a IntegrationRow> {
    table
        .rows_of(integration)
        .find(|row| row.status.serves_new())
}

/// The `part_of` rules on the tables after a change, for every row it puts
/// and every row part of an integration it touches: no nesting, and a row
/// part of another serves only while its parent's row on that source does.
fn check_part_of(after: &CatalogTable, rows: &[IntegrationRow]) -> Result<(), CatalogAdminError> {
    let touched: BTreeSet<&ConnectorId> = rows.iter().map(|row| &row.integration).collect();
    let affected = after.rows().iter().filter(|row| {
        touched.contains(&row.integration)
            || row
                .part_of
                .as_ref()
                .is_some_and(|parent| touched.contains(parent))
    });
    for row in affected {
        let Some(parent) = &row.part_of else {
            continue;
        };
        // `CatalogTable::new` checked the parent has a row on the source.
        let Some(parent_row) = after.row(parent, row.source) else {
            continue;
        };
        if parent_row.part_of.is_some() {
            return Err(CatalogAdminError::NestedPartOf {
                integration: row.integration.clone(),
                on: row.source,
                part_of: parent.clone(),
            });
        }
        if row.status.serves_new() && !parent_row.status.serves_new() {
            return Err(CatalogAdminError::PartOfNotServing {
                integration: row.integration.clone(),
                on: row.source,
                part_of: parent.clone(),
            });
        }
    }
    Ok(())
}

/// The rows of `table` with `rows` put in: each replaces the row of its
/// integration on its source, or is added.
fn apply(table: &CatalogTable, rows: &[IntegrationRow]) -> Vec<IntegrationRow> {
    let mut after: Vec<IntegrationRow> = table
        .rows()
        .iter()
        .filter(|existing| {
            !rows
                .iter()
                .any(|row| row.integration == existing.integration && row.source == existing.source)
        })
        .cloned()
        .collect();
    // The last put of one key wins, as the writer applies them in order.
    let mut put: Vec<IntegrationRow> = Vec::new();
    for row in rows {
        put.retain(|earlier| {
            !(earlier.integration == row.integration && earlier.source == row.source)
        });
        put.push(row.clone());
    }
    after.extend(put);
    after
}

/// The Macro endpoints a row provides, given what its source lists for its
/// app: each Macro name whose source name (renamed by the row's
/// `endpoints`) the source lists. Nothing when the source does not list it.
pub fn provided(row: &IntegrationRow, listed: Option<&SourceApp>) -> BTreeSet<EndpointName> {
    let Some(listed) = listed else {
        return BTreeSet::new();
    };
    let names = row.endpoints.keys().chain(listed.endpoints.iter());
    names
        .filter(|name| {
            listed
                .endpoints
                .iter()
                .any(|source_name| source_name.as_str() == row.source_endpoint(name))
        })
        .cloned()
        .collect()
}

/// A writer's failure: the tables changing under a checked change, or an
/// internal failure.
fn write_error(report: rootcause::Report) -> CatalogAdminError {
    match report.downcast_current_context::<CatalogChanged>() {
        Some(_) => CatalogAdminError::Changed,
        None => CatalogAdminError::Internal(report),
    }
}

fn check_note(note: &ChangeNote) -> Result<(), CatalogAdminError> {
    match (note.set_by.trim().is_empty(), note.reason.trim().is_empty()) {
        (true, _) => Err(CatalogAdminError::BadRequest("say who sets it (set_by)")),
        (_, true) => Err(CatalogAdminError::BadRequest("say why (reason)")),
        _ => Ok(()),
    }
}

/// Copy for users, trimmed; blank is none.
fn clean_copy(copy: Option<String>) -> Option<String> {
    copy.map(|copy| copy.trim().to_owned())
        .filter(|copy| !copy.is_empty())
}

/// The write path as routes hold it, whatever store and sources it has.
///
/// Object-safe (`#[async_trait]`): the router state holds it as
/// `Arc<dyn CatalogAdminService>`, naming no adapter.
#[async_trait::async_trait]
pub trait CatalogAdminService: Send + Sync {
    /// See [`CatalogAdmin::source`].
    fn source(&self, id: &str) -> Result<SourceId, CatalogAdminError>;

    /// The tables as they stand.
    async fn table(&self) -> Result<Arc<CatalogTable>, CatalogAdminError>;

    /// See [`CatalogAdmin::set_source`].
    async fn set_source(
        &self,
        source: SourceId,
        status: ServingStatus,
        user_copy: Option<String>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError>;

    /// See [`CatalogAdmin::put_rows`].
    async fn put_rows(
        &self,
        rows: Vec<IntegrationRow>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError>;

    /// See [`CatalogAdmin::move_integration`].
    async fn move_integration(
        &self,
        integration: &ConnectorId,
        target: MoveTarget,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError>;

    /// See [`CatalogAdmin::put_app`].
    async fn put_app(
        &self,
        integration: &ConnectorId,
        names: AppNames,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError>;
}

#[async_trait::async_trait]
impl<S: Send + Sync + 'static, St: CatalogStore> CatalogAdminService for CatalogAdmin<S, St> {
    fn source(&self, id: &str) -> Result<SourceId, CatalogAdminError> {
        Self::source(self, id)
    }

    async fn table(&self) -> Result<Arc<CatalogTable>, CatalogAdminError> {
        Self::table(self).await
    }

    async fn set_source(
        &self,
        source: SourceId,
        status: ServingStatus,
        user_copy: Option<String>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        Self::set_source(self, source, status, user_copy, note).await
    }

    async fn put_rows(
        &self,
        rows: Vec<IntegrationRow>,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        Self::put_rows(self, rows, note).await
    }

    async fn move_integration(
        &self,
        integration: &ConnectorId,
        target: MoveTarget,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        Self::move_integration(self, integration, target, note).await
    }

    async fn put_app(
        &self,
        integration: &ConnectorId,
        names: AppNames,
        note: &ChangeNote,
    ) -> Result<(), CatalogAdminError> {
        Self::put_app(self, integration, names, note).await
    }
}
