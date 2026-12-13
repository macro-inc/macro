//! Compose coding-agent discovery and dispatch from the owning domain services.

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{Arc, OnceLock},
    time::Duration,
};

use agent_runtime_protocol_core::action::AgentAction;
use agent_session_core::control::ControlPrincipal;
use agent_session_core::error::AgentSessionError;
use agent_session_core::model::AgentSessionId;
use agent_session_core::ports::{
    AgentSessionNotificationRecipient, ControlDisposition, ControlEvent,
};
use agent_session_core::service::AgentSessionService;
use agent_session_core::tool_actions::{
    SessionAction, SessionActionError, SessionActionResult, SessionActions, SessionControlStatus,
};
use agent_session_core::updates::AgentUpdates;
use agent_session_inbound::toolset::CodingAgentToolContext;
use axum::Router;
use bots_core::ports::BotService;
use codex_connection_core::ConnectionService;
use entity_access_core::models::{
    AccessError, EditAccessLevel, EntityAccessReceipt, EntityType, OwnerAccessLevel,
};
use entity_access_core::ports::EntityAccessService;
use harness_id::{HarnessId, HarnessSlug};
use harnesses_core::ports::HarnessRepo;
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::team_share::TeamSharePolicyError;
use sqlx::PgPool;
use tracing::Instrument as _;
use uuid::Uuid;
use {
    agent_session_core::coding_agents::CodingAgent,
    agent_session_core::coding_agents::CodingAgentCandidate,
    agent_session_core::coding_agents::CodingAgentDirectory,
    agent_session_core::coding_agents::CodingAgentError,
    agent_session_core::coding_agents::CodingAgentService,
    agent_session_core::coding_agents::DispatchCodingAgentRequest,
    agent_session_core::coding_agents::DispatchedCodingAgent,
};
use {
    agent_session_inbound::coding_agents::CodingAgentsState,
    agent_session_inbound::coding_agents::coding_agents_router,
};
use {
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

const DISPATCH_TIMEOUT: Duration = Duration::from_secs(120);
const LIST_TIMEOUT: Duration = Duration::from_secs(10);
const UPDATES_TIMEOUT: Duration = Duration::from_secs(30);
const SESSION_ACTION_TIMEOUT: Duration = Duration::from_secs(30);
/// Matches `DefaultBodyLimit::max(MAX_COMMAND_BYTES)` on `/internal/coding-agents/*`.
const MAX_COMMAND_BYTES: usize = 1024 * 1024;
/// Matches Axum's default 2 MiB JSON body limit on the session action routes.
const MAX_SESSION_ACTION_BYTES: usize = 2 * 1024 * 1024;

#[cfg(test)]
mod test;

/// Read discoverable agents and connection facts using each owning capability.
pub struct AvailableCodingAgents<Bots, Harnesses> {
    bots: Bots,
    harnesses: Harnesses,
    pool: PgPool,
    codex: Option<Arc<dyn ConnectionService>>,
}

impl<Bots, Harnesses> AvailableCodingAgents<Bots, Harnesses> {
    /// Reuse the same credential stores and domains as interactive sessions.
    pub fn new(
        bots: Bots,
        harnesses: Harnesses,
        pool: PgPool,
        codex: Option<Arc<dyn ConnectionService>>,
    ) -> Self {
        Self {
            bots,
            harnesses,
            pool,
            codex,
        }
    }
}

impl<Bots: BotService, Harnesses: HarnessRepo> CodingAgentDirectory
    for AvailableCodingAgents<Bots, Harnesses>
{
    async fn candidates(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<CodingAgentCandidate>, CodingAgentError> {
        let (agents, cursor) = tokio::try_join!(
            async {
                self.bots
                    .list_agents(user_id.clone())
                    .await
                    .map_err(|_| CodingAgentError::OperationFailed)
            },
            async {
                cursor_api_key::store::get_cursor_api_key(&self.pool, user_id.as_ref())
                    .await
                    .map_err(|_| CodingAgentError::OperationFailed)
            },
        )?;
        // A persona whose slug names no runtime is left out, not the list.
        let agents = agents
            .into_iter()
            .filter_map(|agent| match HarnessSlug::parse(&agent.harness) {
                Ok(harness) => Some((agent, harness)),
                Err(error) => {
                    tracing::warn!(
                        table = "agent_configs",
                        bot_id = %agent.bot.id,
                        error = %error,
                        "skipping a coding agent whose harness slug names no runtime"
                    );
                    None
                }
            })
            .collect::<Vec<_>>();
        // Persona visibility is already authorized by the bots domain. A
        // shared-channel persona may use a private harness the caller cannot
        // administer or list, so read only that persona's bound runtime facts.
        let harness_ids = agents
            .iter()
            .filter(|(_, harness)| *harness == HarnessSlug::Macrod)
            .filter_map(|(agent, _)| agent.harness_id)
            .collect::<Vec<_>>();
        let harnesses = connected_harnesses(&self.harnesses, harness_ids).await?;
        let codex_connected = if agents
            .iter()
            .any(|(_, harness)| *harness == HarnessSlug::CodexCloud)
        {
            match &self.codex {
                Some(codex) => {
                    let status = codex
                        .status(user_id.as_ref())
                        .await
                        .map_err(|_| CodingAgentError::OperationFailed)?;
                    codex_available(&status)
                }
                None => false,
            }
        } else {
            false
        };
        let mut candidates = vec![CodingAgentCandidate {
            agent: CodingAgent {
                id: bot_id::CURSOR_BOT_ID.as_uuid(),
                name: bot_id::CURSOR_NAME.into(),
                description: Some("Cursor cloud agents, run with your Cursor account.".into()),
                instructions: String::new(),
                harness: "cursor".into(),
                model: cursor
                    .as_ref()
                    .and_then(|config| config.default_model_id.clone()),
            },
            is_coding: true,
            available: cursor.is_some(),
        }];
        let connections = RuntimeConnections {
            cursor: cursor.is_some(),
            codex: codex_connected,
            harnesses,
        };
        candidates.extend(agents.into_iter().map(|(agent, harness)| {
            let available = connections.available(&harness, agent.harness_id);
            CodingAgentCandidate {
                agent: CodingAgent {
                    id: agent.bot.id.as_uuid(),
                    name: agent.bot.name,
                    description: agent.bot.description,
                    instructions: agent.instructions,
                    harness: agent.harness,
                    model: Some(agent.default_model).filter(|model| !model.trim().is_empty()),
                },
                is_coding: agent.is_coding,
                available,
            }
        }));
        Ok(candidates)
    }
}

async fn connected_harnesses(
    harnesses: &impl HarnessRepo,
    ids: impl IntoIterator<Item = HarnessId>,
) -> Result<HashMap<HarnessId, bool>, CodingAgentError> {
    let mut connected = HashMap::new();
    for id in ids {
        if connected.contains_key(&id) {
            continue;
        }
        let harness = harnesses
            .get_harness(id)
            .await
            .map_err(|_| CodingAgentError::OperationFailed)?;
        connected.insert(id, harness.is_some_and(|harness| harness.connected));
    }
    Ok(connected)
}

fn codex_available(status: &codex_connection_core::ConnectionStatus) -> bool {
    status.connected && status.environment_id.is_some()
}

#[derive(Default)]
struct RuntimeConnections {
    cursor: bool,
    codex: bool,
    harnesses: HashMap<HarnessId, bool>,
}

impl RuntimeConnections {
    fn available(&self, harness: &HarnessSlug, harness_id: Option<HarnessId>) -> bool {
        match harness {
            HarnessSlug::Cursor => self.cursor,
            HarnessSlug::CodexCloud => self.codex,
            HarnessSlug::InMemory | HarnessSlug::MacroInMemory => true,
            HarnessSlug::Macrod => harness_id
                .and_then(|id| self.harnesses.get(&id))
                .copied()
                .unwrap_or(false),
            // Whether a self-hosted runtime is dialed in is not tracked here.
            HarnessSlug::SelfHosted(_) => false,
        }
    }
}

/// In-process wrapper over [`CodingAgentService`] matching the HTTP
/// `/internal/coding-agents/*` route and client contract: per-operation
/// deadlines, 1 MiB command cap before dispatch, non-replayable
/// [`CodingAgentError::DispatchDeliveryUnknown`] on create/dispatch timeout,
/// and a content-free `coding_agent` child span.
pub struct BoundedCodingAgentService<S: ?Sized> {
    inner: Arc<S>,
}

impl<S: ?Sized> Clone for BoundedCodingAgentService<S> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<S: ?Sized> BoundedCodingAgentService<S> {
    pub fn new(inner: Arc<S>) -> Self {
        Self { inner }
    }

    async fn run<T>(
        operation: &'static str,
        timeout: Duration,
        on_timeout: CodingAgentError,
        fut: impl Future<Output = Result<T, CodingAgentError>>,
    ) -> Result<T, CodingAgentError> {
        let span = tracing::info_span!("coding_agent", operation);
        tokio::time::timeout(timeout, fut)
            .instrument(span)
            .await
            .unwrap_or(Err(on_timeout))
    }
}

impl<S: CodingAgentService + ?Sized> CodingAgentService for BoundedCodingAgentService<S> {
    fn list_updates(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<AgentUpdates, CodingAgentError>> + Send + '_>> {
        Box::pin(Self::run(
            "list_updates",
            UPDATES_TIMEOUT,
            CodingAgentError::OperationFailed,
            self.inner.list_updates(user_id),
        ))
    }

    fn list(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<CodingAgent>, CodingAgentError>> + Send + '_>> {
        Box::pin(Self::run(
            "list",
            LIST_TIMEOUT,
            CodingAgentError::OperationFailed,
            self.inner.list(user_id),
        ))
    }

    fn create(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            if command.prompt.len() >= MAX_COMMAND_BYTES
                || crate::routine_sessions::exceeds_json_limit(&command, MAX_COMMAND_BYTES)
            {
                return Err(CodingAgentError::InvalidCommand);
            }
            // Cancellation cannot undo session creation or an accepted prompt:
            // report delivery as unknown so callers never replay automatically.
            Self::run(
                "create",
                DISPATCH_TIMEOUT,
                CodingAgentError::DispatchDeliveryUnknown,
                self.inner.create(command),
            )
            .await
        })
    }

    fn dispatch(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            if command.prompt.len() >= MAX_COMMAND_BYTES
                || crate::routine_sessions::exceeds_json_limit(&command, MAX_COMMAND_BYTES)
            {
                return Err(CodingAgentError::InvalidCommand);
            }
            // Cancellation cannot undo session creation or an accepted prompt:
            // report delivery as unknown so callers never replay automatically.
            Self::run(
                "dispatch",
                DISPATCH_TIMEOUT,
                CodingAgentError::DispatchDeliveryUnknown,
                self.inner.dispatch(command),
            )
            .await
        })
    }
}

#[derive(serde::Serialize)]
struct RenamePayload<'a> {
    name: &'a str,
}

#[derive(serde::Serialize)]
struct PromptPayload<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    prompt: &'a str,
}

/// Narrow subset of [`EntityAccessService`] used by [`InProcessSessionActions`].
pub(crate) trait SessionAccessReceipts: Send + Sync + 'static {
    fn session_receipt<T: entity_access_core::models::RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        session_id: &str,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send;
}

impl<A: EntityAccessService> SessionAccessReceipts for A {
    fn session_receipt<T: entity_access_core::models::RequiredPermission>(
        &self,
        user: &MacroUserIdStr<'static>,
        session_id: &str,
    ) -> impl Future<Output = Result<EntityAccessReceipt<T>, AccessError>> + Send {
        EntityAccessService::generate_entity_access_receipt::<T>(
            self,
            user,
            None,
            session_id,
            EntityType::AgentSession,
        )
    }
}

/// Narrow subset of [`AgentSessionService`] used by [`InProcessSessionActions`].
pub(crate) trait SessionMetadataActions: Send + Sync + 'static {
    fn rename_session(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send;

    fn set_archived(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        archived: bool,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send;
}

impl<T: AgentSessionService> SessionMetadataActions for T {
    fn rename_session(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        name: &str,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send {
        AgentSessionService::rename_session(self, access, name)
    }

    fn set_archived(
        &self,
        access: &EntityAccessReceipt<OwnerAccessLevel>,
        archived: bool,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send {
        AgentSessionService::set_archived(self, access, archived)
    }
}

/// Narrow subset of [`AgentSessionNotificationRecipient`] used by
/// [`InProcessSessionActions`].
pub(crate) trait SessionControlActions: Send + Sync + 'static {
    fn session_deleted(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send;

    fn control_event(
        &self,
        id: AgentSessionId,
        event: ControlEvent,
    ) -> impl Future<
        Output = agent_session_core::error::Result<agent_session_core::ports::AcceptedControl>,
    > + Send;
}

impl<T: AgentSessionNotificationRecipient> SessionControlActions for T {
    fn session_deleted(
        &self,
        id: AgentSessionId,
    ) -> impl Future<Output = agent_session_core::error::Result<()>> + Send {
        AgentSessionNotificationRecipient::session_deleted(self, id)
    }

    fn control_event(
        &self,
        id: AgentSessionId,
        event: ControlEvent,
    ) -> impl Future<
        Output = agent_session_core::error::Result<agent_session_core::ports::AcceptedControl>,
    > + Send {
        AgentSessionNotificationRecipient::control_event(self, id, event)
    }
}

/// In-process [`SessionActions`] adapter over the harness's own entity access,
/// session service, and live control recipient, matching the HTTP session
/// action routes' authorization, validation, 30 s deadline, content-free span,
/// and error mapping without a loopback HTTP hop.
pub struct InProcessSessionActions<Access, Sessions, Recipient> {
    access: Arc<Access>,
    sessions: Sessions,
    recipient: Arc<Recipient>,
}

impl<Access, Sessions: Clone, Recipient> Clone
    for InProcessSessionActions<Access, Sessions, Recipient>
{
    fn clone(&self) -> Self {
        Self {
            access: Arc::clone(&self.access),
            sessions: self.sessions.clone(),
            recipient: Arc::clone(&self.recipient),
        }
    }
}

impl<Access, Sessions, Recipient> InProcessSessionActions<Access, Sessions, Recipient>
where
    Access: SessionAccessReceipts,
    Sessions: SessionMetadataActions,
    Recipient: SessionControlActions,
{
    pub fn new(access: Arc<Access>, sessions: Sessions, recipient: Arc<Recipient>) -> Self {
        Self {
            access,
            sessions,
            recipient,
        }
    }

    async fn execute_inner(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        action: SessionAction,
    ) -> Result<SessionActionResult, SessionActionError> {
        let session_id_str = session_id.to_string();
        match action {
            SessionAction::Rename { name } => {
                let access = self
                    .access
                    .session_receipt::<OwnerAccessLevel>(&user, &session_id_str)
                    .await
                    .map_err(map_access_error)?;
                if name.len() >= MAX_SESSION_ACTION_BYTES
                    || crate::routine_sessions::exceeds_json_limit(
                        &RenamePayload { name: &name },
                        MAX_SESSION_ACTION_BYTES,
                    )
                {
                    return Err(SessionActionError::Rejected);
                }
                self.sessions
                    .rename_session(&access, &name)
                    .await
                    .map_err(map_session_error)?;
                Ok(SessionActionResult {
                    session_id,
                    message: "Session renamed.".into(),
                    action_id: None,
                    status: None,
                })
            }
            SessionAction::Archive { archived } => {
                let access = self
                    .access
                    .session_receipt::<OwnerAccessLevel>(&user, &session_id_str)
                    .await
                    .map_err(map_access_error)?;
                self.sessions
                    .set_archived(&access, archived)
                    .await
                    .map_err(map_session_error)?;
                Ok(SessionActionResult {
                    session_id,
                    message: if archived {
                        "Session archived."
                    } else {
                        "Session unarchived."
                    }
                    .into(),
                    action_id: None,
                    status: None,
                })
            }
            SessionAction::Delete => {
                let _access = self
                    .access
                    .session_receipt::<OwnerAccessLevel>(&user, &session_id_str)
                    .await
                    .map_err(map_access_error)?;
                self.recipient
                    .session_deleted(AgentSessionId::new_from_uuid(session_id))
                    .await
                    .map_err(map_session_error)?;
                Ok(SessionActionResult {
                    session_id,
                    message: "Session deleted.".into(),
                    action_id: None,
                    status: None,
                })
            }
            SessionAction::Prompt { prompt } => {
                let access = self
                    .access
                    .session_receipt::<EditAccessLevel>(&user, &session_id_str)
                    .await
                    .map_err(map_access_error)?;
                if prompt.len() >= MAX_SESSION_ACTION_BYTES
                    || crate::routine_sessions::exceeds_json_limit(
                        &PromptPayload {
                            kind: "prompt",
                            prompt: &prompt,
                        },
                        MAX_SESSION_ACTION_BYTES,
                    )
                {
                    return Err(SessionActionError::Rejected);
                }
                if prompt.trim().is_empty() {
                    return Err(SessionActionError::Forbidden);
                }
                let event = ControlEvent::authorized(
                    AgentAction::prompt(prompt),
                    None,
                    None,
                    None,
                    ControlPrincipal::Runtime(Some(user)),
                    access,
                )
                .map_err(map_session_error)?;
                let accepted = self
                    .recipient
                    .control_event(AgentSessionId::new_from_uuid(session_id), event)
                    .await
                    .map_err(map_session_error)?;
                Ok(SessionActionResult {
                    session_id,
                    message: "Prompt accepted.".into(),
                    action_id: Some(accepted.action_id.as_uuid()),
                    status: Some(map_control_disposition(accepted.disposition)),
                })
            }
            SessionAction::Stop => {
                let access = self
                    .access
                    .session_receipt::<EditAccessLevel>(&user, &session_id_str)
                    .await
                    .map_err(map_access_error)?;
                let event = ControlEvent::authorized(
                    AgentAction::Stop,
                    None,
                    None,
                    None,
                    ControlPrincipal::Runtime(Some(user)),
                    access,
                )
                .map_err(map_session_error)?;
                let accepted = self
                    .recipient
                    .control_event(AgentSessionId::new_from_uuid(session_id), event)
                    .await
                    .map_err(map_session_error)?;
                Ok(SessionActionResult {
                    session_id,
                    message: "Stop accepted.".into(),
                    action_id: Some(accepted.action_id.as_uuid()),
                    status: Some(map_control_disposition(accepted.disposition)),
                })
            }
        }
    }
}

impl<Access, Sessions, Recipient> SessionActions
    for InProcessSessionActions<Access, Sessions, Recipient>
where
    Access: SessionAccessReceipts,
    Sessions: SessionMetadataActions,
    Recipient: SessionControlActions,
{
    fn execute(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        action: SessionAction,
    ) -> Pin<Box<dyn Future<Output = Result<SessionActionResult, SessionActionError>> + Send + '_>>
    {
        let action_name = match &action {
            SessionAction::Rename { .. } => "rename",
            SessionAction::Archive { .. } => "archive",
            SessionAction::Delete => "delete",
            SessionAction::Prompt { .. } => "prompt",
            SessionAction::Stop => "stop",
        };
        let span = tracing::info_span!(
            "agent_session.tool_action",
            session_id = %session_id,
            action = action_name,
        );
        Box::pin(
            async move {
                tokio::time::timeout(
                    SESSION_ACTION_TIMEOUT,
                    self.execute_inner(user, session_id, action),
                )
                .await
                .unwrap_or(Err(SessionActionError::Unconfirmed))
            }
            .instrument(span),
        )
    }
}

fn map_control_disposition(disposition: ControlDisposition) -> SessionControlStatus {
    match disposition {
        ControlDisposition::Sent => SessionControlStatus::Sent,
        ControlDisposition::Queued => SessionControlStatus::Queued,
    }
}

fn map_access_error(error: AccessError) -> SessionActionError {
    match error {
        AccessError::Unauthorized
        | AccessError::UnauthorizedWithMessage(_)
        | AccessError::NotFound(_) => SessionActionError::Forbidden,
        AccessError::BadRequest(_) => SessionActionError::Rejected,
        AccessError::Unavailable(_) | AccessError::Internal(_) => SessionActionError::Unconfirmed,
    }
}

fn map_session_error(error: AgentSessionError) -> SessionActionError {
    match error {
        AgentSessionError::Forbidden
        | AgentSessionError::NoRuntimeAccess(_)
        | AgentSessionError::SharingRefused
        | AgentSessionError::QueuedControlNotFound => SessionActionError::Forbidden,
        AgentSessionError::TeamSharing(error) => match error {
            TeamSharePolicyError::MissingActor | TeamSharePolicyError::NotOwner => {
                SessionActionError::Forbidden
            }
            _ => SessionActionError::Rejected,
        },
        AgentSessionError::Disconnected(_)
        | AgentSessionError::RuntimeUnavailable(_)
        | AgentSessionError::ElicitationNotPending(_)
        | AgentSessionError::InvalidSharing(_)
        | AgentSessionError::InvalidActivityQuery(_)
        | AgentSessionError::InvalidAgentDefaults(_)
        | AgentSessionError::SharingChanged
        | AgentSessionError::QueuedControlNotEditable
        | AgentSessionError::EmptyQueuedPrompt
        | AgentSessionError::ControlQueueFull(_)
        | AgentSessionError::TooManyPreviewIds(_)
        | AgentSessionError::TooManyPullRequests(_)
        | AgentSessionError::InvalidPullRequestUrl
        | AgentSessionError::Archived(_)
        | AgentSessionError::AnswersConversation(_)
        | AgentSessionError::PermissionRequestNotFound(_)
        | AgentSessionError::PermissionOptionUnknown(_)
        | AgentSessionError::InvalidName(_) => SessionActionError::Rejected,
        AgentSessionError::Draining(session_id) => {
            tracing::info!(%session_id, "session action refused: this replica is draining");
            SessionActionError::Unconfirmed
        }
        AgentSessionError::InvalidSessionPurpose
        | AgentSessionError::NotFound(_)
        | AgentSessionError::Admission(_)
        | AgentSessionError::InvalidRepositorySelection(_)
        | AgentSessionError::AlreadyConnected(_)
        | AgentSessionError::ManagedElsewhere(_)
        | AgentSessionError::FencedOut(_)
        | AgentSessionError::Handshake(_)
        | AgentSessionError::TeamAgentComputer
        | AgentSessionError::ThreadSessionExists
        | AgentSessionError::SessionIdTaken(_)
        | AgentSessionError::UnknownOwner
        | AgentSessionError::OwnerNotUser(_)
        | AgentSessionError::ResumeUnsupported(_)
        | AgentSessionError::DeliveryTimedOut(_)
        | AgentSessionError::LogTimedOut(_)
        | AgentSessionError::Transport(_)
        | AgentSessionError::Action(_)
        | AgentSessionError::Acp(_)
        | AgentSessionError::Unknown(_)
        | AgentSessionError::Fold(_) => SessionActionError::Unconfirmed,
    }
}

/// Startup-only binding cell that hands the in-process coding-agent and
/// session-action adapters to tool contexts built before the harness exists.
///
/// Bound atomically once immediately after [`AgentHarnessService`] is
/// constructed and before any HTTP listener, background consumer, or runtime
/// command loop begins serving. Calls arriving before binding fail closed
/// without panicking.
#[derive(Clone, Default)]
pub struct LateBoundCodingAgentToolContext {
    inner: Arc<OnceLock<CodingAgentToolContext>>,
}

impl LateBoundCodingAgentToolContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tool_context(&self) -> CodingAgentToolContext {
        CodingAgentToolContext {
            service: Arc::new(LateBoundCodingAgentService(Arc::clone(&self.inner))),
            sessions: Arc::new(LateBoundSessionActions(Arc::clone(&self.inner))),
        }
    }

    pub fn bind(
        &self,
        service: Arc<dyn CodingAgentService>,
        sessions: Arc<dyn SessionActions>,
    ) -> Result<(), &'static str> {
        self.inner
            .set(CodingAgentToolContext { service, sessions })
            .map_err(|_| "coding agent tool context was initialized twice")
    }
}

struct LateBoundCodingAgentService(Arc<OnceLock<CodingAgentToolContext>>);

impl CodingAgentService for LateBoundCodingAgentService {
    fn list_updates(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<AgentUpdates, CodingAgentError>> + Send + '_>> {
        Box::pin(async move {
            let Some(context) = self.0.get() else {
                tracing::error!("coding agent service invoked before initialization");
                return Err(CodingAgentError::OperationFailed);
            };
            context.service.list_updates(user_id).await
        })
    }

    fn list(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<CodingAgent>, CodingAgentError>> + Send + '_>> {
        Box::pin(async move {
            let Some(context) = self.0.get() else {
                tracing::error!("coding agent service invoked before initialization");
                return Err(CodingAgentError::OperationFailed);
            };
            context.service.list(user_id).await
        })
    }

    fn create(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            let Some(context) = self.0.get() else {
                tracing::error!("coding agent service invoked before initialization");
                return Err(CodingAgentError::OperationFailed);
            };
            context.service.create(command).await
        })
    }

    fn dispatch(
        &self,
        command: DispatchCodingAgentRequest,
    ) -> Pin<Box<dyn Future<Output = Result<DispatchedCodingAgent, CodingAgentError>> + Send + '_>>
    {
        Box::pin(async move {
            let Some(context) = self.0.get() else {
                tracing::error!("coding agent service invoked before initialization");
                return Err(CodingAgentError::OperationFailed);
            };
            context.service.dispatch(command).await
        })
    }
}

struct LateBoundSessionActions(Arc<OnceLock<CodingAgentToolContext>>);

impl SessionActions for LateBoundSessionActions {
    fn execute(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        action: SessionAction,
    ) -> Pin<Box<dyn Future<Output = Result<SessionActionResult, SessionActionError>> + Send + '_>>
    {
        Box::pin(async move {
            let Some(context) = self.0.get() else {
                tracing::error!("session actions invoked before initialization");
                return Err(SessionActionError::Unconfirmed);
            };
            context.sessions.execute(user, session_id, action).await
        })
    }
}

/// Reuse the shared domain service for the HTTP `/coding-agents` and
/// `/internal/coding-agents/*` routes.
pub fn router<Service, Auth>(
    service: Arc<Service>,
    authorization: MacroAuthorizationState<Auth>,
) -> Router
where
    Service: CodingAgentService,
    Auth: MacroAuthorizationService,
{
    coding_agents_router(CodingAgentsState::new(service, authorization))
}
