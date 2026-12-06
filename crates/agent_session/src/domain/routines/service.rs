use agent_fold::domain::lifecycle::LifecycleFold;
use agent_fold::domain::model::Author;
use agent_runtime_protocol::domain::action::{AgentAction, AgentActionId};
use model_owner::Owner;

use super::status::action_status;
use super::{ConnectedApps, RoutineSessions, models::*};
use crate::domain::error::AgentSessionError;
use crate::domain::model::{
    AgentMcpServer, AgentMcpServers, AgentSession, AgentSessionId, SessionSource,
};
use crate::domain::ports::{
    AgentSessionNotificationRecipient, BotDirectory, ControlDisposition, ControlEvent,
    ExternalSessionRequester, ManagedPersonaError, OfflineRuntime, OpenManagedSession,
    RUNTIME_ANSWER_TIMEOUT, RequestedExternalSession, SelectedPersona, SessionOpener,
    persona_for_owner,
};
use crate::domain::service::AgentSessionService;
use tokio::time::Instant;

/// Domain orchestration using the same provisioning and controls as interactive sessions.
#[derive(Clone)]
pub struct RoutineSessionsService<Bots, Opener, External, Sessions, Controls, Apps> {
    bots: Bots,
    opener: Opener,
    external: External,
    sessions: Sessions,
    controls: Controls,
    apps: Apps,
}

impl<Bots, Opener, External, Sessions, Controls, Apps>
    RoutineSessionsService<Bots, Opener, External, Sessions, Controls, Apps>
{
    /// Compose existing capabilities; no new runtime or persistence implementation.
    pub fn new(
        bots: Bots,
        opener: Opener,
        external: External,
        sessions: Sessions,
        controls: Controls,
        apps: Apps,
    ) -> Self {
        Self {
            bots,
            opener,
            external,
            sessions,
            controls,
            apps,
        }
    }
}

impl<Bots, Opener, External, Sessions, Controls, Apps>
    RoutineSessionsService<Bots, Opener, External, Sessions, Controls, Apps>
where
    Bots: BotDirectory,
    Sessions: AgentSessionService,
    Apps: ConnectedApps,
{
    async fn select(
        &self,
        selection: &ValidateRoutineSession,
    ) -> Result<SelectedPersona, RoutineSessionError> {
        if selection
            .model
            .as_ref()
            .is_some_and(|model| model.trim().is_empty())
        {
            return Err(RoutineSessionError::InvalidCommand);
        }
        let persona = persona_for_owner(
            &self.bots,
            selection.bot_id,
            &Owner::User(selection.owner.clone()),
        )
        .await
        .map_err(|error| match error {
            ManagedPersonaError::Forbidden | ManagedPersonaError::OwnerNotUser(_) => {
                RoutineSessionError::Forbidden
            }
            ManagedPersonaError::TeamAgentComputer => RoutineSessionError::TeamAgentComputer,
            ManagedPersonaError::Lookup(error) => session_error(error),
            ManagedPersonaError::Unknown
            | ManagedPersonaError::NotAgent
            | ManagedPersonaError::UnmanagedSystemBot => RoutineSessionError::PersonaUnavailable,
        })?;
        self.require_apps(selection, &persona).await?;
        Ok(persona)
    }

    /// Checked on save and again before every run, so an app disconnected
    /// since fails the run instead of leaving the agent without it.
    async fn require_apps(
        &self,
        selection: &ValidateRoutineSession,
        persona: &SelectedPersona,
    ) -> Result<(), RoutineSessionError> {
        if selection.mcp_servers.is_empty() {
            return Ok(());
        }
        if matches!(persona, SelectedPersona::External { .. }) {
            return Err(RoutineSessionError::AppsUnsupported);
        }
        let required: Vec<&str> = selection
            .mcp_servers
            .iter()
            .map(|server| server.app_slug.as_str())
            .collect();
        let connected = self
            .apps
            .all_connected(&selection.owner, &required)
            .await
            .map_err(|error| {
                tracing::warn!(error = ?error, "could not read a routine owner's connected apps");
                RoutineSessionError::OperationFailed
            })?;
        if connected {
            Ok(())
        } else {
            Err(RoutineSessionError::AppNotConnected)
        }
    }

    async fn owned_session(
        &self,
        action: &RoutineSessionAction,
    ) -> Result<AgentSession, RoutineSessionError> {
        validate_session_id(action.session_id)?;
        if action.action_id.as_uuid().get_version_num() != 7 {
            return Err(RoutineSessionError::InvalidCommand);
        }
        let session = self
            .sessions
            .get_session(action.session_id)
            .await
            .map_err(session_error)?;
        if session.id != action.session_id
            || session.bot_id != action.bot_id
            || session.owner_id != Owner::User(action.owner.clone())
        {
            return Err(RoutineSessionError::Forbidden);
        }
        Ok(session)
    }
}

impl<Bots, Opener, External, Sessions, Controls, Apps> RoutineSessions
    for RoutineSessionsService<Bots, Opener, External, Sessions, Controls, Apps>
where
    Bots: BotDirectory,
    Opener: SessionOpener,
    External: ExternalSessionRequester,
    Sessions: AgentSessionService,
    Controls: AgentSessionNotificationRecipient,
    Apps: ConnectedApps,
{
    async fn validate(
        &self,
        command: ValidateRoutineSession,
    ) -> Result<ValidatedRoutineSession, RoutineSessionError> {
        let persona = self.select(&command).await?;
        Ok(ValidatedRoutineSession {
            managed: matches!(persona, SelectedPersona::Managed(_)),
        })
    }

    async fn prepare(
        &self,
        command: PrepareRoutineSession,
    ) -> Result<PreparedRoutineSession, RoutineSessionError> {
        validate_session_id(command.session_id)?;
        // A routine's run is prepared inside the scheduler's request, which
        // its route cuts off at 30 s. Until an external runtime has answered,
        // everything comes out of one budget taken now: a slow lookup shortens
        // the wait instead of pushing it past the route.
        let deadline = (command.source == SessionSource::Routine)
            .then(|| Instant::now() + super::ROUTINE_PREPARE_BUDGET);
        let persona = within(deadline, self.select(&command.selection)).await?;
        let selection = command.selection;
        let owner = Owner::User(selection.owner.clone());
        let session = match persona {
            SelectedPersona::Managed(mut profile) => {
                if let Some(managed) = &mut profile.profile {
                    add_routine_apps(&mut managed.mcp_servers, &selection.mcp_servers);
                }
                // A managed sandbox keeps the route's own limit: one can take
                // longer than the budget to start and still answer in time.
                self.opener
                    .open_managed_session(OpenManagedSession {
                        id: Some(command.session_id),
                        repo_url: None,
                        repo_branch: None,
                        owner: owner.clone(),
                        prompt: None,
                        profile: Some(profile),
                        instructions: command.instructions,
                        model: selection.model.clone(),
                        source: command.source,
                        visibility: command.visibility,
                        origin: command.origin,
                        billing: command.billing,
                    })
                    .await
                    .map_err(session_error)?
            }
            SelectedPersona::External { bot_id } => {
                // Nobody is watching a routine's run: an offline machine is
                // refused at once, and the runtime has what is left of the
                // budget to answer. An agent's dispatch or a draft waits as
                // the composer does.
                let (answer_within, offline) = match deadline {
                    Some(deadline) => (
                        deadline.saturating_duration_since(Instant::now()),
                        OfflineRuntime::Refuse,
                    ),
                    None => (RUNTIME_ANSWER_TIMEOUT, OfflineRuntime::Ask),
                };
                let requested = self.external.request(RequestedExternalSession {
                    session_id: command.session_id,
                    bot_id,
                    owner: selection.owner,
                    repo_url: None,
                    model: selection.model.clone(),
                    source: command.source,
                    visibility: command.visibility,
                    origin: command.origin,
                    answer_within,
                    offline,
                });
                // The requester keeps to the deadline itself; this also cuts
                // off its claim of a session that answered at the last moment.
                within(deadline, async { requested.await.map_err(session_error) }).await?
            }
        };
        if session.id != command.session_id
            || session.bot_id != selection.bot_id
            || session.owner_id != owner
        {
            return Err(RoutineSessionError::SessionMismatch);
        }
        if selection
            .model
            .as_ref()
            .is_some_and(|model| *model != session.model)
        {
            return Err(RoutineSessionError::ModelMismatch);
        }
        Ok(PreparedRoutineSession {
            session_id: session.id,
        })
    }

    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        let action = command.action;
        self.owned_session(&action).await?;
        if command.prompt.trim().is_empty() {
            return Err(RoutineSessionError::InvalidCommand);
        }
        let log = self
            .sessions
            .session_log(action.session_id)
            .await
            .map_err(session_error)?;
        let mut fold = LifecycleFold::new();
        for row in log.entries {
            let _ = fold.push(row.entry);
        }
        if fold
            .inner()
            .messages()
            .iter()
            .any(|message| matches!(message.author, Author::User { .. }))
            || !self
                .controls
                .queued_controls(action.session_id)
                .await
                .map_err(session_error)?
                .is_empty()
        {
            return Err(RoutineSessionError::Conflict);
        }
        let mut prompt = AgentAction::prompt(command.prompt);
        if let AgentAction::Prompt(prompt) = &mut prompt {
            prompt.withhold_content = command.withhold_content;
        }
        // A history check is a guard against known replays, not an exactly-once
        // transaction. Never retry this call after a lost or failed response.
        let accepted = self
            .controls
            .control_event(
                action.session_id,
                ControlEvent {
                    action: prompt,
                    action_id: Some(action.action_id),
                    actor: Some(action.owner),
                    context: command.context,
                    client: None,
                    // A routine's step has no person behind its words.
                    prompter: crate::domain::model::PrompterKind::Program,
                },
            )
            .await
            .map_err(prompt_error)?;
        if accepted.action_id != action.action_id {
            return Err(RoutineSessionError::PromptDeliveryUnknown);
        }
        Ok(RoutinePromptAccepted {
            action_id: accepted.action_id,
            queued: accepted.disposition == ControlDisposition::Queued,
        })
    }

    async fn status(
        &self,
        command: RoutineSessionAction,
    ) -> Result<RoutineActionStatus, RoutineSessionError> {
        let session = self.owned_session(&command).await?;
        let log = self
            .sessions
            .session_log(command.session_id)
            .await
            .map_err(session_error)?;
        Ok(action_status(
            log.entries,
            command.action_id,
            &session.status,
        ))
    }

    async fn cancel(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        self.owned_session(&command).await?;
        // A stop is a separate control, never another prompt under the initial id.
        self.controls
            .control_event(
                command.session_id,
                ControlEvent {
                    action: AgentAction::Stop,
                    action_id: Some(AgentActionId::mint()),
                    actor: Some(command.owner),
                    context: None,
                    client: None,
                    // A routine's step has no person behind its words.
                    prompter: crate::domain::model::PrompterKind::Program,
                },
            )
            .await
            .map_err(session_error)?;
        Ok(())
    }

    async fn activity(
        &self,
        command: RoutineSessionAction,
    ) -> Result<RoutineActivity, RoutineSessionError> {
        self.owned_session(&command).await?;
        let log = self
            .sessions
            .session_log(command.session_id)
            .await
            .map_err(session_error)?;
        Ok(activity(log.entries))
    }

    async fn delete(&self, command: RoutineSessionAction) -> Result<(), RoutineSessionError> {
        let session = self.owned_session(&command).await?;
        // A routine's run, or a draft's session: the two kinds the scheduler
        // opens. Anything else is the person's own.
        if session.source != crate::domain::model::SessionSource::Routine
            && !session.is_background()
        {
            return Err(RoutineSessionError::Forbidden);
        }
        self.sessions
            .delete_session(command.session_id)
            .await
            .map_err(session_error)
    }
}

/// Tool calls and turns in a session's effective history.
fn activity(entries: Vec<crate::domain::model::StoredAgentSessionLog>) -> RoutineActivity {
    let mut fold = LifecycleFold::new();
    for row in entries {
        let _ = fold.push(row.entry);
    }
    let messages = fold.inner().messages();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    RoutineActivity {
        tool_calls: count(
            messages
                .iter()
                .filter(|message| matches!(message.author, Author::Agent))
                .flat_map(|message| message.parts.iter())
                .filter(|part| {
                    matches!(part, agent_fold::domain::model::MessagePart::ToolUse { .. })
                })
                .count(),
        ),
        turns: count(
            messages
                .iter()
                .filter(|message| matches!(message.author, Author::User { .. }))
                .count(),
        ),
    }
}

/// An agent limited to selected apps also gets the routine's. One that uses
/// every app its runner connected already has them: they are required to be
/// connected.
fn add_routine_apps(servers: &mut AgentMcpServers, required: &[AgentMcpServer]) {
    if let AgentMcpServers::Selected { servers } = servers {
        for app in required {
            if !servers.iter().any(|server| server.app_slug == app.app_slug) {
                servers.push(app.clone());
            }
        }
    }
}

fn validate_session_id(id: AgentSessionId) -> Result<(), RoutineSessionError> {
    if id.as_uuid().get_version_num() != 7 {
        return Err(RoutineSessionError::InvalidCommand);
    }
    Ok(())
}

fn prompt_error(error: AgentSessionError) -> RoutineSessionError {
    match error {
        #[cfg(feature = "admission")]
        AgentSessionError::Admission(error) => RoutineSessionError::Admission(error),
        _ => RoutineSessionError::PromptDeliveryUnknown,
    }
}

/// Runs `work` until `deadline`, when there is one. Past it the work is
/// dropped and the run's preparation fails as uncertain: a runtime may still
/// have created the session, and the scheduler checks for it and stops it.
async fn within<T>(
    deadline: Option<Instant>,
    work: impl Future<Output = Result<T, RoutineSessionError>>,
) -> Result<T, RoutineSessionError> {
    let Some(deadline) = deadline else {
        return work.await;
    };
    tokio::time::timeout_at(deadline, work)
        .await
        .unwrap_or_else(|_| {
            tracing::warn!(
                budget_secs = super::ROUTINE_PREPARE_BUDGET.as_secs(),
                "a routine's run was not prepared within its budget"
            );
            Err(RoutineSessionError::OperationFailed)
        })
}

fn session_error(error: AgentSessionError) -> RoutineSessionError {
    match error {
        #[cfg(feature = "admission")]
        AgentSessionError::Admission(error) => RoutineSessionError::Admission(error),
        AgentSessionError::Forbidden
        | AgentSessionError::UnknownOwner
        | AgentSessionError::OwnerNotUser(_) => RoutineSessionError::Forbidden,
        AgentSessionError::SessionIdTaken(_) => RoutineSessionError::Conflict,
        // No session under the id: a run whose preparation failed never
        // made one, and the scheduler still asks after it and stops it.
        AgentSessionError::NotFound(_) => RoutineSessionError::SessionNotFound,
        AgentSessionError::TeamAgentComputer => RoutineSessionError::TeamAgentComputer,
        AgentSessionError::RuntimeUnavailable(_) | AgentSessionError::Disconnected(_) => {
            RoutineSessionError::RuntimeUnavailable
        }
        _ => RoutineSessionError::OperationFailed,
    }
}

#[cfg(test)]
mod test;
