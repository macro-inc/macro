//! Typed GraphQL inbound adapter for CRM record creation and pipeline entries,
//! and the pipeline rows that name a project, composed onto it.
#![deny(missing_docs)]

mod context;
mod loaders;
mod mutations;
mod objects;

#[cfg(test)]
mod test;

pub use context::{CrmGraphqlContext, PersonSession};
pub use loaders::{
    CrmRecord, PipelineEntriesLoader, ProjectPipelineRowsLoader, load_pipeline_entries,
    load_project_pipeline_rows, pipeline_entries_loader, project_pipeline_rows_loader,
};
pub use mutations::{CrmMutationContext, CrmMutationRoot};
pub use objects::{
    GraphqlCrmPipeline, GraphqlCrmPipelineCell, GraphqlCrmPipelineColumn, GraphqlCrmPipelineEntry,
    GraphqlCrmPipelineRecordType, GraphqlCrmPipelineRowReference, GraphqlCrmPipelineSharing,
};

use async_graphql::ErrorExtensions;
use crm_core::pipelines::PipelineError;
use databases_core::models::DatabaseError;

/// Preserve actionable domain failures while hiding infrastructure details.
fn graphql_error(error: PipelineError) -> async_graphql::Error {
    let (message, code) = match error {
        PipelineError::Invalid(message) => (message.to_string(), "BAD_USER_INPUT"),
        PipelineError::NotFound => ("pipeline not found".to_string(), "NOT_FOUND"),
        PipelineError::Database(DatabaseError::VersionConflict) => (
            "The pipeline changed while it was read. Try again.".to_string(),
            "CONFLICT",
        ),
        error => {
            tracing::error!(error=?error, "CRM pipeline GraphQL request failed");
            ("internal server error".to_string(), "INTERNAL_SERVER_ERROR")
        }
    };
    async_graphql::Error::new(message).extend_with(|_, extensions| {
        extensions.set("code", code);
    })
}
