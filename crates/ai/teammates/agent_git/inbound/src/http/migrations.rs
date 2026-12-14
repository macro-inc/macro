//! The internal brain migration API (internal key), read only.
//!
//! - `GET /internal/repos/{agent_user_id}/migrations`: one brain's answers.
//! - `GET /internal/brain-migrations/{number}/unanswered?limit=`: agents that
//!   haven't answered it.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use futures::future::BoxFuture;
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::require_internal,
};

use crate::http::AfterPush;
use agent_git_core::api::{AgentsResponse, UnansweredQuery};
use agent_git_core::migrations::service::BrainMigrationError;
use agent_git_core::migrations::{IndexedMigration, MigrationNumber};
use agent_git_core::ports::BrainMigrations;

/// Most agents one listing returns; the CLI asks in batches.
const MAX_LISTED_AGENTS: u32 = 500;

/// Router state.
pub struct BrainMigrationsRouterState<Service, Auth> {
    service: Arc<Service>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Service, Auth> Clone for BrainMigrationsRouterState<Service, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Service, Auth> BrainMigrationsRouterState<Service, Auth> {
    /// The service behind the routes.
    pub fn new(service: Arc<Service>, authorization_state: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization_state,
        }
    }
}

impl<Service, Auth> FromRef<BrainMigrationsRouterState<Service, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &BrainMigrationsRouterState<Service, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The brain migration routes; see the module docs.
pub fn brain_migrations_router<Service, Auth, Outer>(
    state: BrainMigrationsRouterState<Service, Auth>,
) -> Router<Outer>
where
    Service: BrainMigrations,
    Auth: MacroAuthorizationService,
    Outer: Send + Sync + 'static,
{
    let auth = state.authorization_state.clone();
    Router::new()
        .route(
            "/internal/brain-migrations/{number}/unanswered",
            get(unanswered::<Service, Auth>).layer(require_internal(auth.clone())),
        )
        .route(
            "/internal/repos/{agent_user_id}/migrations",
            get(status::<Service, Auth>).layer(require_internal(auth)),
        )
        .with_state(state)
}

/// After a push, index the brain's records: the smart-HTTP router's
/// [`AfterPush`]. The index span records a failure; the next push heals it.
pub struct IndexAfterPush<Service>(pub Arc<Service>);

impl<Service: BrainMigrations> AfterPush for IndexAfterPush<Service> {
    fn pushed(&self, agent_user_id: MacroUserIdStr<'static>) -> BoxFuture<'static, ()> {
        let service = Arc::clone(&self.0);
        Box::pin(
            async move {
                let _ = service.index(&agent_user_id).await;
            }
            .in_current_span(),
        )
    }
}

/// Error responses, plain text.
pub struct BrainMigrationHttpError(BrainMigrationError);

impl From<BrainMigrationError> for BrainMigrationHttpError {
    fn from(error: BrainMigrationError) -> Self {
        Self(error)
    }
}

impl IntoResponse for BrainMigrationHttpError {
    fn into_response(self) -> Response {
        let (status, message) = match &self.0 {
            BrainMigrationError::NotFound => (StatusCode::NOT_FOUND, self.0.to_string()),
            BrainMigrationError::Internal(report) => {
                tracing::error!(error = ?report, "brain migration request failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal error".to_owned(),
                )
            }
        };
        (
            status,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            format!("{message}\n"),
        )
            .into_response()
    }
}

impl std::fmt::Display for BrainMigrationHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

#[tracing::instrument(skip_all, fields(migration = number.get()), err)]
async fn unanswered<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(number): Path<MigrationNumber>,
    Query(query): Query<UnansweredQuery>,
) -> Result<Json<AgentsResponse>, BrainMigrationHttpError> {
    Ok(Json(AgentsResponse {
        agents: state
            .service
            .unanswered(number, query.limit.min(MAX_LISTED_AGENTS))
            .await?,
    }))
}

#[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(&agent_user_id)), err)]
async fn status<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(agent_user_id): Path<String>,
) -> Result<Json<Vec<IndexedMigration>>, BrainMigrationHttpError> {
    let agent_user_id = MacroUserIdStr::try_from(agent_user_id)
        .map_err(|_| BrainMigrationHttpError(BrainMigrationError::NotFound))?;
    Ok(Json(state.service.status(&agent_user_id).await?))
}
