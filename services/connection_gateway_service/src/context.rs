use crate::config::Config;
use axum::extract::FromRef;
use entity_access::domain::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use frecency::{
    domain::services::EventIngestorImpl,
    inbound::polling_aggregator::FrecencyAggregatorWorkerHandle,
    outbound::postgres::FrecencyPgStorage,
};
use last_online_tracker::inbound::LastOnlineWorker;
use macro_authorization::{
    MacroAuthJwtValidator, MacroAuthorizationServiceImpl, MacroAuthorizationState,
};
use redis::{RedisError, aio::MultiplexedConnection};
use std::sync::Arc;
use stream::domain::StreamManager;

pub type AuthorizationService = MacroAuthorizationServiceImpl<MacroAuthJwtValidator>;

pub type EntityAccess = EntityAccessServiceImpl<PgAccessRepository>;

#[derive(Clone, FromRef)]
pub struct ApiContext {
    pub connection_manager: crate::service::connection::ConnectionManager,
    /// Decides which entities a connection may subscribe to.
    pub entity_access: Arc<EntityAccess>,
    /// Boot-unique id of this gateway instance, used to tag fanout
    /// messages and name this instance's outbound fanout channel.
    pub fanout_gateway_id: Arc<str>,
    pub frecency_ingestor_service: EventIngestorImpl<FrecencyPgStorage>,
    pub redis_client: Arc<redis::Client>,
    pub redis_connection: MultiplexedConnection,
    pub stream_manager: Arc<dyn StreamManager + Send + Sync>,
    pub last_online_worker: Arc<LastOnlineWorker>,
    /// Records that people with a signed-in client connected are around,
    /// for the activity check.
    pub seen_recorder: crate::service::seen::SeenRecorder,
}

impl ApiContext {
    pub fn get_multiplexed_async_connection(&self) -> Result<MultiplexedConnection, RedisError> {
        Ok(self.redis_connection.clone())
    }
}

#[derive(Clone, FromRef)]
pub struct AppState {
    pub context: ApiContext,
    pub config: Arc<Config>,
    pub authorization_state: MacroAuthorizationState<AuthorizationService>,
    pub frecency_worker: Arc<FrecencyAggregatorWorkerHandle>,
}

impl AsRef<ApiContext> for AppState {
    fn as_ref(&self) -> &ApiContext {
        &self.context
    }
}

impl AsRef<Config> for AppState {
    fn as_ref(&self) -> &Config {
        &self.config
    }
}
