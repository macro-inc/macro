use super::*;
mod reads;
use activity_outbound::pg_activity_repo::PgActivityRepo;
use ai_toolset::{AsyncTool, RequestContext, ServiceContext};
use entity_access_outbound::PgAccessRepository;
use macro_event_broker_core::MacroEvent;
use project_core::{
    events::{InitiativeEventPublisher, InitiativeMacroEvent, InitiativeTopicEvent},
    history::InitiativeHistory,
    reads::InitiativePropertySnapshot,
    resources::{InitiativeResources, ResourceFuture},
    service::InitiativeServiceImpl,
};
use project_inbound::toolset::{InitiativeToolContext, UpdateInitiativeSharing};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessAuth, entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::ViewAccessLevel,
    entity_access_core::service::EntityAccessServiceImpl,
};

#[derive(Debug)]
struct UnusedProperties;

impl InitiativeResources for UnusedProperties {
    fn initial_property_values(
        &self,
        _: MacroUserIdStr<'static>,
        _: InitiativeId,
        _: Vec<uuid::Uuid>,
    ) -> ResourceFuture<
        '_,
        HashMap<uuid::Uuid, properties_types::service::property_value::PropertyValue>,
    > {
        panic!("unexpected import property verification")
    }
    fn initialize(&self, _: InitiativeId) -> ResourceFuture<'_, ()> {
        panic!("unexpected property initialization")
    }
    fn set_initial_properties(
        &self,
        _: MacroUserIdStr<'static>,
        _: InitiativeId,
        _: Vec<project_core::models::InitialPropertyValue>,
    ) -> ResourceFuture<'_, ()> {
        panic!("unexpected initial properties")
    }
    fn purge(&self, _: EntityAccessReceipt<EditAccessLevel>) -> ResourceFuture<'_, ()> {
        panic!("unexpected property deletion")
    }
    fn audience(
        &self,
        _id: InitiativeId,
    ) -> ResourceFuture<'_, Vec<macro_user_id::user_id::MacroUserIdStr<'static>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn project_tasks(&self, _: InitiativeId) -> ResourceFuture<'_, Vec<String>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn view(
        &self,
        _: EntityAccessAuth,
        _: Entity,
    ) -> ResourceFuture<'_, Option<EntityAccessReceipt<ViewAccessLevel>>> {
        panic!("unexpected child lookup")
    }
    fn properties(
        &self,
        _: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> ResourceFuture<'_, HashMap<String, InitiativePropertySnapshot>> {
        panic!("unexpected property read")
    }
}

#[derive(Default)]
struct Events(Mutex<Vec<InitiativeTopicEvent>>);

impl InitiativeEventPublisher for Events {
    fn publish(&self, event: InitiativeMacroEvent) -> ResourceFuture<'_, ()> {
        Box::pin(async move {
            self.0.lock().unwrap().push(event.event().event.clone());
            Ok(())
        })
    }
}

type Context = InitiativeToolContext<
    InitiativeServiceImpl<PgInitiativeRepo, EmptyDescription>,
    EntityAccessServiceImpl<PgAccessRepository>,
    PgActivityRepo,
>;

fn context(pool: PgPool, events: Arc<Events>) -> Context {
    context_with_resources(pool, events, Arc::new(UnusedProperties))
}

fn context_with_resources(
    pool: PgPool,
    events: Arc<Events>,
    resources: Arc<dyn InitiativeResources>,
) -> Context {
    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    // ReadInitiative reads the description; these projects have none.
    let surfaces = EmptyDescription;
    Context {
        service: Arc::new(
            InitiativeServiceImpl::new(repo(pool.clone()), surfaces, resources.clone())
                .with_event_publisher(events),
        ),
        history: Arc::new(InitiativeHistory::new(
            PgActivityRepo::new(pool),
            access.clone(),
            Arc::new(activity_core::property_visibility::NoActivityPropertyVisibility),
        )),
        access,
        resources,
        actor: bot_id::MACRO_AI_BOT_ID,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sharing_tool_checks_actual_ownership_under_delegated_bot_receipt(
    pool: PgPool,
) -> anyhow::Result<()> {
    for id in [OWNER, MEMBER] {
        insert_user(&pool, id).await?;
    }
    let repo = repo(pool.clone());
    let project = repo
        .create(
            create_args(OWNER, "Launch", &[MEMBER]),
            share_off(),
            TeamShareCreation::Unshared,
        )
        .await?;
    let context = context(pool, Arc::new(Events::default()));
    let tool: UpdateInitiativeSharing = serde_json::from_value(
        serde_json::json!({"initiativeId": project.id.as_uuid(), "linkScope": "public", "linkAccess": "view"}),
    )?;
    let denied = tool
        .call(
            ServiceContext(context.clone()),
            RequestContext::new(user(MEMBER)),
        )
        .await;
    assert!(denied.is_err());
    assert!(
        repo.get_detail(project.id)
            .await?
            .unwrap()
            .share_permission
            .link_share
            .is_none()
    );
    let shared = tool
        .call(ServiceContext(context), RequestContext::new(user(OWNER)))
        .await
        .map_err(|error| error.internal_error)?;
    assert_eq!(shared.link_scope.as_deref(), Some("PUBLIC"));
    assert_eq!(shared.access, "owner");
    Ok(())
}
