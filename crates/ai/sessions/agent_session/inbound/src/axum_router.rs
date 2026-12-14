//! Axum router and HTTP handlers exposing the agent session service.
//!
//! Every route authenticates its caller and then authorizes them with
//! [`AgentSessionAccessLevelExtractor`], checked before the handler body
//! runs: viewing a session, its log, or its queue needs `View`; controlling
//! it - sending, and editing or removing what is queued - needs `Edit`, which
//! the mention's channel holds, so whoever can prompt the bot through the
//! thread can prompt it here too; renaming, resizing, or deleting the session
//! needs `Owner`. Permission comes from the session's grants, sharing settings,
//! or originating document. Sharing changes also require actual session ownership.
//! Handlers only map
//! transport DTOs to domain types and call the [`AgentSessionService`]; they
//! make no authorization or business decisions of their own.
//!
//! The one exception is session creation: there is no session yet to resolve
//! access against, so `create_agent_session_handler` gates on the bot's own
//! facts - ownership, agent-hood, managedness - through [`BotDirectory`].

use std::sync::Arc;

use ai_billing_inbound::admission::AiAdmissionErrorBody;
use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use chrono::DateTime;
use chrono::Utc;
use entity_access_core::ports::EntityAccessService;
use entity_access_inbound::axum_extractors::AgentSessionAccessLevelExtractor;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use model_owner::Owner;
use nom::{
    IResult, Parser,
    branch::alt,
    bytes::complete::{tag, take_till1},
    character::complete::{char, one_of, satisfy},
    combinator::{all_consuming, cut, recognize},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use {
    agent_runtime_protocol_core::action::AgentAction,
    agent_runtime_protocol_core::action::AgentActionId,
    agent_runtime_protocol_core::action::PromptAttachment,
    agent_runtime_protocol_core::schema::v0::SystemEvent,
};
use {
    entity_access_core::models::EditAccessLevel, entity_access_core::models::OwnerAccessLevel,
    entity_access_core::models::ViewAccessLevel,
};
use {entity_registry_core::NonUserOwners, entity_registry_core::resolve_creation_principal};
use {
    macro_authorization_core::models::MacroAuthorization,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::ActingUser, macro_authorization_inbound::InternalOnly,
    macro_authorization_inbound::MacroAuthorizationExtractor,
    macro_authorization_inbound::MacroAuthorizationState,
    macro_authorization_inbound::UserBotOrHarness,
    macro_authorization_inbound::UserBotOrHarnessAuthorization,
    macro_authorization_inbound::UserOnly,
};

use agent_session_core::coding_preferences::CodingPreferences;
use agent_session_core::error::{AgentSessionError, NO_RUNTIME_ACCESS_CODE};
use agent_session_core::model::{
    AgentSession, AgentSessionId, AgentSessionPreview, ArchiveCause, ExternalSession, Message,
    SandboxSize, SessionBot, SessionSource, SessionStatus, SessionVisibility,
    StoredAgentSessionLog,
};
use agent_session_core::ports::{
    AgentSessionNotificationRecipient, BotDirectory, BotFacts, ControlDisposition, ControlEvent,
    ExternalSessionRequester, FirstPrompt, ManagedPersonaError, OpenExternalAgentSession,
    OpenManagedSession, RequestedExternalSession, SelectedPersona, SessionOpener, SessionThread,
    persona_for_owner,
};
use agent_session_core::service::AgentSessionService;
use bots_core::models::BotId;

#[cfg(test)]
mod test;

/// Link, channel, and team sharing routes.
pub mod sharing;

/// Routes associating pull requests with sessions.
pub mod pull_requests;

/// The agent and model the caller's new conversations start on.
pub mod agent_defaults;

/// Auto-archive defaults and per-session choices.
pub mod auto_archive;

/// Linking a session to the Macro task it works on.
pub mod task;

/// The caller's coding sessions waiting for them or stalled.
pub mod updates;

mod owned_purge;

/// Session-correlated activity read surface.
pub mod activity;

/// Live subagent runs read and stop surface.
pub mod subagents;

/// Shared state for the agent session router: the agent session service plus
/// the authorization state the request extractors authenticate against.
pub struct AgentSessionRouterState<T, Access, Auth> {
    service: Arc<T>,
    entity_access: Arc<Access>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<T, Access, Auth> AgentSessionRouterState<T, Access, Auth> {
    /// Create router state from a service, the entity access service its
    /// permission extractors resolve grants through, and authorization state.
    pub fn new(
        service: T,
        entity_access: Arc<Access>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            service: Arc::new(service),
            entity_access,
            authorization_state,
        }
    }
}

// Manual Clone impl so T doesn't need to be Clone (it's behind Arc).
impl<T, Access, Auth> Clone for AgentSessionRouterState<T, Access, Auth> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            entity_access: Arc::clone(&self.entity_access),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<T, Access, Auth> FromRef<AgentSessionRouterState<T, Access, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &AgentSessionRouterState<T, Access, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<T, Access, Auth> FromRef<AgentSessionRouterState<T, Access, Auth>> for Arc<Access> {
    fn from_ref(state: &AgentSessionRouterState<T, Access, Auth>) -> Self {
        Arc::clone(&state.entity_access)
    }
}

/// Shared state for the control routes: the recipient holding the session's
/// live resources, plus the authorization state the extractors run against.
pub struct AgentSessionControlState<R, Access, Auth> {
    recipient: Arc<R>,
    entity_access: Arc<Access>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<R, Access, Auth> AgentSessionControlState<R, Access, Auth> {
    /// Create control state from a recipient, the entity access service its
    /// permission extractors resolve grants through, and authorization state.
    pub fn new(
        recipient: Arc<R>,
        entity_access: Arc<Access>,
        authorization_state: MacroAuthorizationState<Auth>,
    ) -> Self {
        Self {
            recipient,
            entity_access,
            authorization_state,
        }
    }
}

// Manual Clone impl so R doesn't need to be Clone (it's behind Arc).
impl<R, Access, Auth> Clone for AgentSessionControlState<R, Access, Auth> {
    fn clone(&self) -> Self {
        Self {
            recipient: Arc::clone(&self.recipient),
            entity_access: Arc::clone(&self.entity_access),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<R, Access, Auth> FromRef<AgentSessionControlState<R, Access, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &AgentSessionControlState<R, Access, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

impl<R, Access, Auth> FromRef<AgentSessionControlState<R, Access, Auth>> for Arc<Access> {
    fn from_ref(state: &AgentSessionControlState<R, Access, Auth>) -> Self {
        Arc::clone(&state.entity_access)
    }
}

/// Build the read-only agent session router. Mount it under the path prefix
/// the composition root chooses, e.g. `/agent-sessions`.
///
/// Separate from [`agent_session_control_router`] because reads depend on the
/// session query service while controls depend on the live-session recipient.
pub fn agent_session_read_router<T, Access, Auth, S>(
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
            "/preview",
            post(preview_agent_sessions_handler::<T, Access, Auth>),
        )
        .route(
            "/{session_id}",
            get(get_agent_session_handler::<T, Access, Auth>),
        )
        .route(
            "/{session_id}/log",
            get(get_agent_session_log_handler::<T, Access, Auth>),
        )
        .route(
            "/{session_id}/log/folded",
            get(get_agent_session_folded_log_handler::<T, Access, Auth>),
        )
        .route(
            "/{session_id}/name",
            put(rename_agent_session_handler::<T, Access, Auth>),
        )
        .route(
            "/{session_id}/archived",
            put(set_agent_session_archived_handler::<T, Access, Auth>),
        )
        .with_state(state)
}

/// Build the agent session control router, mounted under the same prefix as
/// [`agent_session_read_router`].
///
/// Only mountable in the process that owns the sessions: every route here
/// reaches a live transport, which is in-memory state.
pub fn agent_session_control_router<R, Access, Auth, S>(
    state: AgentSessionControlState<R, Access, Auth>,
) -> Router<S>
where
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/{session_id}",
            delete(delete_agent_session_handler::<R, Access, Auth>),
        )
        // Only our services delete an account's sessions or purge one;
        // `require_internal` refuses everyone else, on any method, before the
        // path is parsed. Account deletion's path predates `/internal`.
        .route(
            "/user/{user_id}",
            delete(delete_user_sessions_handler::<R, Access, Auth>).layer(
                macro_authorization_inbound::require_internal(state.authorization_state.clone()),
            ),
        )
        .route(
            "/internal/{session_id}",
            delete(owned_purge::purge_owned_session_handler::<R, Access, Auth>).layer(
                macro_authorization_inbound::require_internal(state.authorization_state.clone()),
            ),
        )
        .route(
            "/{session_id}/control",
            post(control_agent_session_handler::<R, Access, Auth>),
        )
        .route(
            "/{session_id}/queue",
            get(get_agent_session_queue_handler::<R, Access, Auth>),
        )
        .route(
            "/{session_id}/queue/{action_id}",
            put(edit_queued_action_handler::<R, Access, Auth>)
                .delete(remove_queued_action_handler::<R, Access, Auth>),
        )
        .route(
            "/{session_id}/queue/{action_id}/steer",
            post(steer_queued_action_handler::<R, Access, Auth>),
        )
        .route(
            "/{session_id}/sandbox-size",
            put(put_agent_session_sandbox_size_handler::<R, Access, Auth>),
        )
        .with_state(state)
}

/// Account lifecycle endpoint: never grants cleanup authority to a user or harness token.
async fn delete_user_sessions_handler<R, Access, Auth>(
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    Path(user_id): Path<MacroUserIdStr<'static>>,
) -> Result<StatusCode, AgentSessionApiError>
where
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
{
    state.recipient.delete_user_sessions(user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Build the caller-default sandbox size router. Mount at `/agent-sandbox-size`.
pub fn agent_sandbox_size_router<T, Access, Auth, S>(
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
            "/agent-sandbox-size",
            get(get_agent_sandbox_size_handler::<T, Access, Auth>)
                .put(put_agent_sandbox_size_handler::<T, Access, Auth>),
        )
        .with_state(state)
}

/// Build the caller's coding preferences router. Mount at `/agent-coding-preferences`.
pub fn agent_coding_preferences_router<T, Access, Auth, S>(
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
            "/agent-coding-preferences",
            get(get_agent_coding_preferences_handler::<T, Access, Auth>)
                .put(put_agent_coding_preferences_handler::<T, Access, Auth>),
        )
        .with_state(state)
}

/// Transport error for agent session handlers.
#[derive(Debug)]
pub enum AgentSessionApiError {
    /// The domain rejected the operation.
    Domain(AgentSessionError),
}

impl From<AgentSessionError> for AgentSessionApiError {
    fn from(error: AgentSessionError) -> Self {
        Self::Domain(error)
    }
}

impl IntoResponse for AgentSessionApiError {
    fn into_response(self) -> Response {
        match self {
            // A session whose runtime is not attached is the everyday state of
            // a self-hosted agent: the operator's daemon dials on a trigger and
            // its bridge ends when the session goes quiet. Nothing is wrong
            // here, and nothing the caller does again right now will land, so it
            // answers 409 with a reason rather than a 500 that reads as a bug
            // and buries the one fact worth showing a user.
            Self::Domain(AgentSessionError::Admission(error)) => error.into_response(),
            Self::Domain(AgentSessionError::Disconnected(session_id)) => {
                tracing::info!(%session_id, "action refused: the session's runtime is not connected");
                (
                    StatusCode::CONFLICT,
                    "the agent's runtime is not connected to this session",
                )
                    .into_response()
            }
            // Nothing to open onto: the operator has to bring the runtime up
            // (or update it) before this bot's sessions can start from here.
            Self::Domain(AgentSessionError::RuntimeUnavailable(reason)) => {
                tracing::info!(reason, "open refused: the bot's runtime is unavailable");
                (StatusCode::CONFLICT, reason).into_response()
            }
            // Same class as a disconnected runtime: nothing is wrong, and
            // repeating the request will not land. The form the caller is
            // answering has already resolved (someone else answered, a stop
            // cancelled it, or the connection that asked is gone).
            Self::Domain(AgentSessionError::ElicitationNotPending(session_id)) => {
                tracing::info!(%session_id, "elicitation answer refused: nothing pending under that id");
                (
                    StatusCode::CONFLICT,
                    "the agent is not waiting on that question any more",
                )
                    .into_response()
            }
            Self::Domain(AgentSessionError::Forbidden) => {
                (StatusCode::FORBIDDEN, "forbidden").into_response()
            }
            // Its own code, so a client can tell a stopped agent from a
            // session it may not touch, and show why.
            Self::Domain(AgentSessionError::NoRuntimeAccess(reason)) => (
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({ "code": NO_RUNTIME_ACCESS_CODE, "error": reason })),
            )
                .into_response(),
            Self::Domain(
                AgentSessionError::InvalidSharing(message)
                | AgentSessionError::InvalidActivityQuery(message)
                | AgentSessionError::InvalidAgentDefaults(message),
            ) => (StatusCode::BAD_REQUEST, message).into_response(),
            Self::Domain(error @ AgentSessionError::SharingRefused) => {
                (StatusCode::FORBIDDEN, error.to_string()).into_response()
            }
            Self::Domain(AgentSessionError::SharingChanged) => (
                StatusCode::CONFLICT,
                "sharing changed; reload and try again",
            )
                .into_response(),
            Self::Domain(AgentSessionError::TeamSharing(error)) => {
                use permissions_types::share_permission::team_share::TeamSharePolicyError;
                let status = match error {
                    TeamSharePolicyError::MissingActor | TeamSharePolicyError::NotOwner => {
                        StatusCode::FORBIDDEN
                    }
                    TeamSharePolicyError::InvalidRevision => StatusCode::CONFLICT,
                    _ => StatusCode::BAD_REQUEST,
                };
                (status, error.to_string()).into_response()
            }
            // This replica is on its way out of a rolling deploy. The work
            // was not started, so the honest answer is "ask again" rather
            // than a 200 for a command that would have died with the
            // process: 503 with a retry hint, which is what the load
            // balancer's next pick will serve.
            Self::Domain(AgentSessionError::Draining(session_id)) => {
                tracing::info!(%session_id, "command refused: this replica is draining");
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    [(header::RETRY_AFTER, "1")],
                    "this replica is shutting down; retry",
                )
                    .into_response()
            }
            // Already dispatched, removed, or never queued: the caller's
            // entry is not waiting anymore, and there is no un-sending it.
            Self::Domain(error @ AgentSessionError::QueuedControlNotFound) => {
                (StatusCode::NOT_FOUND, error.to_string()).into_response()
            }
            Self::Domain(
                error @ (AgentSessionError::QueuedControlNotEditable
                | AgentSessionError::EmptyQueuedPrompt),
            ) => (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()).into_response(),
            Self::Domain(error @ AgentSessionError::ControlQueueFull(_)) => {
                (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()).into_response()
            }
            Self::Domain(
                error @ (AgentSessionError::TooManyPreviewIds(_)
                | AgentSessionError::TooManyPullRequests(_)
                | AgentSessionError::InvalidPullRequestUrl),
            ) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
            Self::Domain(
                error
                @ (AgentSessionError::Archived(_) | AgentSessionError::AnswersConversation(_)),
            ) => (StatusCode::CONFLICT, error.to_string()).into_response(),
            // Somebody else answered first, or the agent moved on: nothing to
            // answer anymore, and the transcript already shows how it went.
            Self::Domain(error @ AgentSessionError::PermissionRequestNotFound(_)) => {
                (StatusCode::CONFLICT, error.to_string()).into_response()
            }
            Self::Domain(error @ AgentSessionError::PermissionOptionUnknown(_)) => {
                (StatusCode::UNPROCESSABLE_ENTITY, error.to_string()).into_response()
            }
            Self::Domain(error) => {
                if let AgentSessionError::InvalidName(message) = error {
                    return (StatusCode::BAD_REQUEST, Json(message)).into_response();
                }
                (StatusCode::INTERNAL_SERVER_ERROR, "internal server error").into_response()
            }
        }
    }
}

/// Transport representation of a session's status, mirroring
/// [`SessionStatus`].
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionStatusDto {
    /// No status updates received.
    NoMessages,
    /// The last system event received from the runtime.
    Event {
        /// The wire name of the system event, e.g. `acp_ready`.
        #[schema(value_type = String)]
        event: SystemEvent,
    },
    /// The session disconnected without sending a closed event.
    Disconnected,
}

impl From<SessionStatus> for SessionStatusDto {
    fn from(status: SessionStatus) -> Self {
        match status {
            SessionStatus::NoMessages => Self::NoMessages,
            SessionStatus::Event(event) => Self::Event { event },
            SessionStatus::Disconnected => Self::Disconnected,
        }
    }
}

impl From<SessionStatusDto> for SessionStatus {
    fn from(status: SessionStatusDto) -> Self {
        match status {
            SessionStatusDto::NoMessages => Self::NoMessages,
            SessionStatusDto::Event { event } => Self::Event(event),
            SessionStatusDto::Disconnected => Self::Disconnected,
        }
    }
}

/// Request body for renaming an agent session.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RenameAgentSessionRequest {
    /// New user-facing name. Leading and trailing whitespace is discarded.
    pub name: String,
}

/// Request body for archiving or unarchiving an agent session.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetAgentSessionArchivedRequest {
    /// Archive the session, or restore it.
    pub archived: bool,
}

/// Request body for a control operation on a live session.
///
/// A wrapper around the operation rather than the bare enum so that fields
/// which are about the request rather than the operation have somewhere to go.
/// The acting user is deliberately not one of them: it comes from the caller's
/// credentials, so that a caller cannot attribute an operation to someone else.
///
/// Clients serialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ControlRequest {
    /// The id the caller already speculated this action under, when it has
    /// one. Adopted as the accepted id, so a client that renders the action
    /// optimistically promotes that entry in place instead of retracting it
    /// and re-speculating under a server id. Re-sending the same id is not a
    /// second action: see [`ControlResponse`].
    ///
    /// Named rather than flattened so it cannot collide with the action's own
    /// fields, which are tagged under `type`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<AgentActionId>,
    /// Why the agent is being asked. Only a runtime forwarding a triggered
    /// prompt may send it; a user's request carrying it is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub context: Option<trigger_context::TriggerContext>,
    /// The app tab the person typed this in (a UUID the tab keeps for its
    /// lifetime), so what the turn opens in the app reaches that tab only.
    /// Only a person's own request may send it; a runtime's is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<Uuid>,
    /// The operation to perform.
    #[serde(flatten)]
    pub action: AgentAction,
}

/// What accepting a control operation did with it, on the wire.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ControlStatusDto {
    /// The action reached the agent's runtime.
    Sent,
    /// A turn was running; the action waits in the session's queue and
    /// dispatches when that turn ends. Until then `GET .../queue` lists it,
    /// and it can be edited or removed under its action id.
    Queued,
}

impl From<ControlDisposition> for ControlStatusDto {
    fn from(disposition: ControlDisposition) -> Self {
        match disposition {
            ControlDisposition::Sent => Self::Sent,
            ControlDisposition::Queued => Self::Queued,
        }
    }
}

/// Response body for a control operation.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ControlResponse {
    /// Matches `requestId` on the folded message this action derives once it
    /// dispatches, and names the queue entry until then. The caller's own
    /// `actionId` when it supplied one; a freshly minted id otherwise.
    pub action_id: AgentActionId,
    /// Whether the action went out or waits in the queue.
    pub status: ControlStatusDto,
}

// The queue entry's wire shape lives in the domain (`QueuedActionDto`,
// re-exported here) because two transports serve it byte-identically: this
// router's GET and the realtime queue snapshot.
pub use agent_session_core::model::QueuedActionDto;

/// Response body for a session's queue: everything waiting, oldest first.
///
/// A wrapper rather than a bare array so that anything which is about the
/// response rather than about an entry has somewhere to go later without
/// breaking every client.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionQueueResponse {
    /// The waiting actions, in dispatch order.
    pub entries: Vec<QueuedActionDto>,
}

/// Request body for editing a queued prompt.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EditQueuedActionRequest {
    /// The new raw prompt text, replacing the old wholesale. Never blank: a
    /// prompt with nothing to say is a removal, and there is an endpoint for
    /// that.
    #[schema(min_length = 1)]
    pub prompt: String,
}

/// Response body describing an agent session.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionResponse {
    /// The session id.
    pub id: Uuid,
    /// User-facing session name.
    pub name: String,
    /// Who or what archived the session, or `None` while it is active. An archived session is
    /// read-only.
    pub archived_by: Option<ArchiveCause>,
    /// When the session was archived, or `None` while it is active.
    pub archived_at: Option<DateTime<Utc>>,
    /// The user who created and owns the session.
    pub owner_id: String,
    /// Whether the caller may drive the session - prompt it, answer its
    /// questions, stop it - rather than only watch. Edit access; the
    /// creator owns the session, so a create response always says so.
    pub can_edit: bool,
    /// The root message of the thread the session was created from, if any.
    pub thread_id: Option<Uuid>,
    /// The channel or document `thread_id` lives in, when the session was
    /// spawned from a thread.
    pub thread_parent: Option<messages_core::models::MessageParent>,
    /// The channel `thread_id` lives in, when the session was spawned from a
    /// channel thread. Derived from `thread_parent`.
    pub thread_channel_id: Option<Uuid>,
    /// The exact message that invoked the bot, if any.
    pub originating_message_id: Option<Uuid>,
    /// The bot running the agent.
    pub bot_id: Uuid,
    /// Model slug.
    pub model: String,
    /// Harness slug.
    pub harness: String,
    /// The repository the session works with, when one was stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_url: Option<String>,
    /// The session's linked pull request.
    pub pull_request_url: Option<String>,
    /// The Macro task the session was linked to.
    pub task_id: Option<String>,
    /// The directory the session's harness runs in on its runtime.
    pub workspace: String,
    /// Compute tier of the managed sandbox.
    pub sandbox_size: SandboxSize,
    /// Instructions the session's runtime works under, when any were stated
    /// at creation. Absent otherwise, so existing payloads are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions: Option<String>,
    /// The ACP session id, if one exists.
    pub acp_session_id: Option<String>,
    /// The session's status.
    pub status: SessionStatusDto,
    /// What opened the session: who or what started it, and what it is about.
    /// `unknown` when nothing recorded it.
    #[serde(default)]
    pub origin: trigger_context::TriggerOrigin,
    /// The external provider serving this session, when one does. Absent for
    /// sandboxed sessions, so existing payloads are byte-identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<ExternalSessionResponse>,
    /// The agent the session's runtime is running still holds a Macro
    /// credential the session has since replaced: its Macro calls are
    /// rejected until the runtime relaunches it, which it does before a
    /// prompt that finds the agent idle. Omitted while false, so existing
    /// payloads are unchanged.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub runtime_credential_stale: bool,
    /// When the session was created.
    pub created_at: DateTime<Utc>,
    /// When the session was last modified.
    pub modified_at: DateTime<Utc>,
}

/// The provider-side identity of an externally-served session.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExternalSessionResponse {
    /// Which provider serves the session, e.g. `cursor`.
    pub provider: String,
    /// The provider's display name for the agent, when it reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The agent's page on the provider's site, for a client to link out to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl From<ExternalSession> for ExternalSessionResponse {
    fn from(external: ExternalSession) -> Self {
        Self {
            provider: external.provider,
            name: external.external_name,
            url: external.external_url,
        }
    }
}

impl AgentSessionResponse {
    /// Describe `session` to a caller whose edit access is `can_edit`.
    pub fn new(session: AgentSession, can_edit: bool) -> Self {
        let thread_channel_id = match &session.thread_parent {
            Some(messages_core::models::MessageParent::Channel(channel_id)) => Some(*channel_id),
            Some(
                messages_core::models::MessageParent::Document(_)
                | messages_core::models::MessageParent::Call(_)
                | messages_core::models::MessageParent::Initiative(_)
                | messages_core::models::MessageParent::CrmCompany(_)
                | messages_core::models::MessageParent::CrmContact(_),
            )
            | None => None,
        };
        Self {
            id: session.id.as_uuid(),
            name: session.name,
            archived_by: session.archived.map(|archive| archive.by),
            archived_at: session.archived.map(|archive| archive.at),
            owner_id: session.owner_id.to_string(),
            can_edit,
            thread_id: session.thread_id,
            thread_parent: session.thread_parent,
            thread_channel_id,
            originating_message_id: session.originating_message_id,
            bot_id: session.bot_id.as_uuid(),
            model: session.model,
            harness: session.harness,
            repo_url: session.repo_url,
            pull_request_url: session.pull_request_url,
            task_id: session.task_id,
            workspace: session.workspace,
            sandbox_size: session.sandbox_size,
            instructions: session.instructions,
            acp_session_id: session.acp_session_id.map(|id| id.to_string()),
            external: session.external.map(Into::into),
            status: session.status.into(),
            origin: session.origin,
            runtime_credential_stale: session.runtime_credential_stale,
            created_at: session.created_at,
            modified_at: session.modified_at,
        }
    }
}

#[utoipa::path(
    get,
    path = "/agent-sessions/{session_id}",
    tag = "agent-sessions",
    operation_id = "get_agent_session",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    responses(
        (status = 200, body = AgentSessionResponse),
        (status = 401, body = String, description = "the session exists but is not this caller's"),
        (status = 403, body = String),
        (
            status = 404,
            body = String,
            description = "no session with this id: not created yet, or deleted since"
        ),
        (status = 500, body = String),
    )
)]
/// Get an agent session by id.
///
/// A caller holding no grant is answered 401; an id with no session behind it
/// at all is answered 404. They used to be the same answer, which left a
/// client that read a session before its create had landed unable to tell a
/// race it should retry from a refusal it should not.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn get_agent_session_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    Path(session_id): Path<Uuid>,
) -> Result<Json<AgentSessionResponse>, AgentSessionApiError> {
    let session = state
        .service
        .get_session(AgentSessionId::new_from_uuid(session_id))
        .await?;
    let can_edit = !session.is_archived()
        && access
            .entity_access_receipt
            .entity_permission()
            .satisfies::<EditAccessLevel>();

    Ok(Json(AgentSessionResponse::new(session, can_edit)))
}

/// Request body for `POST /agent-sessions/preview`.
///
/// Clients serialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAgentSessionsRequest {
    /// The sessions to preview. Duplicates are collapsed server-side; at most
    /// [`MAX_PREVIEW_SESSION_IDS`](agent_session_core::model::MAX_PREVIEW_SESSION_IDS)
    /// distinct ids per request.
    pub session_ids: Vec<Uuid>,
}

/// Response body for `POST /agent-sessions/preview`: one entry per distinct
/// requested id, in no particular order.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAgentSessionsResponse {
    /// What the caller may see of each requested session.
    pub previews: Vec<AgentSessionPreviewDto>,
}

/// What one requested id resolved to, on the wire.
///
/// Tagged the same way the chat and document preview endpoints tag theirs
/// (`type` in `access` / `no_access` / `does_not_exist`), so a client that
/// renders those chips can render this one with the same branch.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentSessionPreviewDto {
    /// The caller may view the session.
    Access(Box<AgentSessionPreviewData>),
    /// The session exists but the caller holds no grant on it.
    NoAccess(WithAgentSessionId),
    /// No session with this id exists.
    DoesNotExist(WithAgentSessionId),
}

/// Just a session id, for the preview variants that carry nothing else.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithAgentSessionId {
    /// The session id.
    pub id: Uuid,
}

/// The fields a chip renders for a session the caller may view.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionPreviewData {
    /// The session id.
    pub id: Uuid,
    /// User-facing session name.
    pub name: String,
    /// The user who owns the session.
    pub owner_id: String,
    /// The bot running the agent.
    pub bot_id: Uuid,
    /// Minimal identity of the session's bot, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<SessionBot>,
    /// The session's last known status.
    pub status: SessionStatusDto,
    /// When the session was created.
    pub created_at: DateTime<Utc>,
    /// When the session was last modified.
    pub modified_at: DateTime<Utc>,
}

impl From<AgentSessionPreview> for AgentSessionPreviewDto {
    fn from(preview: AgentSessionPreview) -> Self {
        match preview {
            AgentSessionPreview::Access(data) => Self::Access(Box::new(AgentSessionPreviewData {
                id: data.id.as_uuid(),
                name: data.name,
                owner_id: data.owner_id.to_string(),
                bot_id: data.bot_id.as_uuid(),
                bot: data.bot,
                status: data.status.into(),
                created_at: data.created_at,
                modified_at: data.modified_at,
            })),
            AgentSessionPreview::NoAccess(id) => {
                Self::NoAccess(WithAgentSessionId { id: id.as_uuid() })
            }
            AgentSessionPreview::DoesNotExist(id) => {
                Self::DoesNotExist(WithAgentSessionId { id: id.as_uuid() })
            }
        }
    }
}

#[utoipa::path(
    post,
    path = "/agent-sessions/preview",
    tag = "agent-sessions",
    operation_id = "preview_agent_sessions",
    request_body = PreviewAgentSessionsRequest,
    responses(
        (status = 200, body = PreviewAgentSessionsResponse),
        (status = 400, body = String, description = "more than the maximum number of session ids"),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Preview a batch of agent sessions for rendering chips.
///
/// No per-id access extractor: a chip has to render for a session the caller
/// cannot open, so access is answered per id in the body rather than
/// enforced on the request. The caller learns the fields a chip shows for
/// sessions they may view, and only existence for the rest.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn preview_agent_sessions_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Json(request): Json<PreviewAgentSessionsRequest>,
) -> Result<Json<PreviewAgentSessionsResponse>, AgentSessionApiError> {
    let previews = state
        .service
        .preview_sessions(
            &caller.authorization.user.macro_user_id,
            request
                .session_ids
                .into_iter()
                .map(AgentSessionId::new_from_uuid)
                .collect(),
        )
        .await?;
    Ok(Json(PreviewAgentSessionsResponse {
        previews: previews.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/agent-sessions/{session_id}/name",
    tag = "agent-sessions",
    operation_id = "rename_agent_session",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = RenameAgentSessionRequest,
    responses(
        (status = 204),
        (status = 400, body = String),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 409, body = String, description = "The session is archived"),
        (status = 500, body = String),
    )
)]
/// Rename an agent session.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn rename_agent_session_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    Path(session_id): Path<Uuid>,
    Json(request): Json<RenameAgentSessionRequest>,
) -> Result<StatusCode, AgentSessionApiError> {
    state
        .service
        .rename_session(&access.entity_access_receipt, &request.name)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put,
    path = "/agent-sessions/{session_id}/archived",
    tag = "agent-sessions",
    operation_id = "set_agent_session_archived",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = SetAgentSessionArchivedRequest,
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 409, body = String, description = "The session answers an agent conversation"),
        (status = 500, body = String),
    )
)]
/// Archive or unarchive an agent session.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn set_agent_session_archived_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    Path(session_id): Path<Uuid>,
    Json(request): Json<SetAgentSessionArchivedRequest>,
) -> Result<StatusCode, AgentSessionApiError> {
    state
        .service
        .set_archived(&access.entity_access_receipt, request.archived)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Confine a harness caller to the sessions its own daemon serves.
///
/// The access extractor already proved the caller owns the session, but owning
/// it is not enough for a harness: a harness that merely acts for a user could
/// otherwise drive, resize or delete a session a *different* harness serves
/// for that same user (and reach managed sessions no daemon serves at all).
/// User and bot callers are unrestricted here - their reach is the access
/// extractor's call. A harness may act only when the session's bot binds to it.
async fn ensure_harness_serves_session<R: AgentSessionNotificationRecipient>(
    caller: &UserBotOrHarnessAuthorization,
    recipient: &R,
    session_id: AgentSessionId,
) -> Result<(), AgentSessionApiError> {
    let UserBotOrHarnessAuthorization::Harness(harness) = caller else {
        return Ok(());
    };
    if recipient.session_harness(session_id).await? != Some(harness.harness_id) {
        return Err(AgentSessionError::Forbidden.into());
    }
    Ok(())
}

/// Who is asking, as control policy tells them apart. A user's credential
/// used by a program (a code-mode run, or a token signed for an agent or a
/// routine's run) is `Program`: it acts for the user but sits in no
/// app tab. The app itself may hold a session or a bearer token.
pub(crate) fn control_principal(
    caller: &UserBotOrHarnessAuthorization,
    headers: &axum::http::HeaderMap,
) -> agent_session_core::control::ControlPrincipal {
    use agent_session_core::control::ControlPrincipal;

    match caller {
        UserBotOrHarnessAuthorization::User(user)
            if macro_authorization_inbound::is_program_run(user.attribution(), headers) =>
        {
            ControlPrincipal::Program
        }
        UserBotOrHarnessAuthorization::User(_) => ControlPrincipal::User,
        authorization => ControlPrincipal::Runtime(
            authorization
                .acting_user()
                .map(|user| user.macro_user_id.clone()),
        ),
    }
}

#[utoipa::path(
    post,
    path = "/agent-sessions/{session_id}/control",
    tag = "agent-sessions",
    operation_id = "control_agent_session",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = ControlRequest,
    responses(
        (
            status = 200,
            body = ControlResponse,
            description = "Accepted. `sent` reached the runtime; `queued` waits for the \
                           running turn to end and can be edited or removed meanwhile."
        ),
        (status = 401, body = String),
        (status = 402, description = "AI allowance exhausted", body = AiAdmissionErrorBody),
        (status = 403, body = String),
        (status = 422, body = String),
        (status = 500, body = String),
        (status = 503, description = "AI usage validation unavailable, or replica draining; retry later",
            content(
                (AiAdmissionErrorBody = "application/json"),
                (String = "text/plain"),
            )
        ),
    )
)]
/// Perform a control operation on a live agent session.
///
/// Edit access suffices: whoever can prompt the bot through its thread can
/// prompt it here.
///
/// A caller may name the action with `actionId`; the response echoes it.
/// Re-posting an id the session still holds queued or in flight reports that
/// action's status rather than accepting a duplicate.
#[tracing::instrument(
    skip_all,
    fields(
        session_id = %session_id,
        agent.action.name = req.action.as_ref(),
    ),
    err(Debug)
)]
pub async fn control_agent_session_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: AgentSessionAccessLevelExtractor<EditAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path(session_id): Path<Uuid>,
    headers: axum::http::HeaderMap,
    Json(req): Json<ControlRequest>,
) -> Result<Json<ControlResponse>, AgentSessionApiError> {
    ensure_harness_serves_session(
        &caller.authorization,
        state.recipient.as_ref(),
        AgentSessionId::new_from_uuid(session_id),
    )
    .await?;

    let principal = control_principal(&caller.authorization, &headers);

    let accepted = state
        .recipient
        .control_event(
            AgentSessionId::new_from_uuid(session_id),
            ControlEvent::authorized(
                req.action,
                req.action_id,
                req.context,
                req.client_id
                    .map(agent_session_core::model::UiClientId::from_uuid),
                principal,
                access.entity_access_receipt,
            )?,
        )
        .await?;

    Ok(Json(ControlResponse {
        action_id: accepted.action_id,
        status: accepted.disposition.into(),
    }))
}

#[utoipa::path(
    get,
    path = "/agent-sessions/{session_id}/queue",
    tag = "agent-sessions",
    operation_id = "get_agent_session_queue",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    responses(
        (status = 200, body = AgentSessionQueueResponse),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// The actions waiting to dispatch in this session, oldest first.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn get_agent_session_queue_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path(session_id): Path<Uuid>,
) -> Result<Json<AgentSessionQueueResponse>, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;

    let entries = state.recipient.queued_controls(session_id).await?;
    Ok(Json(AgentSessionQueueResponse {
        entries: entries.into_iter().map(Into::into).collect(),
    }))
}

#[utoipa::path(
    put,
    path = "/agent-sessions/{session_id}/queue/{action_id}",
    tag = "agent-sessions",
    operation_id = "edit_queued_action",
    params(
        ("session_id" = Uuid, Path, description = "ID of the agent session"),
        ("action_id" = Uuid, Path, description = "ID the action was accepted under"),
    ),
    request_body = EditQueuedActionRequest,
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 404, body = String, description = "Already dispatched or never queued"),
        (status = 422, body = String, description = "The queued action carries no text"),
        (status = 500, body = String),
    )
)]
/// Replace a queued prompt's text before it dispatches.
#[tracing::instrument(
    skip_all,
    fields(session_id = %session_id, %action_id),
    err(Debug)
)]
pub async fn edit_queued_action_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<EditAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    headers: axum::http::HeaderMap,
    Path((session_id, action_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<EditQueuedActionRequest>,
) -> Result<StatusCode, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;
    if request.prompt.trim().is_empty() {
        return Err(AgentSessionError::EmptyQueuedPrompt.into());
    }

    let actor = caller
        .authorization
        .acting_user()
        .map(|user| user.macro_user_id.clone());
    state
        .recipient
        .edit_queued_control(
            session_id,
            AgentActionId::from_uuid(action_id),
            request.prompt,
            actor,
            control_principal(&caller.authorization, &headers).prompter(),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/agent-sessions/{session_id}/queue/{action_id}",
    tag = "agent-sessions",
    operation_id = "remove_queued_action",
    params(
        ("session_id" = Uuid, Path, description = "ID of the agent session"),
        ("action_id" = Uuid, Path, description = "ID the action was accepted under"),
    ),
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 404, body = String, description = "Already dispatched or never queued"),
        (status = 500, body = String),
    )
)]
/// Remove a queued action before it dispatches. There is no un-sending: an
/// action that already went out answers 404.
#[tracing::instrument(
    skip_all,
    fields(session_id = %session_id, %action_id),
    err(Debug)
)]
pub async fn remove_queued_action_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<EditAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path((session_id, action_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;

    let actor = caller
        .authorization
        .acting_user()
        .map(|user| user.macro_user_id.clone());
    state
        .recipient
        .remove_queued_control(session_id, AgentActionId::from_uuid(action_id), actor)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/agent-sessions/{session_id}/queue/{action_id}/steer",
    tag = "agent-sessions",
    operation_id = "steer_queued_action",
    params(
        ("session_id" = Uuid, Path, description = "ID of the agent session"),
        ("action_id" = Uuid, Path, description = "ID the action was accepted under"),
    ),
    responses(
        (status = 204),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 404, body = String, description = "Already dispatched or never queued"),
        (status = 500, body = String),
    )
)]
/// Run a queued action next. Moves it ahead of the rest of the queue and
/// cancels the turn in flight, so this entry dispatches when that turn ends.
#[tracing::instrument(
    skip_all,
    fields(session_id = %session_id, %action_id),
    err(Debug)
)]
pub async fn steer_queued_action_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<EditAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path((session_id, action_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;

    let actor = caller
        .authorization
        .acting_user()
        .map(|user| user.macro_user_id.clone());
    state
        .recipient
        .steer_queued_control(session_id, AgentActionId::from_uuid(action_id), actor)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete,
    path = "/agent-sessions/{session_id}",
    tag = "agent-sessions",
    operation_id = "delete_agent_session",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    responses(
        (status = 200),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// Delete an agent session and its live resources.
#[tracing::instrument(skip_all, fields(session_id = %session_id), err(Debug))]
pub async fn delete_agent_session_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path(session_id): Path<Uuid>,
) -> Result<StatusCode, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;

    state.recipient.session_deleted(session_id).await?;

    Ok(StatusCode::OK)
}

/// Request or response body for a named sandbox size.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SandboxSizeBody {
    /// Named compute tier.
    pub size: SandboxSize,
}

#[utoipa::path(
    put,
    path = "/agent-sessions/{session_id}/sandbox-size",
    tag = "agent-sessions",
    operation_id = "put_agent_session_sandbox_size",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    request_body = SandboxSizeBody,
    responses(
        (status = 200, body = SandboxSizeBody),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// Resize this session's sandbox and remember the size as the owner's default.
#[tracing::instrument(skip_all, fields(session_id = %session_id, size = %req.size), err(Debug))]
pub async fn put_agent_session_sandbox_size_handler<
    R: AgentSessionNotificationRecipient,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<OwnerAccessLevel, Access, Auth>,
    State(state): State<AgentSessionControlState<R, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    Path(session_id): Path<Uuid>,
    Json(req): Json<SandboxSizeBody>,
) -> Result<Json<SandboxSizeBody>, AgentSessionApiError> {
    let session_id = AgentSessionId::new_from_uuid(session_id);
    ensure_harness_serves_session(&caller.authorization, state.recipient.as_ref(), session_id)
        .await?;

    state
        .recipient
        .set_sandbox_size(session_id, req.size)
        .await?;
    Ok(Json(req))
}

#[utoipa::path(
    get,
    path = "/agent-sandbox-size",
    tag = "agent-sessions",
    operation_id = "get_agent_sandbox_size",
    responses(
        (status = 200, body = SandboxSizeBody),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Read the caller's default sandbox size for new `@coder` sessions.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn get_agent_sandbox_size_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
) -> Result<Json<SandboxSizeBody>, AgentSessionApiError> {
    let size = state
        .service
        .user_sandbox_size(&caller.authorization.user.macro_user_id)
        .await?;
    Ok(Json(SandboxSizeBody { size }))
}

#[utoipa::path(
    put,
    path = "/agent-sandbox-size",
    tag = "agent-sessions",
    operation_id = "put_agent_sandbox_size",
    request_body = SandboxSizeBody,
    responses(
        (status = 200, body = SandboxSizeBody),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Set the caller's default sandbox size for the next `@coder` mention.
#[tracing::instrument(
    skip_all,
    fields(size = %req.size),
    err(Debug)
)]
pub async fn put_agent_sandbox_size_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Json(req): Json<SandboxSizeBody>,
) -> Result<Json<SandboxSizeBody>, AgentSessionApiError> {
    state
        .service
        .set_user_sandbox_size(&caller.authorization.user.macro_user_id, req.size)
        .await?;
    Ok(Json(req))
}

/// Request or response body for the caller's coding preferences.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CodingPreferencesBody {
    /// Whether new coding sessions research prior work and link a Macro task.
    pub create_tasks: bool,
    /// Whether new coding sessions deliver their work as a pull request.
    pub open_pull_requests: bool,
}

impl From<CodingPreferences> for CodingPreferencesBody {
    fn from(preferences: CodingPreferences) -> Self {
        Self {
            create_tasks: preferences.create_tasks,
            open_pull_requests: preferences.open_pull_requests,
        }
    }
}

impl From<CodingPreferencesBody> for CodingPreferences {
    fn from(body: CodingPreferencesBody) -> Self {
        Self {
            create_tasks: body.create_tasks,
            open_pull_requests: body.open_pull_requests,
        }
    }
}

#[utoipa::path(
    get,
    path = "/agent-coding-preferences",
    tag = "agent-sessions",
    operation_id = "get_agent_coding_preferences",
    responses(
        (status = 200, body = CodingPreferencesBody),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Read what the caller's new coding sessions are told to do beyond their assignment.
#[tracing::instrument(skip_all, err(Debug))]
pub async fn get_agent_coding_preferences_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
) -> Result<Json<CodingPreferencesBody>, AgentSessionApiError> {
    let preferences = state
        .service
        .user_coding_preferences(&caller.authorization.user.macro_user_id)
        .await?;
    Ok(Json(preferences.into()))
}

#[utoipa::path(
    put,
    path = "/agent-coding-preferences",
    tag = "agent-sessions",
    operation_id = "put_agent_coding_preferences",
    request_body = CodingPreferencesBody,
    responses(
        (status = 200, body = CodingPreferencesBody),
        (status = 401, body = String),
        (status = 500, body = String),
    )
)]
/// Replace the caller's coding preferences.
#[tracing::instrument(
    skip_all,
    fields(
        create_tasks = req.create_tasks,
        open_pull_requests = req.open_pull_requests,
    ),
    err(Debug)
)]
pub async fn put_agent_coding_preferences_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, ActingUser>,
    Json(req): Json<CodingPreferencesBody>,
) -> Result<Json<CodingPreferencesBody>, AgentSessionApiError> {
    state
        .service
        .set_user_coding_preferences(&caller.authorization.user.macro_user_id, req.into())
        .await?;
    Ok(Json(req))
}

/// One entry of a session's protocol log.
///
/// Serializes as `{"userId": ..., "direction": ..., "content": ...}` - the
/// frame's own two fields, flattened in beside the attribution, which is the
/// same shape a recorded session's JSONL carries. A reader can deserialize the
/// `direction`/`content` pair straight back into the fold's own log type
/// rather than through a transport vocabulary of its own.
///
/// `agentSessionId` is not repeated per entry: every entry in a response
/// belongs to the session named once at the top.
///
/// `Deserialize` is for the wire-contract tests only - nothing server-side
/// decodes its own response type.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AgentSessionLogEntryDto {
    /// Durable transport row identity; together with `createdAt`, its order cursor.
    pub id: Uuid,
    /// When the log recorded the frame.
    ///
    /// The frame itself carries no time, so this comes from the log row. It is
    /// what a reader has to order these against anything else it is showing
    /// beside them - the fold derives an order among the messages of one
    /// session and nothing more.
    #[serde(rename = "createdAt")]
    pub created_at: DateTime<Utc>,
    /// The user whose action produced the frame, absent when no user did.
    ///
    /// Only prompts carry one, and only when the frame was attributed at the
    /// time - a replayed or recorded session's are anonymous.
    #[serde(rename = "userId", skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// The frame: `direction` and the protocol envelope under `content`.
    ///
    /// Serialized by [`Message`] itself rather than rebuilt field by field, so
    /// the bytes on the wire are exactly what the fold's own log type reads
    /// back. [`LogFrameDto`] describes the two fields that produces.
    #[serde(flatten)]
    #[schema(value_type = LogFrameDto)]
    pub message: Message,
}

/// The two fields [`AgentSessionLogEntryDto`] flattens in.
///
/// Schema only. Nothing constructs one: the entry serializes through
/// [`Message`], and this exists so the generated clients see `direction` and
/// `content` as named fields instead of an open map. A hand-built copy could
/// drift from the fold's wire format, and the point of the endpoint is that it
/// cannot - so this describes that format without being able to produce it.
#[derive(Debug, Serialize, ToSchema)]
pub struct LogFrameDto {
    /// Which way the frame travelled.
    pub direction: LogDirectionDto,
    /// The protocol envelope, verbatim. Opaque here: it is Agent Runtime
    /// Protocol, whose shape belongs to the fold rather than this endpoint.
    #[schema(value_type = Object)]
    pub content: serde_json::Value,
}

/// Which way a logged frame travelled, mirroring [`Message`]'s discriminant.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogDirectionDto {
    /// Trusted system-event invocation, separate from user prompts.
    Notification,
    /// Runtime → server.
    ToServer,
    /// Server → runtime.
    ToRuntime,
}

impl From<StoredAgentSessionLog> for AgentSessionLogEntryDto {
    fn from(stored: StoredAgentSessionLog) -> Self {
        Self {
            id: stored.id,
            created_at: stored.created_at,
            user_id: stored.entry.user_id.map(|user| user.to_string()),
            message: stored.entry.content,
        }
    }
}

/// Response body for one session's raw protocol log.
///
/// A wrapper rather than a bare array so that anything which is about the
/// response rather than about a frame has somewhere to go later without
/// breaking every client.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionLogResponse {
    /// The agent whose messages the log derives.
    ///
    /// Here because a client renders those messages and cannot otherwise work
    /// out who sent them: the sender of an agent message is this session's
    /// bot, and nothing else names it.
    pub bot: SessionBot,
    /// Effective history in ascending `(createdAt, id)` order.
    /// The first row is the inclusive history boundary cursor: buffered rows
    /// before it are obsolete. Reconcile snapshot overlap by row ID, never content.
    /// An empty history has no boundary or overlapping rows.
    pub entries: Vec<AgentSessionLogEntryDto>,
}

#[utoipa::path(
    get,
    path = "/agent-sessions/{session_id}/log",
    tag = "agent-sessions",
    operation_id = "get_agent_session_log",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    responses(
        (status = 200, body = AgentSessionLogResponse),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// The raw protocol log of one agent session.
///
/// Served unfolded from the latest successful load initialization, or the
/// beginning when no load succeeded. Consumers stage load attempts so failed
/// or interrupted replay does not become visible conversation content.
///
/// An unknown session is an error: the response has to name the session's
/// agent, and a session that never existed has none to name.
#[tracing::instrument(
    skip_all,
    fields(
        session_id = %session_id,
        agent.session.log.rows = tracing::field::Empty,
    ),
    err(Debug)
)]
pub async fn get_agent_session_log_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    Path(session_id): Path<Uuid>,
) -> Result<Json<AgentSessionLogResponse>, AgentSessionApiError> {
    let log = state
        .service
        .session_log(AgentSessionId::new_from_uuid(session_id))
        .await?;

    // How much history this response carries. Without it the endpoint's
    // latency cannot be read against the size of the session that produced
    // it, and "is this slow because the session is huge" costs a trip to the
    // database to answer.
    tracing::Span::current().record("agent.session.log.rows", log.entries.len());

    Ok(Json(AgentSessionLogResponse {
        bot: log.bot,
        entries: log.entries.into_iter().map(Into::into).collect(),
    }))
}

/// Response body for one session's folded log.
#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentSessionFoldedLogResponse {
    /// The agent whose messages these are; it sent every agent message.
    pub bot: SessionBot,
    /// The conversation, oldest first: prompts, replies, tool calls and their
    /// results, plans, permission requests and how each turn ended. Each
    /// element is a `FoldedMessage` from the fold's TypeScript contract,
    /// which the SDK exports; the schema is opaque here because those types
    /// are described with specta rather than utoipa.
    #[schema(value_type = Vec<Object>)]
    pub messages: Vec<agent_fold_inbound::wire::FoldedMessage>,
}

#[utoipa::path(
    get,
    path = "/agent-sessions/{session_id}/log/folded",
    tag = "agent-sessions",
    operation_id = "get_agent_session_folded_log",
    params(("session_id" = Uuid, Path, description = "ID of the agent session")),
    responses(
        (status = 200, body = AgentSessionFoldedLogResponse),
        (status = 401, body = String),
        (status = 403, body = String),
        (status = 500, body = String),
    )
)]
/// One agent session's history folded into renderable messages: the same
/// fold the web client runs over [`get_agent_session_log_handler`]'s frames.
///
/// For readers that do not run the fold themselves, such as SDK programs and
/// agents reading another session's history.
#[tracing::instrument(
    skip_all,
    fields(
        session_id = %session_id,
        agent.session.folded_log.messages = tracing::field::Empty,
    ),
    err(Debug)
)]
pub async fn get_agent_session_folded_log_handler<
    T: AgentSessionService,
    Access: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    _access: AgentSessionAccessLevelExtractor<ViewAccessLevel, Access, Auth>,
    State(state): State<AgentSessionRouterState<T, Access, Auth>>,
    Path(session_id): Path<Uuid>,
) -> Result<Json<AgentSessionFoldedLogResponse>, AgentSessionApiError> {
    let session = AgentSessionId::new_from_uuid(session_id);
    let log = state.service.folded_session_log(session).await?;
    tracing::Span::current().record("agent.session.folded_log.messages", log.messages.len());

    Ok(Json(AgentSessionFoldedLogResponse {
        bot: log.bot,
        messages: log
            .messages
            .into_iter()
            .map(|message| agent_fold_inbound::wire::FoldedMessage::new(session, message))
            .collect(),
    }))
}

/// Shared state for the create route: the opener that owns session-opening
/// semantics, the bot directory that gates it, and the authorization state the
/// extractor runs against.
///
/// Nothing about the gateway: a runtime dials once per bot, at an address its
/// own configuration names, so creating a session says nothing about where to
/// connect.
pub struct CreateSessionState<Opener, Bots, Requests, Controls, Auth> {
    opener: Arc<Opener>,
    bots: Arc<Bots>,
    requests: Arc<Requests>,
    /// Delivers the first prompt to a session its operator's runtime opened.
    controls: Arc<Controls>,
    authorization_state: MacroAuthorizationState<Auth>,
    non_user_owners: NonUserOwners,
}

impl<Opener, Bots, Requests, Controls, Auth>
    CreateSessionState<Opener, Bots, Requests, Controls, Auth>
{
    /// Create route state.
    pub fn new(
        opener: Arc<Opener>,
        bots: Arc<Bots>,
        requests: Arc<Requests>,
        controls: Arc<Controls>,
        authorization_state: MacroAuthorizationState<Auth>,
        non_user_owners: NonUserOwners,
    ) -> Self {
        Self {
            opener,
            bots,
            requests,
            controls,
            authorization_state,
            non_user_owners,
        }
    }
}

// Manual Clone impl so the ports don't need to be Clone (all behind Arcs).
impl<Opener, Bots, Requests, Controls, Auth> Clone
    for CreateSessionState<Opener, Bots, Requests, Controls, Auth>
{
    fn clone(&self) -> Self {
        Self {
            opener: Arc::clone(&self.opener),
            bots: Arc::clone(&self.bots),
            requests: Arc::clone(&self.requests),
            controls: Arc::clone(&self.controls),
            authorization_state: self.authorization_state.clone(),
            non_user_owners: self.non_user_owners,
        }
    }
}

impl<Opener, Bots, Requests, Controls, Auth>
    FromRef<CreateSessionState<Opener, Bots, Requests, Controls, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &CreateSessionState<Opener, Bots, Requests, Controls, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// Build the router serving `POST /agent-sessions`. Mount it under the same
/// prefix as [`agent_session_read_router`] and [`agent_session_control_router`].
pub fn agent_session_create_router<Opener, Bots, Requests, Controls, Auth, S>(
    state: CreateSessionState<Opener, Bots, Requests, Controls, Auth>,
) -> Router<S>
where
    Opener: SessionOpener,
    Bots: BotDirectory,
    Requests: ExternalSessionRequester,
    Controls: AgentSessionNotificationRecipient,
    Auth: MacroAuthorizationService,
    S: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/",
            post(create_agent_session_handler::<Opener, Bots, Requests, Controls, Auth>),
        )
        .route(
            "/warm",
            post(warm_agent_session_handler::<Opener, Bots, Requests, Controls, Auth>),
        )
        .with_state(state)
}

/// Request body for `POST /agent-sessions`.
///
/// Carries two shapes, told apart by `workspace`. Naming one asks for an
/// external session: the runtime is the bot operator's, so the caller has to
/// say which bot and which directory, and must own that bot. Omitting it asks
/// for a managed session, whose runtime this deployment provisions. A managed
/// request may select an authorized persisted persona with `botId`; omitting
/// it uses the deployment's default coding persona, or Cursor when `repoUrl`
/// is set. Fields describing someone else's runtime must still be omitted
/// rather than quietly ignored. Mixing the two shapes is refused rather
/// than guessed at.
///
/// Clients serialize this, so both derives are used.
#[derive(Debug, Clone, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateAgentSessionRequest {
    /// Id to create the session under, minted by the caller. Lets a surface
    /// open on the session's final id - URL, history row, references - the
    /// moment the user acts, rather than after this request answers (which
    /// for a managed sandbox can take a while). Omitted, the service mints
    /// one. Answers 409 if a session already holds the id. On an external
    /// request it is how a runtime answering a composer request names the
    /// id it was handed, so the requester waiting on that id finds the session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
    /// Bot the session runs for. On a managed request this optionally selects
    /// a persisted persona the user owns, may use through team membership, or
    /// can `@` mention in a shared channel; omitting it uses the deployment's
    /// default coding persona, or Cursor when `repoUrl` is set. On an
    /// external request, bot callers may omit it (their own identity is used)
    /// and must not name another bot; user callers must supply a bot they own.
    pub bot_id: Option<Uuid>,
    /// Absolute directory the bot's harness runs in on its runtime. Present
    /// for an external session, absent for a managed one, which runs in the
    /// path baked into its image.
    pub workspace: Option<String>,
    /// First prompt to deliver once the session is running. The managed shape
    /// only: a persona its operator runs gets it through the session's control
    /// path once its runtime opens the session, while a runtime opening its
    /// own (the `workspace` shape) sends its first prompt through the control
    /// endpoint. Omitted, the session opens idle.
    pub prompt: Option<String>,
    /// Id to deliver `prompt` under, minted by the caller so the prompt it
    /// already shows is the row the log confirms. Requires `prompt`; omitted,
    /// the service mints one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_action_id: Option<AgentActionId>,
    /// Files `prompt` refers to, in the order the user attached them.
    /// Requires `prompt`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prompt_attachments: Vec<PromptAttachment>,
    /// The app tab the person typed `prompt` in, as `clientId` on a control
    /// request, so what the first turn opens in the app reaches that tab
    /// only. Requires `prompt`. Only a person's own request may send it; a
    /// runtime's is refused, and a program using a person's credential has
    /// it dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_client_id: Option<Uuid>,
    /// Explicit GitHub repository for a managed Cursor session, as one of the
    /// urls `GET /agent-repositories` lists for the caller. Access is checked
    /// for the session owner. On a managed request that names no `botId`,
    /// this starts the session as Cursor — the only managed persona that
    /// honors a repository. For external sessions this is informational:
    /// cloning it is the runtime operator's job.
    pub repo_url: Option<String>,
    /// Starting branch for a managed coding session's selected repository.
    /// Omitted, the session starts on the repository's default branch.
    pub repo_branch: Option<String>,
    /// The user who owns the session. Ignored for user callers, who always
    /// own their own sessions, for harness callers, whose verified acting
    /// user owns the session, and for bots that already act for a verified
    /// user. A bot without one may name a user here. That claim is trusted
    /// for the bot's own sessions. With no claim, a team bot owns the session
    /// itself only while non-user owners are enabled. Every other bot still
    /// needs an owner.
    pub owner: Option<String>,
    /// The thread whose mention triggered the session, when one did.
    /// Linkage only - the mention's text is delivered by the runtime as the
    /// first prompt through the control endpoint, never through here.
    pub thread: Option<CreateSessionThread>,
    /// Instructions the session's runtime works under, for its whole life.
    ///
    /// Recorded on the session whichever runtime serves it. Only the
    /// in-process one acts on them today; `agent_harness`'s `AgentKind`
    /// records what each of the others will need to.
    pub instructions: Option<String>,
    /// Model the managed session runs on, overriding the persona's. Managed
    /// sessions only: an external runtime picks its own.
    ///
    /// The session's model from the moment it exists, which is what a caller
    /// choosing one before the first prompt means. Selecting a model *during*
    /// a session is a control action instead, and reads as one in its
    /// transcript.
    pub model: Option<String>,
    /// What opened the session, copied from the trigger event by the runtime
    /// answering it. Honored only from a harness, and only as a description.
    /// Internal to runtimes, so not part of the public API.
    #[serde(
        default,
        skip_serializing_if = "trigger_context::TriggerOrigin::is_unknown"
    )]
    #[schema(ignore)]
    pub origin: trigger_context::TriggerOrigin,
    /// Existing ACP session id on the calling harness's runtime to adopt
    /// immediately via `session/load`. Honored only from a harness on an
    /// external (`workspace`) session; rejected with `400` from users, bots,
    /// or managed requests. Internal to runtimes, so not part of the public API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(ignore)]
    pub acp_session_id: Option<String>,
    /// Optional initial user-facing session name for an external session
    /// (trimmed; empty values are ignored). Internal to runtimes, so not part
    /// of the public API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(ignore)]
    pub name: Option<String>,
}

/// The triggering mention on a create request.
///
/// Clients serialize this, so both derives are used.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateSessionThread {
    /// Update the existing bot response reserved by a task assignment.
    #[serde(default)]
    pub reuse_origin_message: bool,
    /// Entity the mentioning message was posted in.
    #[serde(default)]
    pub parent: Option<messages_core::models::MessageParent>,
    /// Channel the mentioning message was posted in. Runtimes built before
    /// message parents send this instead of `parent`.
    #[serde(default)]
    pub channel_id: Option<Uuid>,
    /// Thread the session belongs to; defaults to the message itself, which
    /// is how a top-level mention roots its own thread.
    pub thread_id: Option<Uuid>,
    /// The mentioning message.
    pub message_id: Uuid,
    /// The mention's text, quoted in the session's announcement.
    #[serde(default)]
    pub content: String,
}

/// Response body for `POST /agent-sessions`.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateAgentSessionResponse {
    /// The created session.
    pub session: AgentSessionResponse,
}

/// What the 409 from `POST /agent-sessions` says when a thread already
/// routes to a session.
const THREAD_SESSION_EXISTS_MESSAGE: &str = "this bot already has a session for this thread";

/// What the 403 from `POST /agent-sessions` says when a runtime names the tab
/// a first prompt was typed in.
const PROMPT_CLIENT_FROM_RUNTIME_MESSAGE: &str =
    "only a person's own request may name the tab a prompt was typed in";

/// Body of the 409 answered by `POST /agent-sessions` when the request's
/// thread already routes to one of this bot's sessions.
///
/// Clients deserialize this, so both derives are used.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ThreadSessionExistsResponse {
    /// Human-readable explanation.
    pub message: String,
    /// The session the thread already routes to, when it could be resolved.
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub session_id: Option<AgentSessionId>,
}

/// Transport error for the create route.
#[derive(Debug)]
pub enum CreateSessionApiError {
    /// The request named no usable bot.
    BotRequired,
    /// The named bot does not exist.
    UnknownBot,
    /// The caller may not open sessions for this bot.
    NotYourBot,
    /// The harness is deleted or not authorized to open sessions.
    HarnessForbidden,
    /// The bot is not an agent bot.
    NotAnAgentBot,
    /// The bot's sessions are opened by the trigger pipeline, not this route.
    ManagedBot,
    /// A first-party system bot this deployment does not run: nothing can
    /// serve it, and no caller can fix that.
    UnmanagedSystemBot,
    /// The caller identified no user to own the session.
    OwnerRequired,
    /// The owner is not a parseable user id.
    UnparseableOwner,
    /// The workspace is not an acceptable path.
    InvalidWorkspace(&'static str),
    /// `acpSessionId` was supplied by a non-harness caller or on a managed session.
    AcpSessionIdNotAllowed,
    /// `acpSessionId` failed syntax or length validation.
    InvalidAcpSessionId(&'static str),
    /// The request mixed the managed and external shapes.
    MixedSessionShape,
    /// The thread named neither a parent nor a channel.
    ThreadParentRequired,
    /// A first prompt's id, files or tab arrived without the prompt itself.
    PromptDetailsWithoutPrompt,
    /// A runtime named the app tab a first prompt was typed in.
    PromptClientFromRuntime,
    /// The thread already routes to a session; carries it for recovery.
    ThreadSessionExists {
        /// The existing session, when it could be resolved.
        session_id: Option<AgentSessionId>,
    },
    /// The domain rejected the open.
    Domain(AgentSessionError),
}

impl From<AgentSessionError> for CreateSessionApiError {
    fn from(error: AgentSessionError) -> Self {
        Self::Domain(error)
    }
}

impl IntoResponse for CreateSessionApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::BotRequired => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "botId is required for user callers".to_owned(),
            ),
            Self::UnknownBot => (StatusCode::NOT_FOUND, "no such bot".to_owned()),
            Self::NotYourBot => (
                StatusCode::FORBIDDEN,
                "you may not open sessions for this bot".to_owned(),
            ),
            Self::HarnessForbidden => (
                StatusCode::FORBIDDEN,
                "this harness is not authorized to open sessions".to_owned(),
            ),
            Self::NotAnAgentBot => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "this bot does not run an agent".to_owned(),
            ),
            Self::ManagedBot => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "this bot's sessions are opened by the trigger pipeline".to_owned(),
            ),
            Self::UnmanagedSystemBot => {
                tracing::error!("a system bot this deployment does not run was selected");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "this agent is misconfigured and cannot be started".to_owned(),
                )
            }
            Self::OwnerRequired => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "owner is required for bot callers".to_owned(),
            ),
            Self::UnparseableOwner => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "owner is not a user id".to_owned(),
            ),
            Self::InvalidWorkspace(reason) => (StatusCode::UNPROCESSABLE_ENTITY, reason.to_owned()),
            Self::AcpSessionIdNotAllowed => (
                StatusCode::BAD_REQUEST,
                "acpSessionId is only allowed when a harness adopts an external session".to_owned(),
            ),
            Self::InvalidAcpSessionId(reason) => (StatusCode::BAD_REQUEST, reason.to_owned()),
            Self::MixedSessionShape => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "a managed session may take an id, prompt, persona and instructions; naming a \
                 workspace, owner or thread asks for an external one"
                    .to_owned(),
            ),
            Self::ThreadParentRequired => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "thread.parent is required".to_owned(),
            ),
            Self::PromptDetailsWithoutPrompt => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "promptActionId, promptAttachments and promptClientId require a prompt".to_owned(),
            ),
            Self::PromptClientFromRuntime => (
                StatusCode::FORBIDDEN,
                PROMPT_CLIENT_FROM_RUNTIME_MESSAGE.to_owned(),
            ),
            Self::ThreadSessionExists { session_id } => {
                let body = ThreadSessionExistsResponse {
                    message: THREAD_SESSION_EXISTS_MESSAGE.to_owned(),
                    session_id,
                };
                return (StatusCode::CONFLICT, Json(body)).into_response();
            }
            Self::Domain(AgentSessionError::Admission(error)) => return error.into_response(),
            Self::Domain(AgentSessionError::NoRuntimeAccess(reason)) => {
                return (
                    StatusCode::FORBIDDEN,
                    Json(serde_json::json!({ "code": NO_RUNTIME_ACCESS_CODE, "error": reason })),
                )
                    .into_response();
            }
            Self::Domain(AgentSessionError::ThreadSessionExists) => (
                StatusCode::CONFLICT,
                "this bot already has a session for this thread".to_owned(),
            ),
            Self::Domain(AgentSessionError::SessionIdTaken(_)) => {
                (StatusCode::CONFLICT, "this id is already taken".to_owned())
            }
            Self::Domain(AgentSessionError::InvalidRepositorySelection(reason)) => {
                (StatusCode::UNPROCESSABLE_ENTITY, reason.to_owned())
            }
            Self::Domain(AgentSessionError::Forbidden) => (
                StatusCode::FORBIDDEN,
                "repository is not available to this user".to_owned(),
            ),
            Self::Domain(AgentSessionError::UnknownOwner) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "owner is not a known user".to_owned(),
            ),
            Self::Domain(AgentSessionError::OwnerNotUser(owner_type)) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("a session cannot be owned by a {owner_type}; sessions run as a user"),
            ),
            // Nothing to open onto: the persona's runtime is its operator's,
            // and it did not answer. Says what they have to fix.
            Self::Domain(AgentSessionError::RuntimeUnavailable(reason)) => {
                tracing::info!(reason, "create refused: the bot's runtime is unavailable");
                (StatusCode::CONFLICT, reason.to_owned())
            }
            Self::Domain(error @ AgentSessionError::TeamAgentComputer) => {
                (StatusCode::CONFLICT, error.to_string())
            }
            Self::Domain(AgentSessionError::InvalidName(message)) => {
                (StatusCode::BAD_REQUEST, message.to_owned())
            }
            Self::Domain(AgentSessionError::Handshake(reason)) => (StatusCode::BAD_GATEWAY, reason),
            Self::Domain(error) => {
                tracing::error!(error = ?error, "failed to open an agent session");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "failed to open the session".to_owned(),
                )
            }
        };
        (status, message).into_response()
    }
}

/// Reject paths a harness cannot meaningfully run in. Rejection over
/// normalization: a runtime that sends a relative path is confused about its
/// own filesystem, and no server-side guess fixes that. The path is the
/// runtime's, not this host's, so it is judged by the rules of either kind
/// of machine a runtime runs on, never by `std::path` on this one.
fn validate_workspace(workspace: &str) -> Result<(), CreateSessionApiError> {
    if !is_absolute_workspace(workspace) {
        return Err(CreateSessionApiError::InvalidWorkspace(
            "workspace must be an absolute path",
        ));
    }
    if workspace.len() > 4096 {
        return Err(CreateSessionApiError::InvalidWorkspace(
            "workspace is too long",
        ));
    }
    if workspace.contains('\0') {
        return Err(CreateSessionApiError::InvalidWorkspace(
            "workspace must not contain NUL",
        ));
    }
    if workspace.ends_with(['/', '\\']) && !is_root_workspace(workspace) {
        return Err(CreateSessionApiError::InvalidWorkspace(
            "workspace must not end with a slash",
        ));
    }
    Ok(())
}

/// Absolute on a Unix runtime (`/home/x`) or a Windows one: a drive path
/// with either separator (`C:\x`, `C:/x`), or a UNC or verbatim path
/// (`\\server\share\x`, `\\?\C:\x`). Drive-relative (`C:x`) and
/// root-relative (`\x`) Windows paths depend on the runtime's current
/// directory, so they are not.
fn is_absolute_workspace(workspace: &str) -> bool {
    alt((tag("/"), tag(r"\\"), drive_root))
        .parse(workspace)
        .is_ok()
}

/// A filesystem root, whose trailing separator is part of the path: `/`, a
/// drive root (`C:\`, `C:/`), a share root (`\\server\share\`), or a
/// verbatim root (`\\?\C:\`, `\\?\UNC\server\share\`). `\\?\C:` without its
/// separator names the volume, not its root directory.
fn is_root_workspace(workspace: &str) -> bool {
    all_consuming(alt((tag("/"), drive_root, verbatim_root, share_root)))
        .parse(workspace)
        .is_ok()
}

fn drive_root(input: &str) -> IResult<&str, &str> {
    recognize((
        satisfy(|c| c.is_ascii_alphabetic()),
        char(':'),
        one_of(r"/\"),
    ))
    .parse(input)
}

/// Windows reads either separator in a share path.
fn share_root(input: &str) -> IResult<&str, &str> {
    let component = || take_till1(|c: char| c == '/' || c == '\\');
    recognize((
        tag(r"\\"),
        component(),
        one_of(r"/\"),
        component(),
        one_of(r"/\"),
    ))
    .parse(input)
}

/// Windows passes a verbatim path through as written, so only `\`
/// separates. The cuts keep `\\?\UNC\` from reading as a root: once a
/// verbatim or verbatim UNC prefix starts, no other reading applies.
fn verbatim_root(input: &str) -> IResult<&str, &str> {
    let component = || take_till1(|c: char| c == '\\');
    recognize((
        tag(r"\\?\"),
        cut(alt((
            recognize((
                tag(r"UNC\"),
                cut((component(), char('\\'), component(), char('\\'))),
            )),
            recognize((component(), char('\\'))),
        ))),
    ))
    .parse(input)
}

/// Resolve which bot an external session runs for, from the principal and body.
///
/// A bot caller always runs as itself; a user caller must name a bot; a harness
/// caller may name any bot bound to it, or omit `botId` to resolve (or
/// idempotently provision) its owner's default personal coding bot. Passing an
/// explicit `botId` never auto-provisions a bot.
async fn resolve_external_bot<Bots: BotDirectory>(
    caller: &UserBotOrHarnessAuthorization,
    body_bot: Option<Uuid>,
    bots: &Bots,
) -> Result<BotId, CreateSessionApiError> {
    match caller {
        UserBotOrHarnessAuthorization::Bot(bot) => match body_bot {
            Some(named) if named != bot.bot_id.as_uuid() => Err(CreateSessionApiError::NotYourBot),
            _ => Ok(bot.bot_id),
        },
        UserBotOrHarnessAuthorization::User(_) => body_bot
            .map(BotId::new_from_uuid)
            .ok_or(CreateSessionApiError::BotRequired),
        UserBotOrHarnessAuthorization::Harness(harness) => match body_bot {
            Some(named) => Ok(BotId::new_from_uuid(named)),
            None => {
                let macro_authorization_core::models::HarnessAuthorizationOwner::User { user_id } =
                    &harness.owner;
                let owner = MacroUserIdStr::try_from(user_id.clone()).map_err(|error| {
                    CreateSessionApiError::Domain(AgentSessionError::Unknown(anyhow::anyhow!(
                        "harness owner is not a valid user id: {error}"
                    )))
                })?;
                bots.resolve_or_create_harness_default_bot(harness.harness_id, owner)
                    .await
                    .map_err(|error| match error {
                        AgentSessionError::Forbidden => CreateSessionApiError::HarnessForbidden,
                        other => CreateSessionApiError::from(other),
                    })
            }
        },
    }
}

/// Resolve who owns the session.
///
/// The shared resolver refuses harnesses, so that arm trusts the acting user
/// the harness authorizer already verified. A bot with no verified acting
/// user is trusted for a body claim on its own sessions; see
/// [`CreateAgentSessionRequest::owner`].
fn resolve_owner(
    caller: &UserBotOrHarnessAuthorization,
    claimed: Option<String>,
    non_user_owners: NonUserOwners,
) -> Result<Owner, CreateSessionApiError> {
    match caller {
        UserBotOrHarnessAuthorization::User(user) => {
            principal_owner(&MacroAuthorization::User(user.clone()), non_user_owners)
        }
        UserBotOrHarnessAuthorization::Harness(harness) => {
            Ok(Owner::User(harness.acting_user.macro_user_id.clone()))
        }
        UserBotOrHarnessAuthorization::Bot(bot) => match (bot.acting_user.as_ref(), claimed) {
            (Some(_), _) => principal_owner(&MacroAuthorization::Bot(bot.clone()), non_user_owners),
            (None, Some(text)) => MacroUserIdStr::try_from(text)
                .map(Owner::User)
                .map_err(|_| CreateSessionApiError::UnparseableOwner),
            (None, None) => {
                match resolve_creation_principal(
                    &MacroAuthorization::Bot(bot.clone()),
                    non_user_owners,
                ) {
                    Ok(principal) => Ok(principal.owner()),
                    Err(_) => Err(CreateSessionApiError::OwnerRequired),
                }
            }
        },
    }
}

/// The shared resolver accepts every user and every bot with a verified
/// acting user, so an error here is a programming error and surfaces as the
/// existing 500.
fn principal_owner(
    authorization: &MacroAuthorization,
    non_user_owners: NonUserOwners,
) -> Result<Owner, CreateSessionApiError> {
    resolve_creation_principal(authorization, non_user_owners)
        .map(|principal| principal.owner())
        .map_err(|error| {
            CreateSessionApiError::Domain(AgentSessionError::Unknown(anyhow::anyhow!(error)))
        })
}

#[utoipa::path(
    post,
    path = "/agent-sessions",
    tag = "agent-sessions",
    operation_id = "create_agent_session",
    request_body = CreateAgentSessionRequest,
    responses(
        (status = 201, body = CreateAgentSessionResponse),
        (status = 401, body = String),
        (status = 402, description = "AI allowance exhausted", body = AiAdmissionErrorBody),
        (status = 403, body = String),
        (status = 404, body = String),
        (status = 422, body = String),
        (status = 500, body = String),
        (status = 503, description = "AI usage validation unavailable; retry later", body = AiAdmissionErrorBody),
    )
)]
/// Open an agent session served by an external runtime.
///
/// Nothing here tells the runtime where to dial: one connection per bot
/// carries every session it runs, so a runtime that has already dialed serves
/// this session too, and one that has not dials the gateway its own
/// configuration names. The triggering mention reaches the session as its
/// first prompt through the control endpoint.
// No `err` on the span: a create the owner's AI allowance refuses is the 402
// the caller is meant to get, not a fault, so `log_create_failure` keeps it
// off error status and error logs.
#[tracing::instrument(skip_all)]
pub async fn create_agent_session_handler<
    Opener: SessionOpener,
    Bots: BotDirectory,
    Requests: ExternalSessionRequester,
    Controls: AgentSessionNotificationRecipient,
    Auth: MacroAuthorizationService,
>(
    state: State<CreateSessionState<Opener, Bots, Requests, Controls, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    headers: axum::http::HeaderMap,
    request: Json<CreateAgentSessionRequest>,
) -> Result<(StatusCode, Json<CreateAgentSessionResponse>), CreateSessionApiError> {
    create_agent_session(state, caller, headers, request)
        .await
        .inspect_err(log_create_failure)
}

/// Logs a failed create on its span. A refusal the caller is meant to get is
/// INFO and leaves the span's status alone; anything else is an error, as
/// `#[instrument(err(Debug))]` would record it.
fn log_create_failure(error: &CreateSessionApiError) {
    match error {
        CreateSessionApiError::Domain(domain) if domain.is_expected_refusal() => {
            tracing::info!(reason = %domain, "the agent session create was refused");
        }
        error => tracing::error!(error = ?error),
    }
}

/// [`create_agent_session_handler`]'s work, in its span.
async fn create_agent_session<
    Opener: SessionOpener,
    Bots: BotDirectory,
    Requests: ExternalSessionRequester,
    Controls: AgentSessionNotificationRecipient,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CreateSessionState<Opener, Bots, Requests, Controls, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserBotOrHarness>,
    headers: axum::http::HeaderMap,
    Json(request): Json<CreateAgentSessionRequest>,
) -> Result<(StatusCode, Json<CreateAgentSessionResponse>), CreateSessionApiError> {
    // Blank instructions are "none" stated clumsily; normalized once here so
    // the row, the response and every runtime see one representation of
    // absence, whichever shape the request turns out to be.
    let instructions = request.instructions.filter(|text| !text.trim().is_empty());
    let first_prompt = match request.prompt {
        Some(prompt) => {
            // The same rule as a control prompt's tab, so creating with a
            // prompt grants nothing prompting afterwards would not.
            let principal = control_principal(&caller.authorization, &headers);
            let client = principal
                .admit_client(
                    request
                        .prompt_client_id
                        .map(agent_session_core::model::UiClientId::from_uuid),
                )
                .map_err(|error| match error {
                    AgentSessionError::Forbidden => CreateSessionApiError::PromptClientFromRuntime,
                    error => CreateSessionApiError::Domain(error),
                })?;
            Some(FirstPrompt {
                action_id: request.prompt_action_id,
                prompt,
                attachments: request.prompt_attachments,
                client,
                prompter: principal.prompter(),
            })
        }
        None if request.prompt_action_id.is_some()
            || request.prompt_client_id.is_some()
            || !request.prompt_attachments.is_empty() =>
        {
            return Err(CreateSessionApiError::PromptDetailsWithoutPrompt);
        }
        None => None,
    };

    // Adopting an existing live ACP session is strictly harness-only and only
    // valid on external sessions (`workspace.is_some()`).
    if request.acp_session_id.is_some()
        && (!matches!(
            caller.authorization,
            UserBotOrHarnessAuthorization::Harness(_)
        ) || request.workspace.is_none())
    {
        return Err(CreateSessionApiError::AcpSessionIdNotAllowed);
    }

    // No workspace means the managed shape. A bot id selects a managed
    // persona; the domain resolver owns its user/team/channel authorization
    // policy. External-only fields remain invalid on this shape.
    let Some(workspace) = request.workspace else {
        if request.thread.is_some() || request.owner.is_some() || request.name.is_some() {
            return Err(CreateSessionApiError::MixedSessionShape);
        }
        let owner = resolve_owner(&caller.authorization, None, state.non_user_owners)?;
        // Only a person's own request is the composer; a bot's is an API call
        // nothing yet says the reason for.
        let origin = match (&caller.authorization, owner.as_user()) {
            (UserBotOrHarnessAuthorization::User(_), Some(by)) => {
                trigger_context::TriggerOrigin::Requested { by: by.clone() }
            }
            _ => trigger_context::TriggerOrigin::Unknown,
        };
        let profile = if let Some(bot_id) = request.bot_id {
            let selected =
                persona_for_owner(state.bots.as_ref(), BotId::new_from_uuid(bot_id), &owner)
                    .await
                    .map_err(|error| match error {
                        ManagedPersonaError::Unknown => CreateSessionApiError::UnknownBot,
                        ManagedPersonaError::NotAgent => CreateSessionApiError::NotAnAgentBot,
                        ManagedPersonaError::UnmanagedSystemBot => {
                            CreateSessionApiError::UnmanagedSystemBot
                        }
                        ManagedPersonaError::Forbidden => CreateSessionApiError::NotYourBot,
                        ManagedPersonaError::TeamAgentComputer => {
                            CreateSessionApiError::Domain(AgentSessionError::TeamAgentComputer)
                        }
                        ManagedPersonaError::OwnerNotUser(owner_type) => {
                            CreateSessionApiError::Domain(AgentSessionError::OwnerNotUser(
                                owner_type,
                            ))
                        }
                        ManagedPersonaError::Lookup(error) => CreateSessionApiError::Domain(error),
                    })?;
            match selected {
                SelectedPersona::Managed(persona) => Some(persona),
                // The persona's runtime is its operator's, so it opens the
                // session itself, exactly as it does for a mention: the
                // request goes out as a trigger and the runtime creates the
                // session under the id we hand it. Nothing is announced,
                // there being no thread. A first prompt follows through the
                // session's control path once the runtime has created it.
                SelectedPersona::External { bot_id } => {
                    let repo_url = agent_session_core::ports::external_repository(
                        request.repo_url,
                        request.repo_branch.as_deref(),
                    )?;
                    let owner = owner
                        .as_user()
                        .cloned()
                        .ok_or(CreateSessionApiError::OwnerRequired)?;
                    let session = state
                        .requests
                        .request(RequestedExternalSession {
                            // The caller's id when it minted one, so the
                            // surface it already opened is the session the
                            // runtime creates.
                            session_id: request
                                .id
                                .map(AgentSessionId::new_from_uuid)
                                .unwrap_or_else(AgentSessionId::new),
                            bot_id,
                            repo_url,
                            owner: owner.clone(),
                            model: request.model.filter(|model| !model.trim().is_empty()),
                            source: SessionSource::User,
                            visibility: SessionVisibility::Listed,
                            origin,
                        })
                        .await?;
                    // The caller names the id, so the session found under it
                    // must be the one requested, never another person's.
                    if session.bot_id != bot_id || session.owner_id != Owner::User(owner.clone()) {
                        return Err(CreateSessionApiError::Domain(
                            AgentSessionError::SessionIdTaken(session.id),
                        ));
                    }
                    if let Some(first_prompt) = first_prompt {
                        let client = first_prompt.client;
                        let prompter = first_prompt.prompter;
                        let (action_id, action) = first_prompt.into_action();
                        state
                            .controls
                            .control_event(
                                session.id,
                                ControlEvent {
                                    action,
                                    action_id: Some(action_id),
                                    actor: Some(owner),
                                    context: None,
                                    client,
                                    prompter,
                                },
                            )
                            .await
                            .inspect_err(|error| {
                                tracing::warn!(
                                    error = ?error,
                                    session_id = %session.id,
                                    "an operator-run session opened but its first prompt was refused"
                                );
                            })?;
                    }
                    return Ok((
                        StatusCode::CREATED,
                        Json(CreateAgentSessionResponse {
                            session: AgentSessionResponse::new(session, true),
                        }),
                    ));
                }
            }
        } else {
            None
        };
        let session = state
            .opener
            .open_managed_session(OpenManagedSession {
                parent_session_id: None,
                reasoning_effort: None,
                billing: Default::default(),
                id: request.id.map(AgentSessionId::new_from_uuid),
                repo_url: request.repo_url,
                repo_branch: request
                    .repo_branch
                    .map(agent_session_core::repository_branch::RepositoryBranch::parse)
                    .transpose()
                    .map_err(|reason| {
                        CreateSessionApiError::Domain(
                            AgentSessionError::InvalidRepositorySelection(reason),
                        )
                    })?,
                owner,
                prompt: first_prompt,
                profile,
                instructions,
                model: request.model.filter(|model| !model.trim().is_empty()),
                source: SessionSource::User,
                visibility: SessionVisibility::Listed,
                origin,
            })
            .await?;
        return Ok((
            StatusCode::CREATED,
            Json(CreateAgentSessionResponse {
                session: AgentSessionResponse::new(session, true),
            }),
        ));
    };

    // An external runtime sends its own first prompt through the control
    // endpoint, so accepting one here would silently drop it, and it runs on
    // whatever model its operator configured, which is not ours to set.
    if first_prompt.is_some() || request.repo_branch.is_some() || request.model.is_some() {
        return Err(CreateSessionApiError::MixedSessionShape);
    }
    let acp_session_id = request
        .acp_session_id
        .as_deref()
        .map(agent_session_core::model::validate_acp_session_id)
        .transpose()
        .map_err(CreateSessionApiError::InvalidAcpSessionId)?;
    let name = request
        .name
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(agent_session_core::model::validate_agent_session_name)
        .transpose()?
        .map(str::to_owned);
    // Validate request inputs before resolving or provisioning a harness
    // default bot so rejected 422 requests never mutate bot state.
    validate_workspace(&workspace)?;
    let owner = resolve_owner(&caller.authorization, request.owner, state.non_user_owners)?;
    let thread = request
        .thread
        .map(|thread| {
            let parent = thread
                .parent
                .or(thread
                    .channel_id
                    .map(messages_core::models::MessageParent::Channel))
                .ok_or(CreateSessionApiError::ThreadParentRequired)?;
            Ok::<_, CreateSessionApiError>(SessionThread {
                reuse_origin_message: thread.reuse_origin_message,
                parent,
                thread_id: thread.thread_id.unwrap_or(thread.message_id),
                message_id: thread.message_id,
                content: thread.content,
            })
        })
        .transpose()?;

    let bot_id =
        resolve_external_bot(&caller.authorization, request.bot_id, state.bots.as_ref()).await?;

    let BotFacts {
        has_agent,
        is_managed,
        owner_user_id,
        harness_id,
        on_team_agent_computer,
        managed_profile,
        ..
    } = state
        .bots
        .bot_facts(bot_id)
        .await?
        .ok_or(CreateSessionApiError::UnknownBot)?;
    if !has_agent {
        return Err(CreateSessionApiError::NotAnAgentBot);
    }
    if is_managed {
        return Err(CreateSessionApiError::ManagedBot);
    }
    // A team-owned bot has no owner_user_id, so no user token passes this
    // check: its sessions are opened with the bot's own token until team
    // membership is modeled here.
    if let UserBotOrHarnessAuthorization::User(user) = &caller.authorization
        && owner_user_id.as_ref() != Some(&user.macro_user_id)
    {
        return Err(CreateSessionApiError::NotYourBot);
    }
    // A harness may open sessions only for agents currently bound to it.
    if let UserBotOrHarnessAuthorization::Harness(harness) = &caller.authorization
        && harness_id != Some(harness.harness_id)
    {
        return Err(CreateSessionApiError::NotYourBot);
    }
    // Nothing runs on an agent teammate's computer but the agent itself.
    if on_team_agent_computer {
        return Err(AgentSessionError::TeamAgentComputer.into());
    }
    let session = match state
        .opener
        .open_external_session(OpenExternalAgentSession {
            id: request.id.map(AgentSessionId::new_from_uuid),
            bot_id,
            profile: managed_profile,
            workspace,
            repo_url: request.repo_url,
            owner,
            thread: thread.clone(),
            instructions,
            origin: match &caller.authorization {
                UserBotOrHarnessAuthorization::Harness(_) => request.origin,
                UserBotOrHarnessAuthorization::User(_) | UserBotOrHarnessAuthorization::Bot(_) => {
                    trigger_context::TriggerOrigin::Unknown
                }
            },
            acp_session_id,
            name,
        })
        .await
    {
        Ok(session) => session,
        // A conflicted open answers with the session the thread already
        // routes to, so a redelivered trigger can resume serving it
        // instead of being dropped.
        Err(AgentSessionError::ThreadSessionExists) => {
            let session_id = match thread {
                Some(thread) => state
                    .opener
                    .find_thread_session(thread.thread_id, bot_id)
                    .await
                    .unwrap_or_default(),
                None => None,
            };
            return Err(CreateSessionApiError::ThreadSessionExists { session_id });
        }
        Err(error) => return Err(error.into()),
    };

    Ok((
        StatusCode::CREATED,
        Json(CreateAgentSessionResponse {
            session: AgentSessionResponse::new(session, true),
        }),
    ))
}

/// A client-minted id deduplicates warm calls without creating a conversation.
#[derive(serde::Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WarmAgentSessionRequest {
    /// Id reserved by this browser for its next in-memory conversation.
    pub id: Uuid,
}

/// A bounded best-effort warm attempt; absence means normal creation should proceed.
#[derive(serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WarmAgentSessionResponse {
    /// Prepared session, hidden until explicitly claimed through create.
    pub session: Option<AgentSessionResponse>,
}

/// Prepare MCP connections without sending a prompt or creating a visible list row.
#[utoipa::path(post, path = "/agent-sessions/warm", request_body = WarmAgentSessionRequest,
    responses((status = 200, body = WarmAgentSessionResponse)), tag = "agent-sessions")]
pub async fn warm_agent_session_handler<
    Opener: SessionOpener,
    Bots: BotDirectory,
    Requests: ExternalSessionRequester,
    Controls: AgentSessionNotificationRecipient,
    Auth: MacroAuthorizationService,
>(
    State(state): State<CreateSessionState<Opener, Bots, Requests, Controls, Auth>>,
    caller: MacroAuthorizationExtractor<Auth, UserOnly>,
    Json(request): Json<WarmAgentSessionRequest>,
) -> Result<Json<WarmAgentSessionResponse>, CreateSessionApiError> {
    let owner = Owner::User(caller.authorization.macro_user_id.clone());
    let session = state
        .opener
        .warm_session(owner, AgentSessionId::new_from_uuid(request.id))
        .await?;
    Ok(Json(WarmAgentSessionResponse {
        session: session.map(|session| AgentSessionResponse::new(session, true)),
    }))
}

/// Internal service controls used by AI tools.
pub mod tool_actions;
