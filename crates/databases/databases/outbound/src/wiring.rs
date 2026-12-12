//! The one assembly of the databases service from its Postgres adapters, so
//! every host runs the same SQL; hosts supply entity access, events and broker.

use std::sync::Arc;

use macro_event_broker_core::MacroEventBroker;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;
use sqlx::PgPool;
use {
    entity_access_core::ports::AccessibleDatabases, entity_access_core::ports::EntityAccessService,
};

use crate::entity_access_directory::EntityAccessDirectory;
use crate::pg_cell_store::PgCellStore;
use crate::pg_databases_repo::PgDatabasesRepo;
use crate::pg_definition_store::PgDefinitionStore;
use crate::pg_entity_property_hydrator::PgEntityPropertyHydrator;
use databases_core::ports::TableEventPublisher;
use databases_core::service::DatabasesServiceImpl;

/// The service as every host builds it.
pub type PgDatabasesService<Events, Broker, EntityAccess> = DatabasesServiceImpl<
    PgDatabasesRepo<PropertiesPgRepo>,
    PgDefinitionStore<PropertiesPgRepo>,
    PgCellStore<PropertiesPgRepo>,
    Events,
    EntityAccessDirectory<EntityAccess>,
    Broker,
>;

/// Build the databases service over `pool` and the host's entity access,
/// publishing table changes through `events` and domain events through `broker`.
pub fn build_service<Events, Broker, EntityAccess>(
    pool: PgPool,
    entity_access: Arc<EntityAccess>,
    events: Events,
    broker: Broker,
) -> PgDatabasesService<Events, Broker, EntityAccess>
where
    Events: TableEventPublisher,
    Broker: MacroEventBroker,
    EntityAccess: EntityAccessService + AccessibleDatabases,
{
    let hydrator = Arc::new(PgEntityPropertyHydrator::new(pool.clone()));
    DatabasesServiceImpl::new(
        PgDatabasesRepo::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
        PgDefinitionStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool)),
        events,
        EntityAccessDirectory::new(entity_access),
        broker,
    )
    .with_entity_property_hydrator(hydrator)
}
