//! GraphQL query and mutation adapter for per-entity parent access inheritance overrides.

use std::{future::Future, pin::Pin, sync::Arc};

use async_graphql::{Context, ErrorExtensions, ID, Object, SimpleObject};
use entity_access::domain::{
    models::{
        AccessError, EntityAccessReceipt, EntityType, OwnerAccessLevel, RequiredPermission,
        ViewAccessLevel,
    },
    ports::EntityAccessService,
};
use entity_access_management::domain::{
    models::{AccessInheritanceState, EntityAccessManagementError},
    ports::AccessInheritanceService,
};
use graphql_common::require_authenticated_user;
use graphql_entity_mutation::EntityRefInput;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::Entity;
use uuid::Uuid;

/// Boxed future returned by the type-erased access-inheritance API.
type AccessInheritanceFuture<'a> =
    Pin<Box<dyn Future<Output = async_graphql::Result<GraphqlAccessInheritanceState>> + Send + 'a>>;

/// Parent-container access inheritance status for a filed entity.
#[derive(Debug, Clone, PartialEq, Eq, SimpleObject)]
#[graphql(name = "AccessInheritanceState")]
pub struct GraphqlAccessInheritanceState {
    /// Whether this entity currently inherits grants from its parent container chain.
    pub inherits_parent_access: bool,
    /// Immediate parent folder identifier, omitted when unfiled or not visible to the viewer.
    pub parent_container_id: Option<ID>,
    /// Immediate parent folder display name, omitted when unfiled or not visible to the viewer.
    pub parent_container_name: Option<String>,
    /// Linked project (initiative) identifier when the visible parent container backs a project.
    pub parent_initiative_id: Option<ID>,
}

impl From<AccessInheritanceState> for GraphqlAccessInheritanceState {
    fn from(value: AccessInheritanceState) -> Self {
        Self {
            inherits_parent_access: value.inherits_parent_access,
            parent_container_id: value.parent_container_id.map(|id| ID(id.to_string())),
            parent_container_name: value.parent_container_name,
            parent_initiative_id: value.parent_initiative_id.map(|id| ID(id.to_string())),
        }
    }
}

/// Capability-minting boundary for access-inheritance queries and mutations.
pub trait AccessInheritanceAuthorizer: Send + Sync + 'static {
    /// Verify the viewer's required permission on an entity.
    fn authorize<T: RequiredPermission>(
        &self,
        viewer: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send;
}

impl<A: EntityAccessService> AccessInheritanceAuthorizer for A {
    async fn authorize<T: RequiredPermission>(
        &self,
        viewer: &MacroUserIdStr<'static>,
        entity_id: &str,
        entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        self.generate_entity_access_receipt::<T>(viewer, None, entity_id, entity_type)
            .await
    }
}

/// Object-safe bridge between GraphQL resolvers and the access-inheritance domain service.
trait AccessInheritanceApi: Send + Sync {
    /// Read the inheritance state of an entity visible to `viewer`.
    fn get(
        &self,
        viewer: MacroUserIdStr<'static>,
        entity: Entity<'static>,
    ) -> AccessInheritanceFuture<'_>;

    /// Toggle parent-container inheritance on an entity owned by `viewer`.
    fn set(
        &self,
        viewer: MacroUserIdStr<'static>,
        entity: Entity<'static>,
        inherit_parent_access: bool,
    ) -> AccessInheritanceFuture<'_>;
}

/// Request-scoped access-inheritance capability attached to GraphQL execution context.
#[derive(Clone)]
pub struct AccessInheritanceGraphqlContext(Arc<dyn AccessInheritanceApi>);

impl AccessInheritanceGraphqlContext {
    /// Compose the concrete access-inheritance service with the entity-access authorizer.
    pub fn new<S: AccessInheritanceService, A: AccessInheritanceAuthorizer>(
        service: Arc<S>,
        access: Arc<A>,
    ) -> Self {
        Self(Arc::new(AccessInheritanceApiAdapter { service, access }))
    }
}

/// Concrete adapter enforcing entity access checks before invoking domain inheritance calls.
struct AccessInheritanceApiAdapter<S, A> {
    /// Domain service that reads and updates inheritance overrides.
    service: Arc<S>,
    /// Entity access authorizer for target entity and parent container visibility checks.
    access: Arc<A>,
}

impl<S: AccessInheritanceService, A: AccessInheritanceAuthorizer>
    AccessInheritanceApiAdapter<S, A>
{
    /// Redact parent container metadata when the viewer lacks read access to the parent folder.
    async fn filter_parent_visibility(
        &self,
        viewer: &MacroUserIdStr<'static>,
        mut state: AccessInheritanceState,
    ) -> GraphqlAccessInheritanceState {
        if let Some(parent_id) = state.parent_container_id {
            let can_view_parent = self
                .access
                .authorize::<ViewAccessLevel>(viewer, &parent_id.to_string(), EntityType::Project)
                .await
                .is_ok();
            if !can_view_parent {
                state.parent_container_id = None;
                state.parent_container_name = None;
                state.parent_initiative_id = None;
            }
        }
        state.into()
    }
}

impl<S: AccessInheritanceService, A: AccessInheritanceAuthorizer> AccessInheritanceApi
    for AccessInheritanceApiAdapter<S, A>
{
    fn get(
        &self,
        viewer: MacroUserIdStr<'static>,
        entity: Entity<'static>,
    ) -> AccessInheritanceFuture<'_> {
        Box::pin(async move {
            let entity_uuid = parse_entity_uuid(&entity.entity_id)?;
            self.access
                .authorize::<ViewAccessLevel>(&viewer, &entity.entity_id, entity.entity_type)
                .await
                .map_err(access_error)?;
            let state = self
                .service
                .get_access_inheritance(&entity_uuid, entity.entity_type)
                .await
                .map_err(domain_error)?;
            Ok(self.filter_parent_visibility(&viewer, state).await)
        })
    }

    fn set(
        &self,
        viewer: MacroUserIdStr<'static>,
        entity: Entity<'static>,
        inherit_parent_access: bool,
    ) -> AccessInheritanceFuture<'_> {
        Box::pin(async move {
            let entity_uuid = parse_entity_uuid(&entity.entity_id)?;
            self.access
                .authorize::<OwnerAccessLevel>(&viewer, &entity.entity_id, entity.entity_type)
                .await
                .map_err(access_error)?;
            let state = self
                .service
                .set_access_inheritance(&entity_uuid, entity.entity_type, inherit_parent_access)
                .await
                .map_err(domain_error)?;
            Ok(self.filter_parent_visibility(&viewer, state).await)
        })
    }
}

/// Parse an entity id string as a UUID for inheritance override storage.
fn parse_entity_uuid(raw: &str) -> async_graphql::Result<Uuid> {
    Uuid::parse_str(raw).map_err(|_| {
        async_graphql::Error::new("invalid entity id")
            .extend_with(|_, ext| ext.set("code", "INVALID_INPUT"))
    })
}

/// Convert an access-check failure into a stable GraphQL error code.
fn access_error(error: AccessError) -> async_graphql::Error {
    let code = match error {
        AccessError::Unauthorized | AccessError::UnauthorizedWithMessage(_) => "FORBIDDEN",
        AccessError::NotFound(_) => "NOT_FOUND",
        AccessError::BadRequest(_) => "INVALID_INPUT",
        AccessError::Unavailable(_) | AccessError::Internal(_) => "INTERNAL",
    };
    async_graphql::Error::new(error.to_string()).extend_with(|_, ext| ext.set("code", code))
}

/// Convert a domain inheritance error into a stable GraphQL error code.
fn domain_error(error: EntityAccessManagementError) -> async_graphql::Error {
    let code = match error {
        EntityAccessManagementError::UnsupportedEntityType(_)
        | EntityAccessManagementError::InvalidProjectMove => "INVALID_INPUT",
        EntityAccessManagementError::DatabaseError(ref inner) => {
            tracing::error!(error = ?inner, "access inheritance operation failed");
            "INTERNAL"
        }
    };
    async_graphql::Error::new(error.to_string()).extend_with(|_, ext| ext.set("code", code))
}

/// Resolve the viewer's read of an entity's parent-container access inheritance state.
pub async fn resolve_access_inheritance(
    ctx: &Context<'_>,
    viewer: MacroUserIdStr<'static>,
    entity: EntityRefInput,
) -> async_graphql::Result<GraphqlAccessInheritanceState> {
    let entity = entity.into_model()?;
    ctx.data::<AccessInheritanceGraphqlContext>()?
        .0
        .get(viewer, entity)
        .await
}

/// Mutation root for toggling parent-container access inheritance overrides.
#[derive(Default)]
pub struct AccessInheritanceMutationRoot;

#[Object]
impl AccessInheritanceMutationRoot {
    /// Enable or disable parent-container access inheritance for an entity owned by the viewer.
    ///
    /// Disabling inheritance removes grants inherited from parent folders/projects while preserving
    /// direct shares on the entity itself. Re-enabling inheritance restores ancestor grants.
    async fn set_entity_access_inheritance(
        &self,
        ctx: &Context<'_>,
        entity: EntityRefInput,
        inherit_parent_access: bool,
    ) -> async_graphql::Result<GraphqlAccessInheritanceState> {
        let viewer = require_authenticated_user(ctx)?;
        let entity = entity.into_model()?;
        ctx.data::<AccessInheritanceGraphqlContext>()?
            .0
            .set(viewer, entity, inherit_parent_access)
            .await
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use async_graphql::{EmptySubscription, Request, Schema};
    use entity_access::domain::models::{
        AccessLevel, Entity as AccessEntity, EntityAccessAuth, EntityPermission,
    };
    use std::collections::HashSet;
    use std::sync::Mutex;

    /// In-memory inheritance service stub recording toggle mutations.
    #[derive(Clone)]
    struct StubInheritanceService {
        /// Mutable inheritance state returned on read and updated on write.
        state: Arc<Mutex<AccessInheritanceState>>,
    }

    impl AccessInheritanceService for StubInheritanceService {
        async fn get_access_inheritance(
            &self,
            _entity_id: &Uuid,
            _entity_type: EntityType,
        ) -> Result<AccessInheritanceState, EntityAccessManagementError> {
            Ok(self.state.lock().expect("state lock").clone())
        }

        async fn set_access_inheritance(
            &self,
            _entity_id: &Uuid,
            _entity_type: EntityType,
            inherit_parent_access: bool,
        ) -> Result<AccessInheritanceState, EntityAccessManagementError> {
            let mut state = self.state.lock().expect("state lock");
            state.inherits_parent_access = inherit_parent_access;
            Ok(state.clone())
        }
    }

    /// Minimal authorizer granting fixed permission levels per `(entity_type, entity_id)`.
    #[derive(Clone, Default)]
    struct StubAuthorizer {
        /// Entities the viewer can read (view access).
        readable: HashSet<(EntityType, String)>,
        /// Entities the viewer owns.
        owned: HashSet<(EntityType, String)>,
    }

    impl AccessInheritanceAuthorizer for StubAuthorizer {
        async fn authorize<T: RequiredPermission>(
            &self,
            viewer: &MacroUserIdStr<'static>,
            entity_id: &str,
            entity_type: EntityType,
        ) -> Result<EntityAccessReceipt<T>, AccessError> {
            let key = (entity_type, entity_id.to_string());
            let level = if self.owned.contains(&key) {
                AccessLevel::Owner
            } else if self.readable.contains(&key) {
                AccessLevel::View
            } else {
                return Err(AccessError::Unauthorized);
            };
            EntityAccessReceipt::try_new(
                EntityAccessAuth::Authenticated(viewer.clone()),
                AccessEntity {
                    entity_id: entity_id.to_string(),
                    entity_type,
                },
                EntityPermission::AccessLevel {
                    access_level: level,
                },
            )
            .map_err(|_| AccessError::Unauthorized)
        }
    }

    /// Minimal query root hosting `accessInheritance`.
    struct TestQuery;

    #[Object]
    impl TestQuery {
        /// Read access inheritance for testing.
        async fn access_inheritance(
            &self,
            ctx: &Context<'_>,
            entity: EntityRefInput,
        ) -> async_graphql::Result<GraphqlAccessInheritanceState> {
            let viewer = require_authenticated_user(ctx)?;
            resolve_access_inheritance(ctx, viewer, entity).await
        }
    }

    #[tokio::test]
    async fn redacts_inaccessible_parent_and_enforces_owner_on_toggle() {
        let doc_id = Uuid::from_u128(0x10);
        let parent_id = Uuid::from_u128(0x20);
        let init_id = Uuid::from_u128(0x30);
        let viewer = MacroUserIdStr::try_from_email("viewer@example.com").unwrap();
        let state = AccessInheritanceState {
            inherits_parent_access: false,
            parent_container_id: Some(parent_id),
            parent_container_name: Some("Confidential".to_string()),
            parent_initiative_id: Some(init_id),
        };
        let service = Arc::new(StubInheritanceService {
            state: Arc::new(Mutex::new(state)),
        });

        // Viewer can read the document, but cannot read its parent container and does not own it.
        let mut viewer_access = StubAuthorizer::default();
        viewer_access
            .readable
            .insert((EntityType::Document, doc_id.to_string()));
        let schema =
            Schema::build(TestQuery, AccessInheritanceMutationRoot, EmptySubscription).finish();

        let query = format!(
            r#"{{ accessInheritance(entity: {{ type: DOCUMENT, id: "{doc_id}" }}) {{
                inheritsParentAccess parentContainerId parentContainerName parentInitiativeId
            }} }}"#
        );
        let read_res = schema
            .execute(Request::new(&query).data(viewer.clone()).data(
                AccessInheritanceGraphqlContext::new(
                    service.clone(),
                    Arc::new(viewer_access.clone()),
                ),
            ))
            .await;
        assert!(read_res.errors.is_empty(), "{:?}", read_res.errors);
        let json = read_res.data.into_json().unwrap();
        assert_eq!(json["accessInheritance"]["inheritsParentAccess"], false);
        assert!(json["accessInheritance"]["parentContainerId"].is_null());
        assert!(json["accessInheritance"]["parentContainerName"].is_null());
        assert!(json["accessInheritance"]["parentInitiativeId"].is_null());

        let mutation = format!(
            r#"mutation {{ setEntityAccessInheritance(
                entity: {{ type: DOCUMENT, id: "{doc_id}" }},
                inheritParentAccess: true
            ) {{ inheritsParentAccess parentContainerId parentContainerName parentInitiativeId }} }}"#
        );
        let denied = schema
            .execute(Request::new(&mutation).data(viewer.clone()).data(
                AccessInheritanceGraphqlContext::new(service.clone(), Arc::new(viewer_access)),
            ))
            .await;
        assert_eq!(denied.errors.len(), 1);
        assert_eq!(
            denied.errors[0]
                .extensions
                .as_ref()
                .and_then(|e| e.get("code")),
            Some(&async_graphql::Value::String("FORBIDDEN".to_string()))
        );

        // Owner who can also view the parent container succeeds and sees parent metadata.
        let mut owner_access = StubAuthorizer::default();
        owner_access
            .owned
            .insert((EntityType::Document, doc_id.to_string()));
        owner_access
            .readable
            .insert((EntityType::Project, parent_id.to_string()));
        let toggled = schema
            .execute(Request::new(&mutation).data(viewer).data(
                AccessInheritanceGraphqlContext::new(service, Arc::new(owner_access)),
            ))
            .await;
        assert!(toggled.errors.is_empty(), "{:?}", toggled.errors);
        let toggled_json = toggled.data.into_json().unwrap();
        assert_eq!(
            toggled_json["setEntityAccessInheritance"]["inheritsParentAccess"],
            true
        );
        assert_eq!(
            toggled_json["setEntityAccessInheritance"]["parentContainerId"],
            parent_id.to_string()
        );
        assert_eq!(
            toggled_json["setEntityAccessInheritance"]["parentContainerName"],
            "Confidential"
        );
        assert_eq!(
            toggled_json["setEntityAccessInheritance"]["parentInitiativeId"],
            init_id.to_string()
        );
    }
}
