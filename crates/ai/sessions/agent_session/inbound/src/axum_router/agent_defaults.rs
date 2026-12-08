//! Thin transport adapters for the caller's defaults for new conversations.

use axum::{Json, Router, extract::State, routing::get};
use entity_access_core::ports::EntityAccessService;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{ActingUser, MacroAuthorizationExtractor};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{AgentSessionApiError, AgentSessionRouterState};
use agent_session_core::agent_defaults::{AgentDefault, AgentDefaults};
use agent_session_core::service::AgentSessionService;

/// The caller's defaults for new conversations. Mount at the root.
pub fn agent_defaults_router<T, Access, Auth, S>(
    state: AgentSessionRouterState<T, Access, Auth>,
) -> Router<S>
where
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/agent-defaults",
            get(get_agent_defaults::<T, Access, Auth>).put(put_agent_defaults::<T, Access, Auth>),
        )
        .with_state(state)
}

/// Where the caller's new conversations start, per composer mode. `null` is no default.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentDefaultsBody {
    /// The default for new chat conversations.
    pub chat: Option<AgentDefaultBody>,
    /// The default for new coding conversations.
    pub code: Option<AgentDefaultBody>,
}

/// An agent, which fixes the runtime it runs on, and a model from its catalog.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentDefaultBody {
    /// `macro` for Macro's own agent, else the bot id of a saved agent.
    pub agent_id: String,
    /// A model id from the agent's catalog, or `null` for the agent's own default model.
    pub model: Option<String>,
}

impl From<AgentDefaults> for AgentDefaultsBody {
    fn from(defaults: AgentDefaults) -> Self {
        let body = |default: AgentDefault| AgentDefaultBody {
            agent_id: default.agent_id,
            model: default.model,
        };
        Self {
            chat: defaults.chat.map(body),
            code: defaults.code.map(body),
        }
    }
}

impl From<AgentDefaultsBody> for AgentDefaults {
    fn from(body: AgentDefaultsBody) -> Self {
        let default = |body: AgentDefaultBody| AgentDefault {
            agent_id: body.agent_id,
            model: body.model,
        };
        Self {
            chat: body.chat.map(default),
            code: body.code.map(default),
        }
    }
}

#[utoipa::path(
    get,
    path = "/agent-defaults",
    tag = "agent-sessions",
    operation_id = "get_agent_defaults",
    responses(
        (status = 200, body = AgentDefaultsBody),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Read where the caller's new conversations start.
#[tracing::instrument(skip_all, fields(actor = %caller.acting_entity()), err(Debug))]
pub async fn get_agent_defaults<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
) -> Result<Json<AgentDefaultsBody>, AgentSessionApiError> {
    let defaults = state
        .service
        .user_agent_defaults(&caller.authorization.user.macro_user_id)
        .await?;
    Ok(Json(defaults.into()))
}

#[utoipa::path(
    put,
    path = "/agent-defaults",
    tag = "agent-sessions",
    operation_id = "put_agent_defaults",
    request_body = AgentDefaultsBody,
    responses(
        (status = 200, body = AgentDefaultsBody),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Replace where the caller's new conversations start, for both modes.
#[tracing::instrument(
    skip_all,
    fields(
        actor = %caller.acting_entity(),
        chat_set = req.chat.is_some(),
        code_set = req.code.is_some(),
    ),
    err(Debug)
)]
pub async fn put_agent_defaults<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Json(req): Json<AgentDefaultsBody>,
) -> Result<Json<AgentDefaultsBody>, AgentSessionApiError> {
    state
        .service
        .set_user_agent_defaults(&caller.authorization.user.macro_user_id, req.clone().into())
        .await?;
    Ok(Json(req))
}
