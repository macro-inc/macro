//! The HTTP API under `/agent-permissions`: the catalog, a person's policy
//! for an agent, editing a policy's entries, and choosing which policy an
//! agent uses.
//!
//! Handlers only translate. The caller's credential becomes a [`SetBy`]: a
//! person in their own session is `Person`; anything else acting as them (an
//! agent's token, an API key) is `Agent`, which the service lets only
//! tighten. Every decision is the service's.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRef, Json, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use bot_id::BotId;
use macro_authorization::{
    MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
    MacroUserAuthentication, UserOnly,
};
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::domain::model::{
    AgentPolicyView, CatalogView, EntryChanges, PermissionError, PolicyChoice, PolicyId,
    PolicyView, SetBy, Target,
};
use crate::domain::service::AgentPermissions;

/// The OpenAPI tag of these routes.
pub const TAG: &str = "agent-permissions";

/// Which policy an agent should use: `{ followAgentId }` to share another
/// agent's policy, or `{ own: true }` for its own (a copy of the one it uses
/// now).
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = AgentPermissionPolicyChoice)]
pub struct ChoosePolicyRequest {
    /// The agent whose policy to share.
    #[serde(default)]
    #[schema(value_type = Option<String>, format = Uuid)]
    pub follow_agent_id: Option<Uuid>,
    /// `true` for a policy of the agent's own.
    #[serde(default)]
    pub own: Option<bool>,
}

impl ChoosePolicyRequest {
    fn into_choice(self) -> Result<PolicyChoice, PermissionError> {
        match (self.follow_agent_id, self.own) {
            (Some(agent), None) => Ok(PolicyChoice::Follow(BotId::new_from_uuid(agent))),
            (None, Some(true)) => Ok(PolicyChoice::Own),
            _ => Err(PermissionError::Invalid(
                "send { followAgentId } or { own: true }".to_owned(),
            )),
        }
    }
}

/// Why a request was refused.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentPermissionError)]
pub struct AgentPermissionErrorBody {
    /// `not_found`, `needs_person`, `would_loosen`, `unknown_target`,
    /// `invalid` or `internal`.
    pub code: &'static str,
    /// What went wrong, for a person.
    pub message: String,
    /// For `would_loosen` and `unknown_target`: the targets concerned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<Target>>,
}

/// A refusal on the wire.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct AgentPermissionApiError(#[from] pub PermissionError);

impl IntoResponse for AgentPermissionApiError {
    fn into_response(self) -> Response {
        let message = self.0.to_string();
        let (status, code, targets) = match self.0 {
            PermissionError::NotFound => (StatusCode::NOT_FOUND, "not_found", None),
            PermissionError::NeedsPerson => (StatusCode::FORBIDDEN, "needs_person", None),
            PermissionError::WouldLoosen(targets) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "would_loosen",
                Some(targets),
            ),
            PermissionError::UnknownTarget(targets) => {
                (StatusCode::BAD_REQUEST, "unknown_target", Some(targets))
            }
            PermissionError::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid", None),
            PermissionError::Internal(report) => {
                tracing::error!(error = ?report, "agent permissions request failed");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", None)
            }
        };
        let message = if code == "internal" {
            "internal server error".to_owned()
        } else {
            message
        };
        (
            status,
            Json(AgentPermissionErrorBody {
                code,
                message,
                targets,
            }),
        )
            .into_response()
    }
}

/// Router state: the service and what authenticates callers.
pub struct AgentPermissionsRouterState<S, Auth> {
    service: Arc<S>,
    authorization: MacroAuthorizationState<Auth>,
}

impl<S, Auth> AgentPermissionsRouterState<S, Auth> {
    /// Build the state.
    pub fn new(service: Arc<S>, authorization: MacroAuthorizationState<Auth>) -> Self {
        Self {
            service,
            authorization,
        }
    }
}

impl<S, Auth> Clone for AgentPermissionsRouterState<S, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            authorization: self.authorization.clone(),
        }
    }
}

impl<S, Auth> FromRef<AgentPermissionsRouterState<S, Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &AgentPermissionsRouterState<S, Auth>) -> Self {
        state.authorization.clone()
    }
}

/// Build the router; it serves absolute paths under `/agent-permissions`.
pub fn router<S, Auth, T>(state: AgentPermissionsRouterState<S, Auth>) -> Router<T>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    T: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/agent-permissions/catalog",
            get(get_catalog_handler::<S, Auth>),
        )
        .route(
            "/agent-permissions/agents/{agent_id}",
            get(get_agent_policy_handler::<S, Auth>),
        )
        .route(
            "/agent-permissions/agents/{agent_id}/policy",
            put(choose_policy_handler::<S, Auth>),
        )
        .route(
            "/agent-permissions/policies/{policy_id}/entries",
            put(edit_entries_handler::<S, Auth>),
        )
        .with_state(state)
}

/// Who a write by this credential is from.
fn set_by(user: &MacroUserAuthentication) -> SetBy {
    if user.is_human_session() {
        SetBy::Person
    } else {
        SetBy::Agent
    }
}

/// The SDK vocabulary policies are written in: kinds, and each entity with its
/// methods.
#[utoipa::path(
    get,
    tag = TAG,
    operation_id = "get_agent_permission_catalog",
    path = "/agent-permissions/catalog",
    responses(
        (status = 200, body = CatalogView),
        (status = 401, description = "Not signed in"),
    )
)]
#[tracing::instrument(skip_all)]
pub async fn get_catalog_handler<S, Auth>(
    State(state): State<AgentPermissionsRouterState<S, Auth>>,
    _user: MacroAuthorizationExtractor<Auth, UserOnly>,
) -> Json<CatalogView>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
{
    Json(state.service.catalog())
}

/// The caller's policy for an agent, with the other agents sharing it. Makes
/// an empty one the first time.
#[utoipa::path(
    get,
    tag = TAG,
    operation_id = "get_agent_permission_policy",
    path = "/agent-permissions/agents/{agent_id}",
    params(("agent_id" = String, Path, format = Uuid, description = "The agent (bot) id")),
    responses(
        (status = 200, body = AgentPolicyView),
        (status = 401, description = "Not signed in"),
        (status = 404, body = AgentPermissionErrorBody),
    )
)]
#[tracing::instrument(err, skip_all, fields(agent_id = %agent_id))]
pub async fn get_agent_policy_handler<S, Auth>(
    State(state): State<AgentPermissionsRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<AgentPolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
{
    let view = state
        .service
        .agent_policy(
            &user.authorization.macro_user_id,
            BotId::new_from_uuid(agent_id),
        )
        .await?;
    Ok(Json(view))
}

/// Share another agent's policy, or switch to a policy of the agent's own (a
/// copy of the one it uses now). Only a person in their own session.
#[utoipa::path(
    put,
    tag = TAG,
    operation_id = "choose_agent_permission_policy",
    path = "/agent-permissions/agents/{agent_id}/policy",
    params(("agent_id" = String, Path, format = Uuid, description = "The agent (bot) id")),
    request_body = ChoosePolicyRequest,
    responses(
        (status = 200, body = AgentPolicyView),
        (status = 400, body = AgentPermissionErrorBody),
        (status = 401, description = "Not signed in"),
        (status = 403, body = AgentPermissionErrorBody),
        (status = 404, body = AgentPermissionErrorBody),
    )
)]
#[tracing::instrument(err, skip_all, fields(agent_id = %agent_id))]
pub async fn choose_policy_handler<S, Auth>(
    State(state): State<AgentPermissionsRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<ChoosePolicyRequest>,
) -> Result<Json<AgentPolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
{
    let choice = request.into_choice()?;
    let user = user.authorization;
    let view = state
        .service
        .choose_policy(
            &user.macro_user_id,
            set_by(&user),
            BotId::new_from_uuid(agent_id),
            choice,
        )
        .await?;
    Ok(Json(view))
}

/// Set and clear entries of one of the caller's policies, together. A person
/// may set anything; any other credential may only tighten (move a target
/// toward deny) and may not clear.
#[utoipa::path(
    put,
    tag = TAG,
    operation_id = "edit_agent_permission_entries",
    path = "/agent-permissions/policies/{policy_id}/entries",
    params(("policy_id" = String, Path, format = Uuid, description = "The policy id")),
    request_body = EntryChanges,
    responses(
        (status = 200, body = PolicyView),
        (status = 400, body = AgentPermissionErrorBody),
        (status = 401, description = "Not signed in"),
        (status = 403, body = AgentPermissionErrorBody),
        (status = 404, body = AgentPermissionErrorBody),
        (status = 422, body = AgentPermissionErrorBody),
    )
)]
#[tracing::instrument(err, skip_all, fields(policy_id = %policy_id))]
pub async fn edit_entries_handler<S, Auth>(
    State(state): State<AgentPermissionsRouterState<S, Auth>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(policy_id): Path<Uuid>,
    Json(changes): Json<EntryChanges>,
) -> Result<Json<PolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
{
    let user = user.authorization;
    let view = state
        .service
        .edit_policy(
            &user.macro_user_id,
            set_by(&user),
            PolicyId(policy_id),
            changes,
        )
        .await?;
    Ok(Json(view))
}
