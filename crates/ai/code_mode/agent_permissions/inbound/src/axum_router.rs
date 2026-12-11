//! The HTTP API under `/agent-permissions`: the catalog, a person's policy
//! for an agent, editing a policy's entries, and choosing which policy an
//! agent uses.
//!
//! Handlers only translate. The caller's credential becomes a [`SetBy`]: a
//! person in their own session is `Person`; anything else acting as them (an
//! agent's token, an API key) is `Agent`, which the service lets only
//! tighten. Every decision is the service's.
//!
//! Every route answers only a caller with [`agent_permissions_core::AGENT_PERMISSIONS_FLAG`] on.
//! A service mounts them with [`split_by_flag`], so anyone else (signed out
//! included) gets exactly what the service answered before agent permissions
//! existed. CORS preflights, which carry no caller, get the service's CORS
//! answer whatever the flag, or browsers could never call these routes. When the service couldn't be built at startup (the SDK kind table
//! didn't load), flag-on callers get 503.

#[cfg(test)]
mod test;

use std::sync::Arc;

use axum::Router;
use axum::extract::{FromRef, FromRequestParts, Json, Path, Request, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use bot_id::BotId;
use macro_authorization_core::models::MacroUserAuthentication;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{MacroAuthorizationExtractor, MacroAuthorizationState, UserOnly};
use macro_uuid::Uuid;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tracing::Instrument;
use utoipa::ToSchema;

use agent_permissions_core::model::{
    AgentPolicyView, CatalogView, EntryChanges, PermissionError, PolicyChoice, PolicyId,
    PolicyView, SetBy, Target,
};
use agent_permissions_core::ports::PermissionsRollout;
use agent_permissions_core::service::AgentPermissions;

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
    /// `invalid`, `internal` or `unavailable`.
    pub code: &'static str,
    /// What went wrong, for a person.
    pub message: String,
    /// For `would_loosen` and `unknown_target`: the targets concerned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<Target>>,
}

/// A refusal on the wire.
#[derive(Debug, thiserror::Error)]
pub enum AgentPermissionApiError {
    /// The service refused.
    #[error(transparent)]
    Refused(#[from] PermissionError),
    /// The service couldn't be built at startup.
    #[error("agent permissions are unavailable")]
    Unavailable,
}

impl IntoResponse for AgentPermissionApiError {
    fn into_response(self) -> Response {
        let error = match self {
            Self::Refused(error) => error,
            Self::Unavailable => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(AgentPermissionErrorBody {
                        code: "unavailable",
                        message: "agent permissions are unavailable right now".to_owned(),
                        targets: None,
                    }),
                )
                    .into_response();
            }
        };
        let message = error.to_string();
        let (status, code, targets) = match error {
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

/// Router state: the service (absent when it couldn't be built), what
/// authenticates callers, and the flag that decides who is answered.
pub struct AgentPermissionsRouterState<S, Auth, R> {
    service: Option<Arc<S>>,
    authorization: MacroAuthorizationState<Auth>,
    rollout: Arc<R>,
}

impl<S, Auth, R> AgentPermissionsRouterState<S, Auth, R> {
    /// Build the state; with no `service`, flag-on callers get 503.
    pub fn new(
        service: Option<Arc<S>>,
        authorization: MacroAuthorizationState<Auth>,
        rollout: Arc<R>,
    ) -> Self {
        Self {
            service,
            authorization,
            rollout,
        }
    }

    fn service(&self) -> Result<&S, AgentPermissionApiError> {
        self.service
            .as_deref()
            .ok_or(AgentPermissionApiError::Unavailable)
    }
}

impl<S, Auth, R> Clone for AgentPermissionsRouterState<S, Auth, R> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            authorization: self.authorization.clone(),
            rollout: Arc::clone(&self.rollout),
        }
    }
}

impl<S, Auth, R> FromRef<AgentPermissionsRouterState<S, Auth, R>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &AgentPermissionsRouterState<S, Auth, R>) -> Self {
        state.authorization.clone()
    }
}

/// Whether the caller signed in on `parts` has
/// [`agent_permissions_core::AGENT_PERMISSIONS_FLAG`] on; a caller who isn't
/// signed in hasn't.
async fn caller_enabled<S, Auth, R>(
    state: &AgentPermissionsRouterState<S, Auth, R>,
    parts: &mut Parts,
) -> bool
where
    S: Send + Sync + 'static,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    match MacroAuthorizationExtractor::<Auth, UserOnly>::from_request_parts(parts, state).await {
        Ok(user) => {
            state
                .rollout
                .enabled(&user.authorization.macro_user_id)
                .await
        }
        Err(_) => false,
    }
}

/// Pass only a signed-in caller with [`agent_permissions_core::AGENT_PERMISSIONS_FLAG`] on; anyone
/// else gets the empty 404 of a route that doesn't exist. Behind
/// [`split_by_flag`] such a caller never gets here; this keeps the router
/// closed on its own.
#[tracing::instrument(name = "agent_permissions.require_flag", skip_all, fields(enabled = tracing::field::Empty))]
async fn require_flag<S, Auth, R>(
    State(state): State<AgentPermissionsRouterState<S, Auth, R>>,
    request: Request,
    next: Next,
) -> Response
where
    S: Send + Sync + 'static,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    let (mut parts, body) = request.into_parts();
    let enabled = caller_enabled(&state, &mut parts).await;
    tracing::Span::current().record("enabled", enabled);
    if !enabled {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(Request::from_parts(parts, body)).await
}

/// Whether a request could be for one of these routes, wherever the service
/// mounts them (`/agent-permissions/..`, under a version or a service
/// prefix). Only such requests read the flag.
fn may_be_agent_permissions(path: &str) -> bool {
    path.split('/')
        .take(4)
        .any(|segment| segment == "agent-permissions")
}

/// Serve `with` (a service's whole router, these routes merged in) to
/// callers with [`agent_permissions_core::AGENT_PERMISSIONS_FLAG`] on, and
/// `without` (the same router without them) to everyone else, so with the
/// flag off a request to one of these paths gets whatever it got before agent
/// permissions existed: the same status, body and headers, wrong methods
/// included. CORS preflights are the exception (below).
///
/// A request whose path doesn't name `agent-permissions` goes straight to
/// `without`: it reads no flag and touches neither `with` nor the state. A
/// CORS preflight to such a path goes to `with` without reading the flag:
/// it carries no credentials, and a browser that gets no CORS answer never
/// sends the request it precedes, so every cross-origin call (the web app's)
/// would fail. Other requests to such paths read the flag, on a copy of the request's head, so the
/// request `without` serves is the one that arrived. (This is an outer
/// fallback, not a layer on `without`: a layer runs only for requests that
/// match one of its routes, and `/v2/agent-permissions/..` matches none.)
pub fn split_by_flag<S, Auth, R>(
    state: AgentPermissionsRouterState<S, Auth, R>,
    with: Router,
    without: Router,
) -> Router
where
    S: Send + Sync + 'static,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    Router::new().fallback(move |request: Request| {
        let split =
            may_be_agent_permissions(request.uri().path()).then(|| (state.clone(), with.clone()));
        let without = without.clone();
        let preflight = is_cors_preflight(&request);
        async move {
            let router = match split {
                None => without,
                // A browser sends a preflight without credentials, so it
                // can't name a caller whose flag to read. `with` answers it
                // as it answers any DSS route's; the request it precedes is
                // still split by the caller's flag.
                Some((_, with)) if preflight => with,
                Some((state, with)) => {
                    let mut head = head_of(&request);
                    let enabled = caller_enabled(&state, &mut head)
                        .instrument(tracing::info_span!("agent_permissions.split_by_flag"))
                        .await;
                    if enabled { with } else { without }
                }
            };
            match router.oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            }
        }
    })
}

/// Whether `request` is a CORS preflight: an `OPTIONS` naming the method
/// the browser wants to send. It never carries the caller's credentials.
fn is_cors_preflight(request: &Request) -> bool {
    request.method() == axum::http::Method::OPTIONS
        && request
            .headers()
            .contains_key(axum::http::header::ACCESS_CONTROL_REQUEST_METHOD)
}

/// A copy of `request`'s method, URI, version and headers, for reading the
/// caller without touching the request itself.
fn head_of(request: &Request) -> Parts {
    let mut head = Request::new(());
    *head.method_mut() = request.method().clone();
    *head.uri_mut() = request.uri().clone();
    *head.version_mut() = request.version();
    *head.headers_mut() = request.headers().clone();
    head.into_parts().0
}

/// Build the router; it serves absolute paths under `/agent-permissions`,
/// only to callers with [`agent_permissions_core::AGENT_PERMISSIONS_FLAG`] on.
pub fn router<S, Auth, R, T>(state: AgentPermissionsRouterState<S, Auth, R>) -> Router<T>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
    T: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/agent-permissions/catalog",
            get(get_catalog_handler::<S, Auth, R>),
        )
        .route(
            "/agent-permissions/agents/{agent_id}",
            get(get_agent_policy_handler::<S, Auth, R>),
        )
        .route(
            "/agent-permissions/agents/{agent_id}/policy",
            put(choose_policy_handler::<S, Auth, R>),
        )
        .route(
            "/agent-permissions/policies/{policy_id}/entries",
            put(edit_entries_handler::<S, Auth, R>),
        )
        .route_layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_flag::<S, Auth, R>,
        ))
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
pub async fn get_catalog_handler<S, Auth, R>(
    State(state): State<AgentPermissionsRouterState<S, Auth, R>>,
    _user: MacroAuthorizationExtractor<Auth, UserOnly>,
) -> Result<Json<CatalogView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    Ok(Json(state.service()?.catalog()))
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
pub async fn get_agent_policy_handler<S, Auth, R>(
    State(state): State<AgentPermissionsRouterState<S, Auth, R>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<AgentPolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    let view = state
        .service()?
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
pub async fn choose_policy_handler<S, Auth, R>(
    State(state): State<AgentPermissionsRouterState<S, Auth, R>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(agent_id): Path<Uuid>,
    Json(request): Json<ChoosePolicyRequest>,
) -> Result<Json<AgentPolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    let choice = request.into_choice()?;
    let user = user.authorization;
    let view = state
        .service()?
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
pub async fn edit_entries_handler<S, Auth, R>(
    State(state): State<AgentPermissionsRouterState<S, Auth, R>>,
    user: MacroAuthorizationExtractor<Auth, UserOnly>,
    Path(policy_id): Path<Uuid>,
    Json(changes): Json<EntryChanges>,
) -> Result<Json<PolicyView>, AgentPermissionApiError>
where
    S: AgentPermissions,
    Auth: MacroAuthorizationService,
    R: PermissionsRollout,
{
    let user = user.authorization;
    let view = state
        .service()?
        .edit_policy(
            &user.macro_user_id,
            set_by(&user),
            PolicyId(policy_id),
            changes,
        )
        .await?;
    Ok(Json(view))
}
