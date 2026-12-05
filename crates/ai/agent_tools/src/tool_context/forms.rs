//! Forms authoring composition shared by interactive and headless tool hosts.
use super::*;
use {
    ::forms_core::authoring::workflow::AuthoringWorkflow, ::forms_core::ports::FormEventPublisher,
    ::forms_outbound::authoring_access::EntityAuthoringAccess,
    ::forms_outbound::authoring_booking::SchedulingTargets,
    ::forms_outbound::gateway_event_publisher::FormPublishError,
    ::forms_outbound::gateway_event_publisher::GatewayFormEventPublisher,
};
use {
    calendar_scheduling_core::service::Service as SchedulingService,
    calendar_scheduling_outbound::macro_services::MacroCalendars,
    calendar_scheduling_outbound::macro_services::MacroDirectory,
    calendar_scheduling_outbound::postgres::PostgresRepository,
};
use {
    collab_surface_outbound::PgCollabSurfaceService,
    collab_surface_outbound::pg_collab_surface_service,
};

type Calendars = MacroCalendars<ToolCalendarReadService, ToolCalendarMutationService>;
type Directory = MacroDirectory<TeamRepositoryImpl>;
/// Liveness is optional only for hosts without a gateway (including isolated tests).
pub struct ToolFormEvents(Option<GatewayFormEventPublisher>);
impl FormEventPublisher for ToolFormEvents {
    type Error = FormPublishError;
    async fn form_changed(&self, id: ::forms_core::models::FormId) -> Result<(), Self::Error> {
        if let Some(events) = &self.0 {
            events.form_changed(id).await?;
        }
        Ok(())
    }
}
type Core = ::forms_outbound::wiring::PgFormsService<
    ToolDatabasesService,
    ToolEntityAccessService,
    ToolFormEvents,
    MaybeToolEventBroker,
    PgCollabSurfaceService,
>;
/// Production Forms workflow with owning-domain validation.
pub type ToolFormsService = AuthoringWorkflow<
    Core,
    ToolDatabasesService,
    SchedulingTargets<PostgresRepository, Calendars, Directory>,
    EntityAuthoringAccess<ToolEntityAccessService>,
    ::forms_outbound::authoring_editor::WorkerFormEditor,
>;
/// Forms tool context for every AI host.
pub type ToolFormsToolContext = ::forms_inbound::toolset::FormsToolContext<ToolFormsService>;

/// Host-configured origins for Forms links and collaborative editing.
pub struct FormsToolConfig {
    /// Public app origin used for returned links.
    pub app_origin: String,
    /// Existing Cloudflare AI editing worker origin.
    pub editing_worker_url: String,
    /// Internal client for the images a form's branding shows.
    pub static_files: static_file_service_client::StaticFileServiceClient,
}

/// Reuse host clients and the same Forms and Scheduling domain services as HTTP.
pub fn build_forms_tool_context(
    pool: sqlx::PgPool,
    documents: &ToolDocumentToolContext,
    databases: &ToolDatabasesToolContext,
    calendars: &ToolCalendarToolContext,
    gateway: Option<ConnectionGatewayClient>,
    broker: MaybeToolEventBroker,
    config: FormsToolConfig,
) -> ToolFormsToolContext {
    let FormsToolConfig {
        app_origin,
        editing_worker_url,
        static_files,
    } = config;
    let surfaces = Arc::new(pg_collab_surface_service(
        pool.clone(),
        documents.lexical_client.as_ref().clone(),
        documents.sync_service_client.as_ref().clone(),
        documents.document_permission_jwt_secret.clone(),
    ));
    let core = Arc::new(::forms_outbound::wiring::build_service(
        pool.clone(),
        databases.service.clone(),
        databases.entity_access_service.clone(),
        ToolFormEvents(gateway.map(GatewayFormEventPublisher::new)),
        broker,
        surfaces,
        static_files,
    ));
    let scheduling = Arc::new(SchedulingService::new(
        PostgresRepository::new(pool.clone()),
        MacroCalendars::new(
            calendars.occurrences.clone(),
            calendars.mutations.clone(),
            Some(app_origin.clone()),
        ),
        MacroDirectory(TeamRepositoryImpl::new(pool.clone())),
    ));
    ToolFormsToolContext {
        service: Arc::new(AuthoringWorkflow {
            core,
            databases: databases.service.clone(),
            booking: SchedulingTargets(scheduling),
            access: EntityAuthoringAccess(databases.entity_access_service.clone()),
            editor: ::forms_outbound::authoring_editor::WorkerFormEditor::new(
                reqwest::Client::new(),
                editing_worker_url,
            ),
            app_origin,
        }),
        actor: databases.actor,
    }
}
