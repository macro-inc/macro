//! The one assembly of the forms service from its Postgres adapters, so
//! every host runs the same SQL; hosts supply the databases service, entity
//! access, the liveness publisher, the broker and the static-file client.

use std::sync::Arc;

use collab_surface_core::ports::OwnedSurfaceService;
use entity_access_core::ports::AccessibleForms;
use macro_event_broker_core::MacroEventBroker;
use sqlx::PgPool;
use static_file_service_client::StaticFileServiceClient;
use {
    databases_core::ports::DatabaseMetadataReads, databases_core::ports::DatabaseRowReads,
    databases_core::ports::DatabasesService,
};

use crate::collaborative_layout::SurfaceFormDrafts;
use crate::entity_access_directory::EntityAccessFormDirectory;
use crate::pg_forms_repo::PgFormsRepo;
use crate::static_file_images::StaticFileFormImages;
use crate::system_clock::SystemClock;
use forms_core::ports::FormEventPublisher;
use forms_core::service::FormsServiceImpl;

/// The service as every host builds it, over the host's already-built
/// databases service.
pub type PgFormsService<Databases, EntityAccess, Events, Broker, Surfaces> = FormsServiceImpl<
    PgFormsRepo,
    Databases,
    EntityAccessFormDirectory<EntityAccess>,
    Events,
    SystemClock,
    Broker,
    SurfaceFormDrafts<Surfaces>,
    StaticFileFormImages,
>;

/// Build the forms service over `pool`, the host's databases service, its
/// entity access (for the forms catalog), the liveness publisher for open
/// form pages, the broker for `macro.forms`, and the static-file service
/// for the images its branding shows.
pub fn build_service<Databases, EntityAccess, Events, Broker, Surfaces>(
    pool: PgPool,
    databases: Arc<Databases>,
    entity_access: Arc<EntityAccess>,
    events: Events,
    broker: Broker,
    surfaces: Arc<Surfaces>,
    static_files: StaticFileServiceClient,
) -> PgFormsService<Databases, EntityAccess, Events, Broker, Surfaces>
where
    Databases: DatabasesService + DatabaseRowReads + DatabaseMetadataReads,
    EntityAccess: AccessibleForms,
    Events: FormEventPublisher,
    Broker: MacroEventBroker,
    Surfaces: OwnedSurfaceService,
{
    FormsServiceImpl::new(
        PgFormsRepo::new(pool),
        databases,
        EntityAccessFormDirectory::new(entity_access),
        events,
        SystemClock,
        broker,
        SurfaceFormDrafts::new(surfaces),
        StaticFileFormImages::new(static_files),
    )
}
