//! The one assembly of the webhooks service, over the host's databases
//! service and entity access.

#[cfg(test)]
mod test;

use std::sync::Arc;

use databases::domain::ports::DatabasesService;
use databases::outbound::entity_access_creators::EntityAccessCreators;
use entity_access::domain::ports::EntityAccessService;
use sqlx::PgPool;

use crate::databases_tables::DatabasesServiceTables;
use crate::pg_webhooks_repo::PgWebhooksRepo;
use database_webhooks_core::service::DatabaseWebhooksServiceImpl;

/// The service as every host builds it.
pub type PgDatabaseWebhooksService<Databases, EntityAccess> = DatabaseWebhooksServiceImpl<
    PgWebhooksRepo,
    DatabasesServiceTables<Databases>,
    EntityAccessCreators<EntityAccess>,
>;

/// Build the webhooks service over `pool`, the host's databases service, and
/// its entity access.
pub fn build_service<Databases, EntityAccess>(
    pool: PgPool,
    databases: Arc<Databases>,
    entity_access: Arc<EntityAccess>,
) -> PgDatabaseWebhooksService<Databases, EntityAccess>
where
    Databases: DatabasesService,
    EntityAccess: EntityAccessService,
{
    DatabaseWebhooksServiceImpl::new(
        PgWebhooksRepo::new(pool),
        DatabasesServiceTables::new(databases),
        EntityAccessCreators::new(entity_access),
    )
}
