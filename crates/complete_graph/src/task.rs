//! GraphQL transport adapter for creating tasks under a client-chosen id.
//!
//! The client picks the task's UUIDv7, so its optimistic record and the
//! committed task share one cache identity, and resending the create (a retry
//! whose answer was lost) returns the task the first send made.

use std::{
    future::Future,
    marker::PhantomData,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_graphql::{Context, ErrorExtensions, ID, InputObject, Object};
use graphql_common::require_authenticated_user;
use graphql_properties::GraphqlSetPropertyValue;
use graphql_soup::{GraphqlSoupDocument, GraphqlSoupEntity, SoupEntityEdges, resolve_soup_entity};
use model_entity::EntityType;
use models_properties::api::requests::SetPropertyValue;
use uuid::Uuid;

/// The most property values one create may set.
const MAX_PROPERTIES: usize = 100;

/// A task to create, as the host's create path takes it.
#[derive(Debug)]
pub struct NewGraphqlTask {
    /// The client-chosen UUIDv7 the task is created under.
    pub id: Uuid,
    /// The task's title.
    pub name: String,
    /// Markdown body; empty when `None`.
    pub markdown: Option<String>,
    /// Property definition ids and the values to set on them.
    pub property_values: Vec<(String, SetPropertyValue)>,
    /// Property definitions pinned in the first snapshot; `None` keeps the defaults.
    pub pinned_property_definition_ids: Option<Vec<String>>,
    /// Whether to share with the caller's team; `None` takes the session's default.
    pub share_with_team: Option<bool>,
}

/// Why a task create was refused.
#[derive(Debug, thiserror::Error)]
pub enum TaskCreationError {
    /// The input was refused.
    #[error("{0}")]
    Invalid(String),
    /// The id already names something other than this caller's task.
    #[error("the task id is already in use")]
    Conflict,
    /// An earlier create with the same id is still running. Nothing was
    /// written: sending the create again later returns its task.
    #[error("an earlier create of this task is still running")]
    StillRunning,
    /// The caller may not make this task.
    #[error("{0}")]
    Forbidden(String),
    /// The create failed.
    #[error("task create failed: {0:?}")]
    Internal(rootcause::Report),
}

/// Object-safe future for the request's task creation capability.
pub type TaskCreationFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), TaskCreationError>> + Send + 'a>>;

/// Creates tasks for the request's authenticated caller. The host binds the
/// caller's creation principal and team, then reuses its task create path.
pub trait TaskCreation: Send + Sync {
    /// Create `task`, or succeed without creating another when an earlier
    /// create with the same id already made it for this caller.
    fn create_task(&self, task: NewGraphqlTask) -> TaskCreationFuture<'_>;
}

/// Request-scoped task creation, inserted by the host for authenticated
/// HTTP requests. One request creates at most one task, as one REST create
/// does: aliased `createTask` fields after the first are refused.
#[derive(Clone)]
pub struct TaskCreationContext {
    /// The host's create path.
    creation: Arc<dyn TaskCreation>,
    /// Set by the first `createTask` field of the request.
    used: Arc<AtomicBool>,
}

impl TaskCreationContext {
    /// Wrap the host's task creation for one request.
    pub fn new(creation: impl TaskCreation + 'static) -> Self {
        Self {
            creation: Arc::new(creation),
            used: Arc::default(),
        }
    }
}

/// One property value to set on the new task.
#[derive(InputObject)]
pub struct CreateTaskPropertyInput {
    /// The property definition to set.
    property_definition_id: ID,
    /// The value to set.
    value: GraphqlSetPropertyValue,
}

/// A task to create.
#[derive(InputObject)]
pub struct CreateTaskInput {
    /// Client-chosen UUIDv7 the task is created under. Sending the same create
    /// again returns the task the first one made instead of a second task.
    id: ID,
    /// The task's title.
    name: String,
    /// Markdown body; empty when omitted.
    markdown: Option<String>,
    /// Property values to set, at most 100.
    properties: Option<Vec<CreateTaskPropertyInput>>,
    /// Property definitions pinned in the task's first snapshot; omitted keeps
    /// the defaults.
    pinned_property_definition_ids: Option<Vec<ID>>,
    /// Whether to share the task with the caller's team. Omitted shares it
    /// unless the session may not share.
    share_with_team: Option<bool>,
}

impl CreateTaskInput {
    /// Validates the input: a UUIDv7 id and at most [`MAX_PROPERTIES`] values.
    fn into_task(self) -> Result<NewGraphqlTask, TaskCreationError> {
        let id = Uuid::parse_str(self.id.as_str())
            .ok()
            .filter(|id| id.get_version() == Some(uuid::Version::SortRand))
            .ok_or_else(|| TaskCreationError::Invalid("id must be a UUIDv7".into()))?;
        let properties = self.properties.unwrap_or_default();
        if properties.len() > MAX_PROPERTIES {
            return Err(TaskCreationError::Invalid(format!(
                "a task can be created with at most {MAX_PROPERTIES} properties"
            )));
        }
        let property_values = properties
            .into_iter()
            .map(|property| {
                property
                    .value
                    .try_into_model()
                    .map(|value| (property.property_definition_id.0, value))
                    .map_err(|error| TaskCreationError::Invalid(error.message))
            })
            .collect::<Result<_, _>>()?;
        Ok(NewGraphqlTask {
            id,
            name: self.name,
            markdown: self.markdown,
            property_values,
            pinned_property_definition_ids: self
                .pinned_property_definition_ids
                .map(|ids| ids.into_iter().map(|id| id.0).collect()),
            share_with_team: self.share_with_team,
        })
    }
}

/// Map a refusal to a stable GraphQL error code without exposing internals.
fn error(error: TaskCreationError) -> async_graphql::Error {
    let code = match &error {
        TaskCreationError::Invalid(_) => "INVALID",
        TaskCreationError::Conflict => "CONFLICT",
        TaskCreationError::StillRunning => "CREATE_IN_PROGRESS",
        TaskCreationError::Forbidden(_) => "FORBIDDEN",
        TaskCreationError::Internal(internal) => {
            tracing::error!(error = ?internal, "task create failed");
            return async_graphql::Error::new("task create failed")
                .extend_with(|_, ext| ext.set("code", "INTERNAL"));
        }
    };
    async_graphql::Error::new(error.to_string()).extend_with(|_, ext| ext.set("code", code))
}

/// Task creation mutations.
pub struct TaskMutationRoot<E>(PhantomData<fn() -> E>);

impl<E> Default for TaskMutationRoot<E> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

#[Object]
impl<E: SoupEntityEdges> TaskMutationRoot<E> {
    /// Create a task under a client-chosen id and return it as Soup lists it.
    /// A repeat of a create that already succeeded returns the same task.
    #[tracing::instrument(
        name = "task.graphql_create",
        skip_all,
        fields(task_id = input.id.as_str(), property_count),
        err(Debug)
    )]
    async fn create_task(
        &self,
        ctx: &Context<'_>,
        input: CreateTaskInput,
    ) -> async_graphql::Result<GraphqlSoupDocument<E>> {
        let user = require_authenticated_user(ctx)?;
        let creation = ctx.data::<TaskCreationContext>()?;
        if creation.used.swap(true, Ordering::Relaxed) {
            return Err(error(TaskCreationError::Invalid(
                "a request may create at most one task".into(),
            )));
        }
        let task = input.into_task().map_err(error)?;
        tracing::Span::current().record("property_count", task.property_values.len());
        let id = task.id;
        creation.creation.create_task(task).await.map_err(error)?;
        let entity = EntityType::Document.with_entity_string(id.to_string());
        match resolve_soup_entity::<E>(ctx, user, entity).await? {
            Some(GraphqlSoupEntity::Document(document)) => Ok(document),
            Some(_) => Err(async_graphql::Error::new(
                "Soup returned a non-document entity for a task",
            )),
            // The create committed: an error the client would retry would
            // send it again, so this one is terminal.
            None => Err(async_graphql::Error::new("the created task is unavailable")
                .extend_with(|_, ext| ext.set("code", "NOT_FOUND"))),
        }
    }
}
