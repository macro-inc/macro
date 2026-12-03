//! The database rows that reference a project, for its Referenced by: read
//! from the references, kept to the databases the viewer can read.

use std::{collections::HashMap, convert::Infallible, future::Future, pin::Pin, sync::Arc};

use async_graphql::{
    Context, ErrorExtensions, ID, Object,
    dataloader::{DataLoader, Loader},
};
use databases_core::ports::DatabaseReferenceReads;
use databases_types::EntityKind;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;
use {
    databases_core::models::DatabaseError, databases_core::models::ReferencingRow,
    databases_core::models::Viewer,
};

type ReadFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<ReferencingRow>, DatabaseError>> + Send + 'a>>;

trait ReferenceReadsApi: Send + Sync {
    fn projects_referenced<'a>(
        &'a self,
        viewer: &'a Viewer,
        projects: &'a [String],
    ) -> ReadFuture<'a>;
}

struct Adapter<R>(Arc<R>);

impl<R: DatabaseReferenceReads> ReferenceReadsApi for Adapter<R> {
    fn projects_referenced<'a>(
        &'a self,
        viewer: &'a Viewer,
        projects: &'a [String],
    ) -> ReadFuture<'a> {
        Box::pin(
            self.0
                .rows_referencing(viewer, EntityKind::Initiative, projects),
        )
    }
}

/// The databases service's reference reads, without its generics.
#[derive(Clone)]
pub struct DatabaseReferencesGraphqlContext(Arc<dyn ReferenceReadsApi>);

impl DatabaseReferencesGraphqlContext {
    /// Compose the databases service, which owns access.
    pub fn new<R: DatabaseReferenceReads>(reads: Arc<R>) -> Self {
        Self(Arc::new(Adapter(reads)))
    }
}

/// A row of a database the viewer can read whose cell names a project.
#[derive(Clone)]
pub struct GraphqlDatabaseRowReference(ReferencingRow);

/// A row of a database the viewer can read whose cell names a project.
#[Object(name = "GraphqlDatabaseRowReference")]
impl GraphqlDatabaseRowReference {
    /// The row's identifier.
    async fn id(&self) -> ID {
        ID(self.0.row_id.to_string())
    }

    /// The database holding the row.
    async fn database_id(&self) -> ID {
        ID(self.0.database_id.to_string())
    }

    /// The row's table.
    async fn table_id(&self) -> ID {
        ID(self.0.table_id.to_string())
    }

    /// The database's name.
    async fn database_name(&self) -> &str {
        &self.0.database_name
    }

    /// The row's title, its first column's text; null when that holds no text.
    async fn title(&self) -> Option<&str> {
        self.0.title.as_deref()
    }
}

/// Viewer-scoped reader: one domain read for every project a request asks about.
pub struct ProjectRowReferencesLoader {
    context: DatabaseReferencesGraphqlContext,
    viewer: Viewer,
}

impl Loader<Uuid> for ProjectRowReferencesLoader {
    type Value = async_graphql::Result<Arc<[ReferencingRow]>>;
    type Error = Infallible;

    async fn load(&self, keys: &[Uuid]) -> Result<HashMap<Uuid, Self::Value>, Self::Error> {
        let projects: Vec<String> = keys.iter().map(Uuid::to_string).collect();
        let read = self
            .context
            .0
            .projects_referenced(&self.viewer, &projects)
            .await;
        let mut loaded = HashMap::with_capacity(keys.len());
        match read {
            Ok(rows) => {
                let mut by_project: HashMap<String, Vec<ReferencingRow>> = HashMap::new();
                for row in rows {
                    by_project
                        .entry(row.referenced_id.clone())
                        .or_default()
                        .push(row);
                }
                for key in keys {
                    let rows = by_project.remove(&key.to_string()).unwrap_or_default();
                    loaded.insert(*key, Ok(rows.into()));
                }
            }
            Err(error) => {
                tracing::error!(error = ?error, "project row references could not be read");
                let error = async_graphql::Error::new(
                    "The rows referencing this project could not be read.",
                )
                .extend_with(|_, extensions| extensions.set("code", "INTERNAL_SERVER_ERROR"));
                for key in keys {
                    loaded.insert(*key, Err(error.clone()));
                }
            }
        }
        Ok(loaded)
    }
}

/// Coalesce a request's project reference edges without retaining data across
/// mutations or subscription events.
pub fn project_row_references_loader(
    context: DatabaseReferencesGraphqlContext,
    user: MacroUserIdStr<'static>,
) -> DataLoader<ProjectRowReferencesLoader> {
    let viewer = Viewer {
        user_id: user,
        acting_bot: None,
    };
    DataLoader::new(ProjectRowReferencesLoader { context, viewer }, |batch| {
        tokio::spawn(batch.in_current_span())
    })
}

/// Load the database rows naming the project only when the edge is requested.
pub async fn load_project_row_references(
    ctx: &Context<'_>,
    project: Uuid,
) -> async_graphql::Result<Vec<GraphqlDatabaseRowReference>> {
    match ctx
        .data::<DataLoader<ProjectRowReferencesLoader>>()?
        .load_one(project)
        .await
    {
        Ok(Some(rows)) => Ok(rows?
            .iter()
            .cloned()
            .map(GraphqlDatabaseRowReference)
            .collect()),
        Ok(None) => Err(async_graphql::Error::new(
            "project row references are unavailable",
        )),
        Err(impossible) => match impossible {},
    }
}
