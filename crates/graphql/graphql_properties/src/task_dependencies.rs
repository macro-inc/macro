//! Request-scoped, authorized task dependency facts shared by queries and mutations.

#[cfg(test)]
mod test;

use crate::{EntityPropertiesDataLoader, EntityPropertyReader, GraphqlProperty};
use async_graphql::{
    Context, ID, SimpleObject,
    dataloader::{DataLoader, HashMapCache, Loader},
};
use entity_access_core::ports::EntityAccessService;
use futures::future::BoxFuture;
use macro_user_id::user_id::MacroUserIdStr;
use properties_core::model::ViewReceipt;
use properties_core::task_dependency_state::{
    TaskDependencyState, TaskDependencyStateRepository, TaskDependencyStateService,
};
use properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition;
use rootcause::markers::{Cloneable, Dynamic};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};
use system_properties_core::model::SystemPropertyKey;
use tracing::Instrument;
use uuid::Uuid;

/// A task's dependency state, normalized by the task's canonical identity.
#[derive(SimpleObject)]
pub struct GraphqlTaskDependencyState {
    /// Canonical task identifier.
    pub id: ID,
    /// Whether any existing blocker is unfinished.
    pub is_blocked: bool,
    /// Whether the task owner's completion policy rejects blocked completion.
    pub completion_policy_enabled: bool,
    /// Unfinished blockers that the viewer can read.
    pub open_blocker_ids: Vec<ID>,
    /// Prerequisite IDs confirmed readable within the read budget, independent of status.
    pub visible_blocker_ids: Vec<ID>,
    /// Canonical Status, Depends On, and Blocking assignments.
    pub properties: Vec<GraphqlProperty>,
}

/// Internal loader value retains graph endpoints for mutation reconciliation.
#[derive(Clone)]
pub struct TaskDependencyData {
    /// Authoritative dependency facts.
    pub facts: TaskDependencyState,
    /// Independently minted prerequisite view capabilities for domain projection.
    pub blocker_receipts: Vec<ViewReceipt>,
}

impl GraphqlTaskDependencyState {
    /// Convert authorized domain facts and the task's authorized property
    /// assignments to their normalized GraphQL record.
    pub fn new(value: TaskDependencyData, properties: Vec<EntityPropertyWithDefinition>) -> Self {
        let visibility = value.facts.visible_state(&value.blocker_receipts);
        Self {
            id: ID(value.facts.task_id.to_string()),
            is_blocked: visibility.is_blocked,
            completion_policy_enabled: value.facts.completion_policy_enabled,
            open_blocker_ids: visibility
                .open_blocker_ids
                .into_iter()
                .map(|id| ID(id.to_string()))
                .collect(),
            visible_blocker_ids: visibility
                .visible_blocker_ids
                .into_iter()
                .map(|id| ID(id.to_string()))
                .collect(),
            properties: properties
                .into_iter()
                .filter(|property| {
                    matches!(
                        property.definition.id,
                        SystemPropertyKey::STATUS_UUID
                            | SystemPropertyKey::DEPENDS_ON_UUID
                            | SystemPropertyKey::BLOCKING_UUID
                    )
                })
                .map(GraphqlProperty::new)
                .collect(),
        }
    }
}

/// Authorized property assignments of tasks, by task.
type TaskProperties = HashMap<Uuid, Vec<EntityPropertyWithDefinition>>;

/// Reads dependency states' property assignments through the request's entity
/// property loader, so a task's state and its `properties` edge share one read
/// and its permission check. The loader's reader type is erased here because
/// mutation roots do not name it.
#[derive(Clone, Copy)]
pub struct TaskStatePropertyLoader(
    for<'a, 'b> fn(
        &'a Context<'b>,
        Vec<Uuid>,
    ) -> BoxFuture<'a, async_graphql::Result<TaskProperties>>,
);

/// Point dependency states at the request's entity property loader.
pub fn task_state_property_loader<R: EntityPropertyReader>(
    _loader: &EntityPropertiesDataLoader<R>,
) -> TaskStatePropertyLoader {
    TaskStatePropertyLoader(load_task_properties::<R>)
}

/// Load tasks' properties as documents through the request's property loader.
fn load_task_properties<'a, R: EntityPropertyReader>(
    ctx: &'a Context<'_>,
    task_ids: Vec<Uuid>,
) -> BoxFuture<'a, async_graphql::Result<TaskProperties>> {
    Box::pin(async move {
        let loader = ctx.data::<EntityPropertiesDataLoader<R>>()?;
        let loaded = loader
            .load_many(task_ids.into_iter().map(|id| {
                entity_kind::OwnedEntity::from(
                    entity_kind::EntityType::Document.with_entity_string(id.to_string()),
                )
            }))
            .await
            .map_err(|error| async_graphql::Error::new(error.to_string()))?;
        Ok(loaded
            .into_iter()
            .filter_map(|(key, properties)| {
                Uuid::parse_str(&key.as_entity().entity_id)
                    .ok()
                    .map(|id| (id, properties))
            })
            .collect())
    })
}

/// Read the given tasks' properties through the request's property loader.
async fn task_properties(
    ctx: &Context<'_>,
    task_ids: Vec<Uuid>,
) -> async_graphql::Result<TaskProperties> {
    if task_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let loader = ctx.data::<TaskStatePropertyLoader>()?;
    (loader.0)(ctx, task_ids).await
}

/// Attach each loaded state's properties, read in one batch for all of them.
async fn states_with_properties(
    ctx: &Context<'_>,
    states: Vec<TaskDependencyData>,
) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
    let ids = states.iter().map(|state| state.facts.task_id).collect();
    let mut properties = task_properties(ctx, ids).await?;
    Ok(states
        .into_iter()
        .map(|state| {
            let assigned = properties.remove(&state.facts.task_id).unwrap_or_default();
            GraphqlTaskDependencyState::new(state, assigned)
        })
        .collect())
}

/// The request's dependency loader.
fn dependency_loader<'a>(
    ctx: &'a Context<'_>,
) -> async_graphql::Result<&'a TaskDependencyDataLoader> {
    ctx.data::<TaskDependencyDataLoader>()
}

/// Load the given tasks' states through the request loader, sorted by task.
async fn load_states(
    loader: &TaskDependencyDataLoader,
    task_ids: Vec<Uuid>,
) -> async_graphql::Result<Vec<TaskDependencyData>> {
    let mut states = loader
        .load_many(task_ids)
        .await
        .map_err(|error| async_graphql::Error::new(error.to_string()))?
        .into_values()
        .collect::<Vec<_>>();
    states.sort_by_key(|state| state.facts.task_id);
    Ok(states)
}

/// Load the root task's facts through the request loader.
async fn load_root(
    loader: &TaskDependencyDataLoader,
    task_id: Uuid,
) -> async_graphql::Result<Option<TaskDependencyData>> {
    loader
        .load_one(task_id)
        .await
        .map_err(|error| async_graphql::Error::new(error.to_string()))
}

/// Load one hop of dependent states after authorizing the root and each dependent.
/// Reuse the request loader so all reads share visibility quotas and deadlines.
pub async fn load_dependent_tasks(
    ctx: &Context<'_>,
    task_id: Uuid,
) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
    let loader = dependency_loader(ctx)?;
    let Some(root) = load_root(loader, task_id).await? else {
        return Ok(vec![]);
    };
    let states = load_states(loader, root.facts.dependent_ids).await?;
    states_with_properties(ctx, states).await
}

/// Load the states of the root's prerequisites the viewer may see, after
/// authorizing the root. These are the blockers its `visibleBlockerIds` lists,
/// each authorized again as its own state, as `taskDependencyStates` does.
pub async fn load_blocker_tasks(
    ctx: &Context<'_>,
    task_id: Uuid,
) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
    let loader = dependency_loader(ctx)?;
    let Some(root) = load_root(loader, task_id).await? else {
        return Ok(vec![]);
    };
    let visible = root
        .facts
        .visible_state(&root.blocker_receipts)
        .visible_blocker_ids;
    let states = load_states(loader, visible).await?;
    states_with_properties(ctx, states).await
}

/// Load a Soup page's task states into the request loader in one batch, so
/// each item's `taskDependencies` reads the cache. The loader caches only on
/// requests that turn it on (stream pages), as `prefetch_page` requires.
pub async fn prefetch_task_dependencies(ctx: &Context<'_>, task_ids: Vec<Uuid>) {
    if task_ids.is_empty() {
        return;
    }
    let Ok(loader) = dependency_loader(ctx) else {
        return;
    };
    // A failed batch is not cached: each field loads again and reports it.
    let _ = loader.load_many(task_ids).await;
}

/// Object-safe adapter boundary for the request-scoped dependency loader.
pub trait TaskDependencyReader: Send + Sync + 'static {
    /// Load exactly one bounded batch on behalf of the authenticated viewer.
    fn load<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, TaskDependencyData>, rootcause::Report>>;
}

/// Properties-domain adapter with the canonical entity authorizer.
pub struct PropertiesTaskDependencyReader<R, A> {
    /// Receipt-gated dependency facts from the domain repository.
    service: TaskDependencyStateService<R>,
    /// Mints document-view receipts before reading dependency facts.
    access: Arc<A>,
    /// Shared request-wide quota and deadline, including dependent-state batches.
    visibility_budget: BlockerVisibilityBudget,
}

impl<R: TaskDependencyStateRepository, A> PropertiesTaskDependencyReader<R, A> {
    /// Compose the domain read service with the access service. Property
    /// assignments are read through the request's entity property loader.
    pub fn new(repository: R, access: Arc<A>) -> Self {
        Self {
            service: TaskDependencyStateService::new(repository),
            access,
            visibility_budget: BlockerVisibilityBudget::default(),
        }
    }
}

impl<R, A> TaskDependencyReader for PropertiesTaskDependencyReader<R, A>
where
    R: TaskDependencyStateRepository,
    A: EntityAccessService,
{
    fn load<'a>(
        &'a self,
        user: &'a MacroUserIdStr<'static>,
        ids: &'a [Uuid],
    ) -> BoxFuture<'a, Result<HashMap<Uuid, TaskDependencyData>, rootcause::Report>> {
        Box::pin(async move {
            let strings = ids.iter().map(ToString::to_string).collect::<Vec<_>>();
            let receipts = self
                .access
                .generate_document_view_access_receipts(user, &strings)
                .await
                .map_err(|error| rootcause::report!(error))?
                .into_values()
                .collect::<Vec<_>>();
            let facts = self
                .service
                .load(&receipts)
                .await
                .map_err(|error| rootcause::report!(error))?;
            // Authorize all prerequisites, not just unfinished ones: visibility evidence
            // must not reveal completion status. Keep canonical facts for the aggregate.
            let blocker_receipts = load_blocker_view_receipts(
                self.access.as_ref(),
                user,
                &facts,
                &self.visibility_budget,
            )
            .await?;
            Ok(facts
                .into_iter()
                .map(|(id, facts)| {
                    (
                        id,
                        TaskDependencyData {
                            blocker_receipts: facts
                                .blocker_ids
                                .iter()
                                .filter_map(|id| blocker_receipts.get(id).cloned())
                                .collect(),
                            facts,
                        },
                    )
                })
                .collect())
        })
    }
}

/// Maximum additional blocker checks shared by the request's loader batches.
const MAX_BLOCKER_VISIBILITY_CHECKS: usize = 1_000;
/// Total read time available after the request's first visibility check.
const BLOCKER_VISIBILITY_DEADLINE: std::time::Duration = std::time::Duration::from_secs(5);

/// Request-wide resource admission for status-neutral blocker visibility reads.
pub(crate) struct BlockerVisibilityBudget {
    /// Checks not yet reserved by concurrent loader batches.
    remaining: AtomicUsize,
    /// One shared deadline initialized by the first nonempty batch.
    deadline: OnceLock<tokio::time::Instant>,
}

impl Default for BlockerVisibilityBudget {
    fn default() -> Self {
        Self {
            remaining: AtomicUsize::new(MAX_BLOCKER_VISIBILITY_CHECKS),
            deadline: OnceLock::new(),
        }
    }
}

impl BlockerVisibilityBudget {
    /// Reserve at most the remaining request-wide quota.
    fn reserve(&self, wanted: usize) -> usize {
        // DataLoader batches can run concurrently. Share a finite quota across
        // every batch rather than multiplying the budget by response fanout.
        match self
            .remaining
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |remaining| {
                Some(remaining.saturating_sub(wanted))
            }) {
            Ok(previous) => previous.min(wanted),
            Err(_) => 0,
        }
    }

    /// Start the shared deadline on the first visibility read.
    fn deadline(&self) -> tokio::time::Instant {
        *self
            .deadline
            .get_or_init(|| tokio::time::Instant::now() + BLOCKER_VISIBILITY_DEADLINE)
    }
}

/// Mint status-neutral blocker view capabilities; the repository bounds SQL statements.
pub(crate) async fn load_blocker_view_receipts(
    access: &impl EntityAccessService,
    user: &MacroUserIdStr<'static>,
    facts: &HashMap<Uuid, TaskDependencyState>,
    budget: &BlockerVisibilityBudget,
) -> Result<HashMap<Uuid, ViewReceipt>, rootcause::Report> {
    let mut states = facts.values().collect::<Vec<_>>();
    states.sort_unstable_by_key(|state| state.task_id);
    let mut ids = HashSet::new();
    'references: for state in states {
        for id in &state.blocker_ids {
            ids.insert(*id);
            if ids.len() == MAX_BLOCKER_VISIBILITY_CHECKS {
                break 'references;
            }
        }
    }
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut ids = ids.into_iter().map(|id| id.to_string()).collect::<Vec<_>>();
    ids.sort_unstable();
    ids.truncate(budget.reserve(ids.len()));
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    // One bulk call loads memberships once. The cap also bounds total work,
    // while the deadline includes pool waits, membership lookup, and SQL.
    let result = tokio::time::timeout_at(
        budget.deadline(),
        access.generate_document_view_access_receipts(user, &ids),
    )
    .await;
    let Ok(receipts) = result else {
        // No write occurs here. Canceling this read cannot misreport a commit.
        // Keep canonical aggregates, but grant no individual visibility on timeout.
        tracing::warn!(
            checked = ids.len(),
            "task blocker visibility read budget exceeded"
        );
        return Ok(HashMap::new());
    };
    Ok(receipts
        .map_err(|error| rootcause::report!(error))?
        .into_values()
        .filter_map(|receipt| {
            Uuid::parse_str(&receipt.entity().entity_id)
                .ok()
                .map(|id| (id, receipt))
        })
        .collect())
}

/// Fixed loader type avoids adding dependency-reader generics to every schema root.
pub struct TaskDependencyLoader {
    /// Authenticated viewer identity, excluded from tracing fields.
    user: MacroUserIdStr<'static>,
    /// Authorized batched dependency reader shared by loader requests.
    reader: Arc<dyn TaskDependencyReader>,
}

impl Loader<Uuid> for TaskDependencyLoader {
    type Value = TaskDependencyData;
    type Error = rootcause::Report<Dynamic, Cloneable>;

    async fn load(&self, keys: &[Uuid]) -> Result<HashMap<Uuid, Self::Value>, Self::Error> {
        let mut result = HashMap::new();
        for batch in keys.chunks(500) {
            result.extend(
                self.reader
                    .load(&self.user, batch)
                    .await
                    .map_err(|error| error.into_cloneable())?,
            );
        }
        Ok(result)
    }
}

/// The request's dependency loader. It can cache, but its cache starts off:
/// see [`task_dependency_loader`].
pub type TaskDependencyDataLoader = DataLoader<TaskDependencyLoader, HashMapCache>;

/// Construct a loader for one authenticated GraphQL request.
///
/// Its cache starts off: a mutation reads a task's facts before and after its
/// write in one request. A query-only request (a streamed sync page) turns it
/// on with `enable_all_cache(true)` so a page's prefetched states serve its
/// items' fields.
pub fn task_dependency_loader(
    user: MacroUserIdStr<'static>,
    reader: impl TaskDependencyReader,
) -> TaskDependencyDataLoader {
    let loader = DataLoader::with_cache(
        TaskDependencyLoader {
            user,
            reader: Arc::new(reader),
        },
        |future| tokio::spawn(future.in_current_span()),
        HashMapCache::default(),
    );
    loader.enable_all_cache(false);
    loader
}

/// Resolve one task dependency record without a per-row database query.
///
/// The task's properties are requested at once, beside its facts: when the
/// entity's own `properties` edge is selected too, both reach the request's
/// property loader in the same batch and share one read.
pub async fn load_task_dependencies(
    ctx: &Context<'_>,
    task_id: Uuid,
) -> async_graphql::Result<Option<GraphqlTaskDependencyState>> {
    let loader = dependency_loader(ctx)?;
    let (state, properties) = futures::join!(
        load_root(loader, task_id),
        task_properties(ctx, vec![task_id])
    );
    let Some(state) = state? else {
        return Ok(None);
    };
    let properties = properties?.remove(&task_id).unwrap_or_default();
    Ok(Some(GraphqlTaskDependencyState::new(state, properties)))
}

/// Attach stable recovery codes and the task identifier when the caller has one.
pub(crate) fn task_property_error(
    error: rootcause::Report,
    task_id: Option<Uuid>,
) -> async_graphql::Error {
    use async_graphql::ErrorExtensions;
    let message = error.to_string();
    let blocked = error.iter_reports().any(|report| {
        matches!(
            report.downcast_current_context::<properties_core::error::PropertiesErr>(),
            Some(properties_core::error::PropertiesErr::TaskCompletionBlocked)
        )
    });
    let contended = error.iter_reports().any(|report| {
        matches!(
            report.downcast_current_context::<properties_core::error::PropertiesErr>(),
            Some(properties_core::error::PropertiesErr::DependencyContended)
        )
    });
    let dependency_code = error.iter_reports().find_map(|report| {
        use properties_core::error::PropertiesErr;
        match report.downcast_current_context::<PropertiesErr>() {
            Some(PropertiesErr::DependencyCycle) => Some("DEPENDENCY_CYCLE"),
            Some(PropertiesErr::DependencySelfReference) => Some("DEPENDENCY_SELF_REFERENCE"),
            Some(PropertiesErr::DependencyAccessDenied) => Some("DEPENDENCY_FORBIDDEN"),
            Some(PropertiesErr::DependencyOptionDeltaUnsupported) => {
                Some("DEPENDENCY_OPTION_DELTA_UNSUPPORTED")
            }
            _ => None,
        }
    });
    if let Some(code) = dependency_code {
        return async_graphql::Error::new(message)
            .extend_with(|_, extensions| extensions.set("code", code));
    }
    if contended {
        return async_graphql::Error::new(message).extend_with(|_, extensions| {
            extensions.set("code", "DEPENDENCY_BUSY");
            extensions.set("retryable", true);
        });
    }
    if blocked {
        return async_graphql::Error::new(message).extend_with(|_, extensions| {
            extensions.set("code", "TASK_BLOCKED");
            if let Some(task_id) = task_id {
                extensions.set("taskId", task_id.to_string());
            }
        });
    }
    async_graphql::Error::new(message)
}

/// Read post-write neighbors as well as pre-write neighbors before returning effects.
pub(crate) async fn load_task_property_effects(
    ctx: &Context<'_>,
    task_id: Uuid,
    mut ids: Vec<Uuid>,
) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
    let loader = dependency_loader(ctx)?;
    if let Some(current) = load_root(loader, task_id).await? {
        ids.extend(current.facts.blocker_ids);
        ids.extend(current.facts.dependent_ids);
    }
    ids.sort_unstable();
    ids.dedup();
    let states = load_states(loader, ids).await?;
    states_with_properties(ctx, states).await
}

/// Resolve one bounded viewer-scoped batch for task search results.
pub async fn load_task_dependency_batch(
    ctx: &Context<'_>,
    task_ids: Vec<ID>,
) -> async_graphql::Result<Vec<GraphqlTaskDependencyState>> {
    if task_ids.len() > 500 {
        return Err(async_graphql::Error::new(
            "At most 500 tasks can be loaded at once",
        ));
    }
    let ids = task_ids
        .into_iter()
        .map(|id| {
            Uuid::parse_str(id.as_str()).map_err(|_| async_graphql::Error::new("Invalid task ID"))
        })
        .collect::<async_graphql::Result<Vec<_>>>()?;
    let states = load_states(dependency_loader(ctx)?, ids).await?;
    states_with_properties(ctx, states).await
}

#[cfg(test)]
mod contention_test {
    #[test]
    fn wrapped_contention_report_has_retryable_code() {
        let report = rootcause::report!(properties_core::error::PropertiesErr::DependencyContended)
            .context("task property write failed");
        let error = super::task_property_error(report.into(), Some(uuid::Uuid::from_u128(1)));
        let extensions = error.extensions.unwrap();
        assert_eq!(
            extensions.get("code"),
            Some(&async_graphql::Value::from("DEPENDENCY_BUSY"))
        );
        assert_eq!(
            extensions.get("retryable"),
            Some(&async_graphql::Value::from(true))
        );
    }
}
