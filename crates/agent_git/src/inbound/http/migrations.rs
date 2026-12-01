//! The internal brain migration API (internal key).
//!
//! - `GET /internal/brain-migrations`: the migrations this build carries.
//! - `GET /internal/brain-migrations/{number}/unasked?limit=`: agents never
//!   asked for it.
//! - `GET /internal/brain-migrations/{number}/waiting?olderThanSeconds=&limit=`:
//!   agents asked that haven't answered.
//! - `GET /internal/repos/{agent_user_id}/migrations`: one brain's rows.
//! - `POST /internal/repos/{agent_user_id}/migrations/{number}/request`: ask.
//! - `POST /internal/repos/{agent_user_id}/migrations/{number}/remind`: ask again.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{FromRef, Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures::future::BoxFuture;
use macro_authorization::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
};
use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument as _;

use crate::api::{AgentsResponse, UnaskedQuery, WaitingQuery};
use crate::domain::migrations::service::{AskOutcome, BrainMigrationError, CatalogEntry};
use crate::domain::migrations::{IndexedMigration, MigrationNumber};
use crate::domain::ports::BrainMigrations;
use crate::inbound::http::AfterPush;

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
    Router::new()
        .route("/internal/brain-migrations", get(catalog::<Service, Auth>))
        .route(
            "/internal/brain-migrations/{number}/unasked",
            get(unasked::<Service, Auth>),
        )
        .route(
            "/internal/brain-migrations/{number}/waiting",
            get(waiting::<Service, Auth>),
        )
        .route(
            "/internal/repos/{agent_user_id}/migrations",
            get(status::<Service, Auth>),
        )
        .route(
            "/internal/repos/{agent_user_id}/migrations/{number}/request",
            post(request::<Service, Auth>),
        )
        .route(
            "/internal/repos/{agent_user_id}/migrations/{number}/remind",
            post(remind::<Service, Auth>),
        )
        .with_state(state)
}

/// After a push, index the brain's manifests: the smart-HTTP router's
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
        let status = match &self.0 {
            BrainMigrationError::NotFound | BrainMigrationError::UnknownMigration(_) => {
                StatusCode::NOT_FOUND
            }
            BrainMigrationError::NotAsked(_) | BrainMigrationError::NotWaiting { .. } => {
                StatusCode::CONFLICT
            }
            BrainMigrationError::Internal(report) => {
                tracing::error!(error = ?report, "brain migration request failed");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    "internal error\n",
                )
                    .into_response();
            }
        };
        (
            status,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            format!("{}\n", self.0),
        )
            .into_response()
    }
}

fn agent(agent_user_id: String) -> Result<MacroUserIdStr<'static>, BrainMigrationHttpError> {
    MacroUserIdStr::try_from(agent_user_id)
        .map_err(|_| BrainMigrationHttpError(BrainMigrationError::NotFound))
}

async fn catalog<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
) -> Json<Vec<CatalogEntry>> {
    Json(state.service.catalog())
}

#[tracing::instrument(skip_all, fields(migration = number.get()), err)]
async fn unasked<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(number): Path<MigrationNumber>,
    Query(query): Query<UnaskedQuery>,
) -> Result<Json<AgentsResponse>, BrainMigrationHttpError> {
    Ok(Json(AgentsResponse {
        agents: state
            .service
            .unasked(number, query.limit.min(MAX_LISTED_AGENTS))
            .await?,
    }))
}

#[tracing::instrument(skip_all, fields(migration = number.get()), err)]
async fn waiting<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(number): Path<MigrationNumber>,
    Query(query): Query<WaitingQuery>,
) -> Result<Json<AgentsResponse>, BrainMigrationHttpError> {
    let older_than = chrono::Duration::seconds(i64::from(query.older_than_seconds));
    Ok(Json(AgentsResponse {
        agents: state
            .service
            .waiting(number, older_than, query.limit.min(MAX_LISTED_AGENTS))
            .await?,
    }))
}

#[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(&agent_user_id)), err)]
async fn status<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(agent_user_id): Path<String>,
) -> Result<Json<Vec<IndexedMigration>>, BrainMigrationHttpError> {
    let agent_user_id = agent(agent_user_id)?;
    Ok(Json(state.service.status(&agent_user_id).await?))
}

#[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(&agent_user_id), migration = number.get()), err)]
async fn request<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path((agent_user_id, number)): Path<(String, MigrationNumber)>,
) -> Result<Json<AskOutcome>, BrainMigrationHttpError> {
    let agent_user_id = agent(agent_user_id)?;
    Ok(Json(state.service.request(&agent_user_id, number).await?))
}

#[tracing::instrument(skip_all, fields(agent_user_id = %agent_credentials::telemetry_id(&agent_user_id), migration = number.get()), err)]
async fn remind<Service: BrainMigrations, Auth: MacroAuthorizationService>(
    State(state): State<BrainMigrationsRouterState<Service, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path((agent_user_id, number)): Path<(String, MigrationNumber)>,
) -> Result<Json<AskOutcome>, BrainMigrationHttpError> {
    let agent_user_id = agent(agent_user_id)?;
    Ok(Json(state.service.remind(&agent_user_id, number).await?))
}

impl std::fmt::Display for BrainMigrationHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}
