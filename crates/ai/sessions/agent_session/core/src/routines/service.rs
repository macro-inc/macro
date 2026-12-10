use agent_fold_core::lifecycle::LifecycleFold;
use agent_fold_core::model::Author;
use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use model_owner::Owner;

use super::status::action_status;
use super::{ConnectedApps, RoutineSessions, models::*};
use crate::error::AgentSessionError;
use crate::model::{AgentMcpServer, AgentMcpServers, AgentSession, AgentSessionId};
use crate::ports::{
    AgentSessionNotificationRecipient, BotDirectory, ControlDisposition, ControlEvent,
    ExternalSessionRequester, ManagedPersonaError, OpenManagedSession, RequestedExternalSession,
    SelectedPersona, SessionOpener, persona_for_owner,
};
use crate::service::AgentSessionService;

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
        let persona = self.select(&command.selection).await?;
        let selection = command.selection;
        let owner = Owner::User(selection.owner.clone());
        let requested_effort = command.reasoning_effort.clone();
        let is_managed = matches!(persona, SelectedPersona::Managed(_));
        let session = match persona {
            SelectedPersona::Managed(mut profile) => {
                if let Some(managed) = &mut profile.profile {
                    add_routine_apps(&mut managed.mcp_servers, &selection.mcp_servers);
                }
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
                        parent_session_id: command.parent_session_id,
                        reasoning_effort: command.reasoning_effort,
                    })
                    .await
            }
            SelectedPersona::External { bot_id } => {
                self.external
                    .request(RequestedExternalSession {
                        session_id: command.session_id,
                        bot_id,
                        owner: selection.owner,
                        repo_url: None,
                        model: selection.model.clone(),
                        source: command.source,
                        visibility: command.visibility,
                        origin: command.origin,
                    })
                    .await
            }
        }
        .map_err(session_error)?;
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
        let reasoning_effort_applied = requested_effort.is_some()
            && is_managed
            && matches!(session.harness.as_str(), "in-memory" | "macro-inmem");
        Ok(PreparedRoutineSession {
            session_id: session.id,
            reasoning_effort_applied,
        })
    }

    async fn prompt(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        self.prompt_with_reasoning_effort(command, None).await
    }

    async fn prompt_with_reasoning_effort(
        &self,
        command: PromptRoutineSession,
        reasoning_effort: Option<String>,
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
        if let Some(effort) = reasoning_effort {
            let _ = self
                .controls
                .control_event(
                    action.session_id,
                    ControlEvent {
                        action: AgentAction::set_config_option("reasoning_effort", effort),
                        action_id: Some(AgentActionId::mint()),
                        actor: Some(action.owner.clone()),
                        context: None,
                        client: None,
                        prompter: crate::model::PrompterKind::Program,
                    },
                )
                .await
                .map_err(prompt_error)?;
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
                    prompter: crate::model::PrompterKind::Program,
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

    async fn follow_up(
        &self,
        command: PromptRoutineSession,
    ) -> Result<RoutinePromptAccepted, RoutineSessionError> {
        let action = command.action;
        self.owned_session(&action).await?;
        if command.prompt.trim().is_empty() {
            return Err(RoutineSessionError::InvalidCommand);
        }
        let mut prompt = AgentAction::prompt(command.prompt);
        if let AgentAction::Prompt(prompt) = &mut prompt {
            prompt.withhold_content = command.withhold_content;
        }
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
                    prompter: crate::model::PrompterKind::Program,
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
                    prompter: crate::model::PrompterKind::Program,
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
        if session.source != crate::model::SessionSource::Routine && !session.is_background() {
            return Err(RoutineSessionError::Forbidden);
        }
        self.sessions
            .delete_session(command.session_id)
            .await
            .map_err(session_error)
    }
}

/// Tool calls and turns in a session's effective history.
fn activity(entries: Vec<crate::model::StoredAgentSessionLog>) -> RoutineActivity {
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
                .filter(|part| matches!(part, agent_fold_core::model::MessagePart::ToolUse { .. }))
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

fn session_error(error: AgentSessionError) -> RoutineSessionError {
    match error {
        #[cfg(feature = "admission")]
        AgentSessionError::Admission(error) => RoutineSessionError::Admission(error),
        AgentSessionError::Forbidden
        | AgentSessionError::UnknownOwner
        | AgentSessionError::OwnerNotUser(_) => RoutineSessionError::Forbidden,
        AgentSessionError::SessionIdTaken(_) => RoutineSessionError::Conflict,
        AgentSessionError::TeamAgentComputer => RoutineSessionError::TeamAgentComputer,
        AgentSessionError::RuntimeUnavailable(_) | AgentSessionError::Disconnected(_) => {
            RoutineSessionError::RuntimeUnavailable
        }
        _ => RoutineSessionError::OperationFailed,
    }
}

#[cfg(test)]
mod test;
