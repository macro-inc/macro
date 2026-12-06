//! Composition of project workflows from owning domain ports and adapters.

use super::*;
use {
    collab_surface_outbound::PgCollabSurfaceService,
    collab_surface_outbound::pg_collab_surface_service,
};
use {
    project_core::history::InitiativeHistory, project_core::resources::InitiativeResources,
    project_core::service::InitiativeServiceImpl, project_inbound::toolset::InitiativeToolContext,
    project_outbound::PgInitiativeRepo, project_outbound::resources::ProjectResources,
};

type ToolDescriptionSurfaces =
    initiative_description::InitiativeDescriptionSurfacesAdapter<PgCollabSurfaceService>;

/// Production initiative service with the same description lifecycle as DSS.
pub type ToolInitiativeService = InitiativeServiceImpl<PgInitiativeRepo, ToolDescriptionSurfaces>;

/// Native project workflow context for every AI/MCP host.
pub type ToolInitiativeToolContext = InitiativeToolContext<
    ToolInitiativeService,
    ToolEntityAccessService,
    activity_outbound::pg_activity_repo::PgActivityRepo,
>;

/// Compose project lifecycle tools with description surfaces and activity publication.
pub fn build_initiative_tool_context(
    pool: sqlx::PgPool,
    documents: &ToolDocumentToolContext,
    properties: Arc<ToolPropertiesService>,
    access: Arc<ToolEntityAccessService>,
    event_broker: ToolEventBroker,
) -> ToolInitiativeToolContext {
    let surfaces = initiative_description::InitiativeDescriptionSurfacesAdapter::new(Arc::new(
        pg_collab_surface_service(
            pool.clone(),
            documents.lexical_client.as_ref().clone(),
            documents.sync_service_client.as_ref().clone(),
            documents.document_permission_jwt_secret.clone(),
        ),
    ));
    let resources: Arc<dyn InitiativeResources> = Arc::new(ProjectResources::new(
        properties.clone(),
        Arc::new(SystemPropertiesServiceImpl::new(
            PgSystemPropertiesRepository::new(pool.clone()),
        )),
        access.clone(),
    ));
    let service = InitiativeServiceImpl::new(
        PgInitiativeRepo::new(pool.clone()),
        surfaces,
        resources.clone(),
    )
    .with_event_publisher(Arc::new(
        project_outbound::event_publisher::BrokerInitiativeEventPublisher::new(
            event_broker.clone(),
        ),
    ));
    InitiativeToolContext {
        service: Arc::new(service),
        access: access.clone(),
        history: Arc::new(InitiativeHistory::new(
            activity_outbound::pg_activity_repo::PgActivityRepo::new(pool.clone()),
            access.clone(),
            properties,
        )),
        resources,
        actor: bot_id::MACRO_AI_BOT_ID,
    }
}
