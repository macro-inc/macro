//! An operator re-handing a running agent teammate its environment
//! (`hosted_runtimes_core::agent_redelivery`): internal callers only
//! (the internal API key), as `teammates_admin computers redeliver` calls it.
//!
//! - `POST /internal/computers/{computer_id}/agent/redeliver`: the agent of
//!   that computer.
//! - `POST /internal/agents/{user_id}/redeliver`: that agent, on its live
//!   computer. Named `user_id` so request spans redact it (it holds an email).
//!
//! Both answer `{computerId, generation, delivered, revocation}`
//! (`revocation`: `pending` until the agent reports online with its new
//! key, or `kept` when nothing was handed over); 404 for no such computer
//! or agent, 409 with the reason when it can't take its agent now.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::extract::{FromRef, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use hosted_runtimes_core::agent_redelivery::{
    AgentRedeliveries, AgentRedelivery, AgentRedeliveryError,
};
use hosted_runtimes_core::ids::ComputerId;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::InternalOnly;
use macro_authorization_inbound::MacroAuthorizationExtractor;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;

struct RedeliveryState<Redeliveries, Auth> {
    redeliveries: Arc<Redeliveries>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Redeliveries, Auth> Clone for RedeliveryState<Redeliveries, Auth> {
    fn clone(&self) -> Self {
        Self {
            redeliveries: Arc::clone(&self.redeliveries),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Redeliveries, Auth> FromRef<RedeliveryState<Redeliveries, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &RedeliveryState<Redeliveries, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// The routes over `redeliveries`.
pub(crate) fn router<Redeliveries: AgentRedeliveries, Auth: MacroAuthorizationService>(
    redeliveries: Arc<Redeliveries>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    Router::new()
        .route(
            "/internal/computers/{computer_id}/agent/redeliver",
            post(redeliver_computer::<Redeliveries, Auth>),
        )
        .route(
            "/internal/agents/{user_id}/redeliver",
            post(redeliver_agent::<Redeliveries, Auth>),
        )
        .with_state(RedeliveryState {
            redeliveries,
            authorization_state,
        })
}

struct RedeliveryHttpError(AgentRedeliveryError);

impl IntoResponse for RedeliveryHttpError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AgentRedeliveryError::NotFound => StatusCode::NOT_FOUND,
            AgentRedeliveryError::NotRedeliverable(_) => StatusCode::CONFLICT,
            AgentRedeliveryError::Computer(error) if error.is_storage_unavailable() => {
                StatusCode::SERVICE_UNAVAILABLE
            }
            AgentRedeliveryError::Computer(error) => {
                tracing::error!(error = ?error, "agent redelivery failed");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (
            status,
            Json(serde_json::json!({ "message": self.0.to_string() })),
        )
            .into_response()
    }
}

impl std::fmt::Debug for RedeliveryHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::fmt::Display for RedeliveryHttpError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

#[tracing::instrument(skip_all, fields(%computer_id), err(Debug))]
async fn redeliver_computer<Redeliveries: AgentRedeliveries, Auth: MacroAuthorizationService>(
    State(state): State<RedeliveryState<Redeliveries, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(computer_id): Path<ComputerId>,
) -> Result<Json<AgentRedelivery>, RedeliveryHttpError> {
    let redelivered = state
        .redeliveries
        .redeliver_agent(computer_id)
        .await
        .map_err(RedeliveryHttpError)?;
    Ok(Json(redelivered))
}

// The agent's id is an email: never a span field.
#[tracing::instrument(skip_all, err(Debug))]
async fn redeliver_agent<Redeliveries: AgentRedeliveries, Auth: MacroAuthorizationService>(
    State(state): State<RedeliveryState<Redeliveries, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(user_id): Path<String>,
) -> Result<Json<AgentRedelivery>, RedeliveryHttpError> {
    let agent = MacroUserIdStr::parse_from_str(&user_id)
        .map(|agent| agent.into_owned())
        .map_err(|_| RedeliveryHttpError(AgentRedeliveryError::NotFound))?;
    let redelivered = state
        .redeliveries
        .redeliver_agent_of(&agent)
        .await
        .map_err(RedeliveryHttpError)?;
    Ok(Json(redelivered))
}
