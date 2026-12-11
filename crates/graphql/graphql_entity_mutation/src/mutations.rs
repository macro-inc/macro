use std::{
    borrow::Cow,
    collections::HashSet,
    marker::PhantomData,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_graphql::{
    Context, ContextSelectionSet, Enum, ErrorExtensions, ID, InputObject, MaybeUndefined, Object,
    OutputType, PathSegment, Positioned, Request, ServerError, ServerResult, SimpleObject, Union,
    Value,
    extensions::{Extension, ExtensionContext, ExtensionFactory, NextPrepareRequest},
    parser::types::Field,
    registry::Registry,
};
use entity_kind::Entity;
use entity_mutation_core::{
    DuplicateEntityRequest, EntityMutationActor, EntityMutationEffect, EntityMutationErrorCode,
    EntityMutationService, EntityMutationSuccess, MoveEntityRequest, MutateEntitiesResult,
    RenameEntityRequest, UpdateEntitySharePolicyRequest,
};
use graphql_common::GraphqlEntityType;
use graphql_permission::GraphqlEntityAccessLevel;
use graphql_soup::{PrimarySoupItemLoader, SoupEntityEdges, SoupPatch};
use permissions_types::share_permission::{
    LinkShare, UpdateSharePermissionRequestV2,
    channel_share_permission::{UpdateChannelSharePermission, UpdateOperation},
};

#[cfg(test)]
mod test;

/// GraphQL presentation inputs and their domain conversions.
mod appearance;
pub use appearance::SetEntityAppearanceInput;

/// Maximum number of independent entities accepted by a standard batch mutation.
const MAX_ENTITY_MUTATION_BATCH: usize = 100;

/// Caps folder-copy roots across the fields of one GraphQL operation.
pub struct FolderCopyRequestLimit;

/// Tracks the one heavy folder root allowed in this operation.
#[derive(Default)]
struct FolderCopyBudget(AtomicBool);

impl ExtensionFactory for FolderCopyRequestLimit {
    fn create(&self) -> Arc<dyn Extension> {
        Arc::new(Self)
    }
}

#[async_graphql::async_trait::async_trait]
impl Extension for FolderCopyRequestLimit {
    async fn prepare_request(
        &self,
        ctx: &ExtensionContext<'_>,
        request: Request,
        next: NextPrepareRequest<'_>,
    ) -> ServerResult<Request> {
        next.run(ctx, request.data(FolderCopyBudget::default()))
            .await
    }
}

/// Build a GraphQL input error with the stable client-visible error code.
fn invalid_request(message: impl Into<String>) -> async_graphql::Error {
    async_graphql::Error::new(message.into()).extend_with(|_, extensions| {
        extensions.set("code", "INVALID_INPUT");
    })
}

/// Validate a standard mutation batch for size and duplicate entity references.
fn validate_batch(
    operation: &str,
    refs: impl IntoIterator<Item = (GraphqlEntityType, String)>,
) -> async_graphql::Result<()> {
    validate_batch_with_limit(operation, refs, MAX_ENTITY_MUTATION_BATCH)
}

/// Validate a mutation batch using a capability-specific size limit.
fn validate_batch_with_limit(
    operation: &str,
    refs: impl IntoIterator<Item = (GraphqlEntityType, String)>,
    max_entities: usize,
) -> async_graphql::Result<()> {
    let refs = refs.into_iter().collect::<Vec<_>>();
    if refs.len() > max_entities {
        return Err(invalid_request(format!(
            "{operation} accepts at most {max_entities} entities"
        )));
    }

    let mut seen = HashSet::with_capacity(refs.len());
    if let Some((entity_type, entity_id)) = refs.into_iter().find(|key| !seen.insert(key.clone())) {
        let entity_type = entity_type.into_model()?;
        return Err(invalid_request(format!(
            "{operation} contains duplicate entity {entity_type}:{entity_id}"
        )));
    }
    Ok(())
}

/// Convert a GraphQL entity reference into its duplicate-detection key.
fn entity_input_key(entity: &EntityRefInput) -> (GraphqlEntityType, String) {
    (entity.entity_type, entity.id.0.clone())
}

/// Root GraphQL mutation object for capability-oriented entity mutations.
pub struct EntityMutationRoot<S, E> {
    /// Associates the GraphQL adapter with its domain service and Soup edges.
    _service: PhantomData<fn() -> (S, E)>,
}

impl<S, E> EntityMutationRoot<S, E> {
    /// Construct the entity mutation root.
    pub fn new() -> Self {
        Self {
            _service: PhantomData,
        }
    }
}

impl<S, E> Default for EntityMutationRoot<S, E> {
    fn default() -> Self {
        Self::new()
    }
}

/// Canonical entity reference accepted by unified mutations.
#[derive(Clone, InputObject)]
pub struct EntityRefInput {
    /// Entity kind.
    #[graphql(name = "type")]
    pub entity_type: GraphqlEntityType,
    /// Entity identifier in that kind's canonical namespace.
    pub id: ID,
}

impl EntityRefInput {
    /// Convert this GraphQL reference into the canonical entity model.
    pub fn into_model(self) -> async_graphql::Result<Entity<'static>> {
        Ok(self.entity_type.into_model()?.with_entity_string(self.id.0))
    }
}

/// One entity rename in a batch.
#[derive(InputObject)]
pub struct RenameEntityInput {
    /// Entity to rename.
    pub entity: EntityRefInput,
    /// New user-visible display name.
    pub display_name: String,
}

impl RenameEntityInput {
    /// Convert this GraphQL input into a domain rename request.
    pub fn into_model(self) -> async_graphql::Result<RenameEntityRequest> {
        Ok(RenameEntityRequest {
            entity: self.entity.into_model()?,
            display_name: self.display_name,
        })
    }
}

/// One entity move in a batch.
#[derive(InputObject)]
pub struct MoveEntityInput {
    /// Entity to move.
    pub entity: EntityRefInput,
    /// Destination project id. Omit or pass null to move to the root.
    pub project_id: Option<ID>,
}

impl MoveEntityInput {
    /// Convert this GraphQL input into a domain move request.
    pub fn into_model(self) -> async_graphql::Result<MoveEntityRequest> {
        Ok(MoveEntityRequest {
            entity: self.entity.into_model()?,
            project_id: self.project_id.map(|id| id.0),
        })
    }
}

/// One entity duplication in a batch.
#[derive(InputObject)]
pub struct DuplicateEntityInput {
    /// Source entity to duplicate.
    pub entity: EntityRefInput,
    /// Optional display name for the new entity.
    pub display_name: Option<String>,
}

impl DuplicateEntityInput {
    /// Convert this GraphQL input into a domain duplication request.
    pub fn into_model(self) -> async_graphql::Result<DuplicateEntityRequest> {
        Ok(DuplicateEntityRequest {
            entity: self.entity.into_model()?,
            display_name: self.display_name,
        })
    }
}

/// Operation applied to one channel share-policy entry.
#[derive(Clone, Copy, Enum, Eq, PartialEq)]
pub enum GraphqlSharePolicyOperation {
    /// Add an entry.
    Add,
    /// Remove an entry.
    Remove,
    /// Replace an existing entry.
    Replace,
}

impl GraphqlSharePolicyOperation {
    /// Convert this GraphQL operation into the permissions-domain model.
    pub fn into_model(self) -> UpdateOperation {
        match self {
            Self::Add => UpdateOperation::Add,
            Self::Remove => UpdateOperation::Remove,
            Self::Replace => UpdateOperation::Replace,
        }
    }
}

/// Channel-specific entry inside the otherwise common share-policy model.
#[derive(InputObject)]
pub struct ChannelSharePolicyInput {
    /// Requested change.
    pub operation: GraphqlSharePolicyOperation,
    /// Channel receiving or losing access.
    pub channel_id: ID,
    /// Access level for add/replace operations.
    pub access_level: Option<GraphqlEntityAccessLevel>,
}

impl ChannelSharePolicyInput {
    /// Convert this GraphQL input into a channel share-permission update.
    pub fn into_model(self) -> UpdateChannelSharePermission {
        UpdateChannelSharePermission {
            operation: self.operation.into_model(),
            channel_id: self.channel_id.0,
            access_level: self.access_level.map(GraphqlEntityAccessLevel::into_model),
        }
    }
}

/// Audience allowed to access an entity through its share link.
#[derive(Clone, Copy, Enum, Eq, PartialEq)]
pub enum GraphqlLinkShare {
    /// Anyone with the link can access the entity.
    Public,
    /// Members of the owner's team with the link can access the entity.
    Team,
}

impl GraphqlLinkShare {
    /// Convert this GraphQL audience into the permissions-domain model.
    pub fn into_model(self) -> LinkShare {
        match self {
            Self::Public => LinkShare::Public,
            Self::Team => LinkShare::Team,
        }
    }
}

/// Shared link, explicit team, and channel share-policy update.
#[derive(InputObject)]
pub struct EntitySharePolicyInput {
    /// Link-sharing audience. Omit to leave unchanged or pass null to disable link sharing.
    pub link_share: MaybeUndefined<GraphqlLinkShare>,
    /// Link access level. Omit to leave unchanged or pass null to reset it to the default level
    /// when a link share exists.
    pub link_share_access_level: MaybeUndefined<GraphqlEntityAccessLevel>,
    /// Explicit team access level. Omit to leave unchanged or pass null to disable team sharing,
    /// independently of link sharing. Only the actual owner may change this setting;
    /// enabling it requires the owner to belong to a team. OWNER is not an allowed level.
    pub team_share_access_level: MaybeUndefined<GraphqlEntityAccessLevel>,
    /// Channel access entries to add, remove, or replace.
    pub channel_share_permissions: Option<Vec<ChannelSharePolicyInput>>,
}

impl EntitySharePolicyInput {
    /// Convert this GraphQL input into a shared permission update.
    pub fn into_model(self) -> UpdateSharePermissionRequestV2 {
        UpdateSharePermissionRequestV2 {
            link_share: self
                .link_share
                .map_value(GraphqlLinkShare::into_model)
                .into(),
            link_share_access_level: self
                .link_share_access_level
                .map_value(GraphqlEntityAccessLevel::into_model)
                .into(),
            team_share_access_level: self
                .team_share_access_level
                .map_value(GraphqlEntityAccessLevel::into_model)
                .into(),
            channel_share_permissions: self.channel_share_permissions.map(|entries| {
                entries
                    .into_iter()
                    .map(ChannelSharePolicyInput::into_model)
                    .collect()
            }),
        }
    }
}

/// One share-policy update in a batch.
#[derive(InputObject)]
pub struct UpdateEntitySharePolicyInput {
    /// Entity whose share policy should change.
    pub entity: EntityRefInput,
    /// New link, explicit team, and channel policy values.
    pub policy: EntitySharePolicyInput,
}

impl UpdateEntitySharePolicyInput {
    /// Convert this GraphQL input into a domain share-policy request.
    pub fn into_model(self) -> async_graphql::Result<UpdateEntitySharePolicyRequest> {
        Ok(UpdateEntitySharePolicyRequest {
            entity: self.entity.into_model()?,
            policy: self.policy.into_model(),
        })
    }
}

/// Validate conditional fields required by link and channel share updates.
fn validate_share_policy_inputs(
    inputs: &[UpdateEntitySharePolicyInput],
) -> async_graphql::Result<()> {
    for input in inputs {
        if input.policy.link_share.is_value() && !input.policy.link_share_access_level.is_value() {
            return Err(invalid_request(
                "linkShareAccessLevel is required when link sharing is enabled",
            ));
        }
        if let Some(entries) = &input.policy.channel_share_permissions {
            for entry in entries {
                if matches!(
                    entry.operation,
                    GraphqlSharePolicyOperation::Add | GraphqlSharePolicyOperation::Replace
                ) && entry.access_level.is_none()
                {
                    return Err(invalid_request(
                        "accessLevel is required for ADD and REPLACE channel share operations",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Stable machine-readable mutation error code.
#[derive(Clone, Copy, Debug, Enum, Eq, PartialEq)]
pub enum GraphqlEntityMutationErrorCode {
    /// Operation is unavailable for the requested entity kind.
    UnsupportedOperation,
    /// Input violates a domain constraint.
    InvalidInput,
    /// Actor lacks the required capability.
    Forbidden,
    /// Entity was not found.
    NotFound,
    /// Mutation conflicts with current state.
    Conflict,
    /// Internal failure.
    Internal,
}

impl GraphqlEntityMutationErrorCode {
    /// Construct a GraphQL error code from the entity-mutation domain model.
    pub fn new(value: EntityMutationErrorCode) -> Self {
        match value {
            EntityMutationErrorCode::UnsupportedOperation(_) => Self::UnsupportedOperation,
            EntityMutationErrorCode::InvalidInput(_) => Self::InvalidInput,
            EntityMutationErrorCode::Forbidden(_) => Self::Forbidden,
            EntityMutationErrorCode::NotFound(_) => Self::NotFound,
            EntityMutationErrorCode::Conflict(_) => Self::Conflict,
            EntityMutationErrorCode::Internal(_) => Self::Internal,
        }
    }
}

/// User-safe per-entity mutation error.
#[derive(SimpleObject)]
pub struct GraphqlEntityMutationError {
    /// Machine-readable error category.
    pub code: GraphqlEntityMutationErrorCode,
    /// User-safe explanation.
    pub message: String,
}

/// Successful result for one requested entity mutation.
pub struct GraphqlMutationSuccess<E> {
    /// Ordered domain effects rendered through the shared Soup patch contract.
    effects: Vec<EntityMutationEffect>,
    /// Report a missing changed row so the client reads its lists again
    /// (moves, copies and appearance saves).
    require_effect_rows: bool,
    /// Associates the result with the composed Soup edge object.
    edges: PhantomData<E>,
}

impl<E> GraphqlMutationSuccess<E> {
    /// Construct a successful result whose unavailable rows may be omitted.
    fn new(effects: Vec<EntityMutationEffect>) -> Self {
        Self {
            effects,
            require_effect_rows: false,
            edges: PhantomData,
        }
    }
}

/// A failure selecting fields on a post-commit row must also leave the write
/// outcome intact, and only that row out. Expose the ordinary GraphQL list
/// type for these effects.
struct CommittedEffects<T>(Vec<T>);

impl<T: OutputType> OutputType for CommittedEffects<T> {
    fn type_name() -> Cow<'static, str> {
        Vec::<T>::type_name()
    }

    fn create_type_info(registry: &mut Registry) -> String {
        Vec::<T>::create_type_info(registry)
    }

    async fn resolve(
        &self,
        ctx: &ContextSelectionSet<'_>,
        field: &Positioned<Field>,
    ) -> ServerResult<Value> {
        // Each row resolves on its own. A field that fails inside a row is
        // recorded at its path and nulled, which would leave a null where the
        // schema promises a value, so any row with an error under it is left
        // out while its siblings, deletions included, stay.
        let rows = async_graphql::futures_util::future::join_all(self.0.iter().enumerate().map(
            |(index, row)| async move {
                let ctx = ctx.with_index(index);
                OutputType::resolve(row, &ctx, field)
                    .await
                    .map_err(|error| ctx.set_error_path(error))
            },
        ))
        .await;
        let mut resolved = Vec::with_capacity(rows.len());
        for row in rows {
            match row {
                Ok(value) => resolved.push(Some(value)),
                Err(error) => {
                    ctx.add_error(error);
                    resolved.push(None);
                }
            }
        }
        let failed = failed_rows(ctx);
        Ok(Value::List(
            resolved
                .into_iter()
                .enumerate()
                .filter(|(index, _)| !failed.contains(index))
                .filter_map(|(_, value)| value)
                .collect(),
        ))
    }
}

/// The indexes of this list's rows that have an error recorded under them.
fn failed_rows(ctx: &ContextSelectionSet<'_>) -> HashSet<usize> {
    let list = ctx
        .set_error_path(ServerError::new(String::new(), None))
        .path;
    let errors = match ctx.query_env.errors.lock() {
        Ok(errors) => errors,
        Err(poisoned) => poisoned.into_inner(),
    };
    errors
        .iter()
        .filter_map(
            |error| match error.path.strip_prefix(list.as_slice())?.first()? {
                PathSegment::Index(index) => Some(*index),
                PathSegment::Field(_) => None,
            },
        )
        .collect()
}

/// Successful result for one requested entity mutation.
#[Object]
impl<E: SoupEntityEdges> GraphqlMutationSuccess<E> {
    /// Ordered normalized-cache effects produced by the mutation.
    async fn effects(
        &self,
        ctx: &Context<'_>,
    ) -> async_graphql::Result<CommittedEffects<SoupPatch<E>>> {
        let user_id = mutation_actor(ctx)?.user_id;
        // The rows a write just committed, which a replica may not have
        // replayed yet: a replica read would return the old row or none.
        let loader = ctx
            .data_opt::<PrimarySoupItemLoader>()
            .map(PrimarySoupItemLoader::loader);
        let patches =
            async_graphql::futures_util::future::join_all(self.effects.iter().map(|effect| {
                let user_id = user_id.clone();
                async move {
                    match effect {
                        EntityMutationEffect::Updated(entity) => {
                            SoupPatch::hydrate_updated(user_id, entity.clone(), loader).await
                        }
                        EntityMutationEffect::Deleted(entity) => {
                            SoupPatch::deleted(entity.clone()).map(Some)
                        }
                    }
                }
            }))
            .await;
        let mut rendered = Vec::new();
        for patch in patches {
            let error = match patch {
                Ok(Some(patch)) => {
                    rendered.push(patch);
                    continue;
                }
                Ok(None) if self.require_effect_rows => {
                    async_graphql::Error::new("A changed entity could not be read back")
                }
                Ok(None) => continue,
                Err(error) => error,
            };
            // Preserve the committed outcome and every readable sibling.
            ctx.add_error(ctx.set_error_path(error.into_server_error(ctx.item.pos)));
        }
        Ok(CommittedEffects(rendered))
    }
}

/// User-safe failure for one requested entity mutation.
pub struct GraphqlMutationError(
    /// Stable domain error category for the failed mutation.
    EntityMutationErrorCode,
);

impl GraphqlMutationError {
    /// Keep the batch result and single-write GraphQL error wording consistent.
    fn user_message(&self) -> &'static str {
        match self.0 {
            EntityMutationErrorCode::UnsupportedOperation(_) => {
                "Operation is not supported for this entity"
            }
            EntityMutationErrorCode::InvalidInput(_) => "invalid entity mutation input",
            EntityMutationErrorCode::Forbidden(_) => "insufficient permission for entity mutation",
            EntityMutationErrorCode::NotFound(_) => "entity could not be found",
            EntityMutationErrorCode::Conflict(_) => {
                "entity mutation conflicts with current entity state"
            }
            EntityMutationErrorCode::Internal(_) => "An internal error occurred",
        }
    }
}

/// User-safe failure for one requested entity mutation.
#[Object]
impl GraphqlMutationError {
    /// Stable machine-readable error category.
    async fn error_code(&self) -> GraphqlEntityMutationErrorCode {
        GraphqlEntityMutationErrorCode::new(self.0)
    }

    /// User-safe explanation of the failure.
    async fn message(&self) -> &'static str {
        self.user_message()
    }
}

/// Result for one requested entity in a batch.
#[derive(Union)]
pub enum GraphqlEntityMutationResult<E: SoupEntityEdges> {
    /// The request succeeded.
    Success(GraphqlMutationSuccess<E>),
    /// The request failed.
    Error(GraphqlMutationError),
}

impl<E: SoupEntityEdges> GraphqlEntityMutationResult<E> {
    /// Construct a successful result that refreshes one entity's Soup record.
    pub fn from_updated_entity(entity: Entity<'static>) -> Self {
        Self::from_updated_entities([entity])
    }

    /// Construct a successful result that refreshes the affected Soup records.
    pub fn from_updated_entities(entities: impl IntoIterator<Item = Entity<'static>>) -> Self {
        Self::from_updated_and_deleted_entities(entities, [])
    }

    /// Construct a successful result with tombstones followed by refreshed records.
    pub fn from_updated_and_deleted_entities(
        updated: impl IntoIterator<Item = Entity<'static>>,
        deleted: impl IntoIterator<Item = Entity<'static>>,
    ) -> Self {
        Self::Success(GraphqlMutationSuccess {
            effects: deleted
                .into_iter()
                .map(EntityMutationEffect::deleted)
                .chain(updated.into_iter().map(EntityMutationEffect::updated))
                .collect(),
            require_effect_rows: false,
            edges: PhantomData,
        })
    }

    /// Construct a failed result from a domain-classified error.
    pub fn from_error_code(error: EntityMutationErrorCode) -> Self {
        Self::Error(GraphqlMutationError(error))
    }

    /// Convert a borrowed domain mutation outcome into its GraphQL union variant.
    fn new(
        x: Result<&EntityMutationSuccess, &EntityMutationErrorCode>,
        require_effect_rows: bool,
    ) -> Self {
        match x {
            Ok(result) => Self::Success(GraphqlMutationSuccess {
                effects: result.effects.clone(),
                require_effect_rows,
                edges: PhantomData,
            }),
            Err(error) => Self::Error(GraphqlMutationError(*error)),
        }
    }
}

/// Batch mutation payload. Results preserve input order and allow partial
/// success across independently stored entity kinds.
pub struct EntityMutationPayload<E> {
    /// Per-input mutation outcomes.
    results: Vec<MutateEntitiesResult>,
    /// Missing move and copy rows trigger cache recovery.
    require_effect_rows: bool,
    /// Associates the payload with the composed Soup edge object.
    edges: PhantomData<E>,
}

impl<E> EntityMutationPayload<E> {
    /// Construct a batch payload from ordered domain mutation outcomes.
    ///
    /// Per-item failures are successful GraphQL responses, so the resolver
    /// span records them for the batch.
    fn new(results: Vec<MutateEntitiesResult>) -> Self {
        let span = tracing::Span::current();
        let mut failures = results.iter().filter_map(|result| result.as_ref().err());
        if let Some(first) = failures.next() {
            span.record("entity_mutation.failed_count", failures.count() + 1);
            span.record(
                "entity_mutation.error_code",
                tracing::field::debug(GraphqlEntityMutationErrorCode::new(*first)),
            );
        } else {
            span.record("entity_mutation.failed_count", 0);
        }
        EntityMutationPayload {
            results,
            require_effect_rows: false,
            edges: PhantomData,
        }
    }

    /// Signal list recovery when an affected row is missing from the reply.
    fn with_required_effect_rows(mut self) -> Self {
        self.require_effect_rows = true;
        self
    }
}

/// Results for a batch mutation, preserving the input order.
#[Object]
impl<E: SoupEntityEdges> EntityMutationPayload<E> {
    /// Per-input mutation outcomes.
    async fn results(&self) -> Vec<GraphqlEntityMutationResult<E>> {
        self.results
            .iter()
            .map(Result::as_ref)
            .map(|result| GraphqlEntityMutationResult::new(result, self.require_effect_rows))
            .collect()
    }
}

/// Extract the domain mutation port installed in the request context.
fn mutation_service<'ctx, S: EntityMutationService>(
    ctx: &'ctx Context<'_>,
) -> async_graphql::Result<&'ctx Arc<S>> {
    ctx.data::<Arc<S>>()
}

/// Extract the authenticated actor installed in the request context.
fn mutation_actor(ctx: &Context<'_>) -> async_graphql::Result<EntityMutationActor> {
    Ok(ctx.data::<EntityMutationActor>()?.clone())
}

/// What an account manager is told when it asks for something revoking it
/// would not undo: a public link, or a permanent delete.
pub const ACCOUNT_MANAGER_REFUSAL: &str = "An account manager cannot do this for the account: it would outlast the manager's access or can't be undone. Ask the account holder to do it.";

/// Refuses the request when an account manager's credential sent it.
fn refuse_account_manager(actor: &EntityMutationActor) -> async_graphql::Result<()> {
    if actor.account_manager {
        return Err(async_graphql::Error::new(ACCOUNT_MANAGER_REFUSAL)
            .extend_with(|_, extensions| extensions.set("code", "FORBIDDEN")));
    }
    Ok(())
}

#[Object]
impl<S: EntityMutationService, E: SoupEntityEdges> EntityMutationRoot<S, E> {
    /// Replace a document or initiative's icon and color overrides.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn set_entity_appearance(
        &self,
        ctx: &Context<'_>,
        input: SetEntityAppearanceInput,
    ) -> async_graphql::Result<GraphqlMutationSuccess<E>> {
        let (entity, appearance) = input.into_model()?;
        let result = mutation_service::<S>(ctx)?
            .set_appearance(mutation_actor(ctx)?, entity, appearance)
            .await;
        let span = tracing::Span::current();
        match result {
            Ok(result) => {
                span.record("entity_mutation.failed_count", 0);
                Ok(GraphqlMutationSuccess {
                    require_effect_rows: true,
                    ..GraphqlMutationSuccess::new(result.effects)
                })
            }
            Err(error) => {
                let code = GraphqlEntityMutationErrorCode::new(error);
                span.record("entity_mutation.failed_count", 1);
                span.record("entity_mutation.error_code", tracing::field::debug(code));
                // This single write failed. The durable queue needs a GraphQL
                // error to distinguish rollback from a committed write.
                Err(
                    async_graphql::Error::new(GraphqlMutationError(error).user_message())
                        .extend_with(|_, extensions| {
                            extensions.set("code", async_graphql::resolver_utils::enum_value(code));
                        }),
                )
            }
        }
    }

    /// Rename heterogeneous entities in one request.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = inputs.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn rename_entities(
        &self,
        ctx: &Context<'_>,
        inputs: Vec<RenameEntityInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch(
            "renameEntities",
            inputs.iter().map(|input| entity_input_key(&input.entity)),
        )?;
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .rename_entities(
                    mutation_actor(ctx)?,
                    inputs
                        .into_iter()
                        .map(RenameEntityInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        ))
    }

    /// Move heterogeneous entities to a project or to the root.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = inputs.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn move_entities(
        &self,
        ctx: &Context<'_>,
        inputs: Vec<MoveEntityInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch(
            "moveEntities",
            inputs.iter().map(|input| entity_input_key(&input.entity)),
        )?;
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .move_entities(
                    mutation_actor(ctx)?,
                    inputs
                        .into_iter()
                        .map(MoveEntityInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        )
        .with_required_effect_rows())
    }

    /// Update link, explicit team, and channel share policies across supported entity kinds.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = inputs.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn update_entity_share_policies(
        &self,
        ctx: &Context<'_>,
        inputs: Vec<UpdateEntitySharePolicyInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch(
            "updateEntitySharePolicies",
            inputs.iter().map(|input| entity_input_key(&input.entity)),
        )?;
        validate_share_policy_inputs(&inputs)?;
        let actor = mutation_actor(ctx)?;
        let requests = inputs
            .into_iter()
            .map(UpdateEntitySharePolicyInput::into_model)
            .collect::<async_graphql::Result<Vec<_>>>()?;
        // A public link outlasts an account manager's access and reaches
        // anybody.
        if requests
            .iter()
            .any(|request| request.policy.opens_public_link())
        {
            refuse_account_manager(&actor)?;
        }
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .update_share_policies(actor, requests)
                .await,
        ))
    }

    /// Soft-delete entities with a reversible trash lifecycle.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = entities.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn trash_entities(
        &self,
        ctx: &Context<'_>,
        entities: Vec<EntityRefInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch("trashEntities", entities.iter().map(entity_input_key))?;
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .trash_entities(
                    mutation_actor(ctx)?,
                    entities
                        .into_iter()
                        .map(EntityRefInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        ))
    }

    /// Restore reversibly deleted entities.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = entities.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn restore_entities(
        &self,
        ctx: &Context<'_>,
        entities: Vec<EntityRefInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch("restoreEntities", entities.iter().map(entity_input_key))?;
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .restore_entities(
                    mutation_actor(ctx)?,
                    entities
                        .into_iter()
                        .map(EntityRefInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        ))
    }

    /// Irreversibly delete entities.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = entities.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn delete_entities_permanently(
        &self,
        ctx: &Context<'_>,
        entities: Vec<EntityRefInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch(
            "deleteEntitiesPermanently",
            entities.iter().map(entity_input_key),
        )?;
        let actor = mutation_actor(ctx)?;
        refuse_account_manager(&actor)?;
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .delete_entities_permanently(
                    actor,
                    entities
                        .into_iter()
                        .map(EntityRefInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        ))
    }

    /// Duplicate supported entities.
    #[tracing::instrument(
        skip_all,
        err(Debug),
        fields(
            entity_mutation.count = inputs.len(),
            entity_mutation.failed_count = tracing::field::Empty,
            entity_mutation.error_code = tracing::field::Empty,
        )
    )]
    async fn duplicate_entities(
        &self,
        ctx: &Context<'_>,
        inputs: Vec<DuplicateEntityInput>,
    ) -> async_graphql::Result<EntityMutationPayload<E>> {
        validate_batch(
            "duplicateEntities",
            inputs.iter().map(|input| entity_input_key(&input.entity)),
        )?;
        // One root can yield 100 descendants. Cap roots independently of
        // the leaf batch size so one response cannot hydrate many trees.
        let roots = inputs
            .iter()
            .filter(|input| input.entity.entity_type == GraphqlEntityType::Project)
            .take(2)
            .count();
        if roots > 1
            || (roots == 1
                && ctx
                    .data_opt::<FolderCopyBudget>()
                    .is_some_and(|budget| budget.0.swap(true, Ordering::Relaxed)))
        {
            // Other fields in this operation may already have committed.
            // Preserve their results by returning typed rejections for this field.
            let message = "duplicateEntities accepts at most one folder per request";
            let error = EntityMutationErrorCode::invalid(rootcause::report!(message));
            return Ok(EntityMutationPayload::new(vec![Err(error); inputs.len()]));
        }
        Ok(EntityMutationPayload::new(
            mutation_service::<S>(ctx)?
                .duplicate_entities(
                    mutation_actor(ctx)?,
                    inputs
                        .into_iter()
                        .map(DuplicateEntityInput::into_model)
                        .collect::<async_graphql::Result<_>>()?,
                )
                .await,
        )
        .with_required_effect_rows())
    }
}
