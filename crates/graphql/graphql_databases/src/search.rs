//! Cross-database row search exposed through GraphQL, delegating authorization
//! and search execution to `databases_core::ports::DatabaseRowSearchService`.

use std::{future::Future, pin::Pin, sync::Arc};

use async_graphql::{Context, ErrorExtensions, ID, Json, Object};
use databases_core::models::{
    DatabaseError, DatabaseRowSearchHit, DatabaseRowSearchRequest, MAX_ROW_SEARCH_LIMIT, Viewer,
};
use databases_core::ports::DatabaseRowSearchService;
use graphql_common::require_authenticated_user;

type SearchFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<DatabaseRowSearchHit>, DatabaseError>> + Send + 'a>>;

trait RowSearchApi: Send + Sync {
    fn search<'a>(
        &'a self,
        viewer: &'a Viewer,
        request: DatabaseRowSearchRequest,
    ) -> SearchFuture<'a>;
}

struct Adapter<S>(Arc<S>);

impl<S: DatabaseRowSearchService> RowSearchApi for Adapter<S> {
    fn search<'a>(
        &'a self,
        viewer: &'a Viewer,
        request: DatabaseRowSearchRequest,
    ) -> SearchFuture<'a> {
        Box::pin(self.0.search_rows(viewer, request))
    }
}

/// The databases service's row search capability, without schema-level generics.
#[derive(Clone)]
pub struct DatabaseRowSearchGraphqlContext(Arc<dyn RowSearchApi>);

impl DatabaseRowSearchGraphqlContext {
    /// Compose the databases service, which owns parent-database access checks.
    pub fn new<S: DatabaseRowSearchService>(service: Arc<S>) -> Self {
        Self(Arc::new(Adapter(service)))
    }
}

/// A database row matching a cross-database search across databases the viewer can read.
#[derive(Clone)]
pub struct GraphqlDatabaseRowSearchHit(DatabaseRowSearchHit);

/// A database row matching a cross-database search across databases the viewer can read.
#[Object(name = "GraphqlDatabaseRowSearchHit")]
impl GraphqlDatabaseRowSearchHit {
    /// The row's identifier.
    async fn id(&self) -> ID {
        ID(self.0.row_id.to_string())
    }

    /// The row's table identifier.
    async fn table_id(&self) -> ID {
        ID(self.0.table_id.to_string())
    }

    /// The database holding the row.
    async fn database_id(&self) -> ID {
        ID(self.0.database_id.to_string())
    }

    /// The row's title (its first column's text); null when blank or non-text.
    async fn title(&self) -> Option<&str> {
        self.0.title.as_deref()
    }

    /// The table's display name.
    async fn table_name(&self) -> &str {
        &self.0.table_name
    }

    /// The database's display name.
    async fn database_name(&self) -> &str {
        &self.0.database_name
    }

    /// The database's custom appearance, if set.
    async fn database_appearance(&self) -> Option<Json<entity_kind::EntityAppearance>> {
        self.0.database_appearance.clone().map(Json)
    }

    /// When the row was last updated (RFC 3339).
    async fn updated_at(&self) -> String {
        self.0.updated_at.to_rfc3339()
    }
}

fn search_error(error: DatabaseError) -> async_graphql::Error {
    tracing::warn!(error = ?error, "database row search failed");
    async_graphql::Error::new("Database rows could not be searched.")
        .extend_with(|_, extensions| extensions.set("code", "INTERNAL_SERVER_ERROR"))
}

/// Convert a signed GraphQL `limit` argument into a bounded `Option<u16>`.
fn normalize_limit(limit: Option<i32>) -> Option<u16> {
    limit.map(|value| {
        if value <= 1 {
            1
        } else {
            u16::try_from(value).unwrap_or(MAX_ROW_SEARCH_LIMIT)
        }
    })
}

/// Resolve cross-database row search for the authenticated viewer.
pub async fn resolve_search_database_rows(
    ctx: &Context<'_>,
    query: String,
    limit: Option<i32>,
) -> async_graphql::Result<Vec<GraphqlDatabaseRowSearchHit>> {
    let user = require_authenticated_user(ctx)?;
    let context = ctx.data::<DatabaseRowSearchGraphqlContext>()?;
    let viewer = Viewer {
        user_id: user,
        acting_bot: None,
    };
    let request = DatabaseRowSearchRequest::new(query, normalize_limit(limit));
    let hits = context
        .0
        .search(&viewer, request)
        .await
        .map_err(search_error)?;
    Ok(hits.into_iter().map(GraphqlDatabaseRowSearchHit).collect())
}
