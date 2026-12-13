//! Quota and runtime-access admission at ingress and dispatch, and rejection
//! of waiting commands. Session owners fund managed inference; the actor can be
//! a collaborator.

use super::*;
use crate::model::{RuntimeAccessFacts, RuntimeGate};
use agent_session_core::error::NO_RUNTIME_ACCESS_CODE;
use agent_session_core::events::{
    AgentSessionLifecycleEvent, CommandFailure, CommandRejectedMetadata,
};
use ai_billing_core::AiAdmissionError;
use ai_usage_core::AiFeature;

impl<
    Sessions,
    Containers,
    Announcer,
    Runtimes,
    PromptContext,
    PromptComposer,
    Egress,
    Lifecycle,
    Notifier,
>
    AgentHarnessInner<
        Sessions,
        Containers,
        Announcer,
        Runtimes,
        PromptContext,
        PromptComposer,
        Egress,
        Lifecycle,
        Notifier,
    >
where
    Sessions: AgentSessionService,
    Containers: ContainerManager,
    Announcer: SessionAnnouncer,
    Runtimes: RuntimeConnections,
    PromptContext: MessagePromptContext,
    PromptComposer: AgentPromptComposer,
    Egress: SandboxEgressProvisioner,
    Lifecycle: AgentSessionLifecyclePublisher,
    Notifier: AgentSessionNotifier,
{
    /// Origin-bearing commands must be authorized even when they will only
    /// queue (or arrived over the internal forwarding bus). Direct controls
    /// carry the access check performed when constructing `ControlEvent`.
    pub(super) async fn authorize_action(&self, command: &DeliverAction) -> Result<()> {
        if let Some(origin) = &command.announce {
            let actor = command.actor.as_ref().ok_or(AgentSessionError::Forbidden)?;
            self.prompt_context.authorize_origin(actor, origin).await?;
        }
        Ok(())
    }

    /// A prompt reaches a registered runtime only while it may run there.
    /// Checked when it is accepted, and again when it dispatches: access
    /// removed while it waited must stop it too.
    pub(super) async fn authorize_runtime(
        &self,
        session_id: AgentSessionId,
        command: &DeliverAction,
    ) -> Result<()> {
        let Some(reason) = self
            .runtime_refusal(session_id, &command.action, command.actor.as_ref())
            .await?
        else {
            return Ok(());
        };
        self.refuse_prompt(
            session_id,
            command.id,
            command.announce.as_ref(),
            command.actor.clone(),
            &reason,
        )
        .await?;
        Err(AgentSessionError::NoRuntimeAccess(reason).into())
    }

    /// Why an action may not reach the session's runtime, or `None` when it
    /// may. A sandboxed coder session whose owner is outside staff never
    /// runs again ([`hold_coder_to_staff`]), so its waiting turns are refused
    /// and dropped rather than put back to be refused at every dispatch.
    ///
    /// On an agent's registered runtime (a paired machine or a Macro
    /// computer) a turn is held to [`RuntimeAccessFacts::may_run`], and a
    /// person's answer to the agent or change of its model or options to
    /// [`RuntimeAccessFacts::person_may_control`] ([`RuntimeGate`]). A
    /// person's action is also refused while the session is still attached to
    /// a runtime its agent is no longer bound to: the access checked is the
    /// bound runtime's, not that one's.
    pub(super) async fn runtime_refusal(
        &self,
        session_id: AgentSessionId,
        action: &AgentAction,
        actor: Option<&MacroUserIdStr<'static>>,
    ) -> Result<Option<String>> {
        let session = self.sessions.get_session(session_id).await?;
        if coder_refused(&session)? {
            return Ok(Some(CODER_STAFF_ONLY.to_owned()));
        }
        let gate = RuntimeGate::of(action);
        if gate == RuntimeGate::Open
            || AgentKind::for_session(session.bot_id, &session.harness)? != AgentKind::External
        {
            return Ok(None);
        }
        // The harness's own changes (the model it selects when the session
        // opens) name nobody. Controls from outside the harness that name
        // nobody never get this far: see `personless_refusal`.
        if gate == RuntimeGate::PersonControl && actor.is_none() {
            return Ok(None);
        }
        if actor.is_some() && self.attached_elsewhere(&session).await? {
            tracing::warn!(
                agent.session.id = %session_id,
                bot_id = %session.bot_id,
                ?gate,
                "refused a person's action: the session is attached to a runtime its agent is no longer bound to"
            );
            return Ok(Some(MOVED_OFF_RUNTIME.to_owned()));
        }
        let facts = self.runtime_facts(&session, actor).await?;
        let Some(facts) = facts else {
            return Ok(None);
        };
        let allowed = match gate {
            RuntimeGate::Turn => facts.may_run(),
            RuntimeGate::PersonControl => facts.person_may_control(),
            RuntimeGate::Open => true,
        };
        if allowed {
            return Ok(None);
        }
        tracing::warn!(
            agent.session.id = %session_id,
            bot_id = %session.bot_id,
            resident = facts.resident,
            ?gate,
            "refused an action: no access to the agent's runtime"
        );
        Ok(Some(match gate {
            RuntimeGate::PersonControl => person_refusal_reason(&facts.runtime_name),
            RuntimeGate::Turn | RuntimeGate::Open => runtime_refusal_reason(&facts),
        }))
    }

    /// Refuse a person's answer to the agent, or change of its model or
    /// options, that they may not make on the session's runtime. Only the
    /// caller hears why: nothing was queued or announced.
    pub(super) async fn authorize_control(
        &self,
        session_id: AgentSessionId,
        command: &DeliverAction,
    ) -> Result<()> {
        match self
            .runtime_refusal(session_id, &command.action, command.actor.as_ref())
            .await?
        {
            Some(reason) => Err(AgentSessionError::NoRuntimeAccess(reason).into()),
            None => Ok(()),
        }
    }

    /// Why an action that names no person, arriving from outside the harness
    /// (a bot credential acting for nobody), may not reach the session's
    /// runtime, or `None` when it may. On an agent's registered runtime a turn
    /// or a control acts for someone, and with nobody named it would run on
    /// the agent owner's access. Stopping and compacting stay open. The
    /// harness's own actions never come through here.
    ///
    /// `action` is `None` for an edit of a queued prompt, which becomes the
    /// editor's prompt.
    pub(super) async fn personless_refusal(
        &self,
        session_id: AgentSessionId,
        action: Option<&AgentAction>,
    ) -> Result<Option<String>> {
        if action.is_some_and(|action| RuntimeGate::of(action) == RuntimeGate::Open) {
            return Ok(None);
        }
        let session = self.sessions.get_session(session_id).await?;
        if AgentKind::for_session(session.bot_id, &session.harness)? != AgentKind::External {
            return Ok(None);
        }
        let runtime = match self.runtime_facts(&session, None).await? {
            Some(facts) => facts.runtime_name,
            None if self.attached_elsewhere(&session).await? => {
                return Ok(Some(MOVED_OFF_RUNTIME.to_owned()));
            }
            None => return Ok(None),
        };
        tracing::warn!(
            agent.session.id = %session_id,
            bot_id = %session.bot_id,
            "refused an action that acts for nobody on the agent's runtime"
        );
        Ok(Some(personless_refusal_reason(&runtime)))
    }

    async fn runtime_facts(
        &self,
        session: &AgentSession,
        actor: Option<&MacroUserIdStr<'static>>,
    ) -> Result<Option<RuntimeAccessFacts>> {
        self.runtimes
            .access_facts(session.bot_id, actor)
            .await
            .map_err(|error| HarnessError::RuntimeDirectory(rootcause::report!(error).into()))
    }

    /// Whether the session is attached to a live runtime connection here
    /// whose harness is not its agent's current binding: the agent was
    /// unbound from that runtime, or moved to another, while the session
    /// stayed attached. A redial on the same harness is not elsewhere.
    async fn attached_elsewhere(&self, session: &AgentSession) -> Result<bool> {
        let Some(serving) = self
            .sessions
            .attached_connection(session.id)
            .and_then(|attached| self.runtimes.harness_of_connection(attached))
        else {
            return Ok(false);
        };
        let bound = self
            .runtimes
            .bound_harness(session.bot_id)
            .await
            .map_err(AgentSessionError::Unknown)?;
        Ok(bound != Some(serving))
    }

    /// Settle a prompt refused for runtime access: its conversation turn
    /// fails, the conversation it came from is told why, and so are the
    /// session's viewers. Telling the conversation is best effort: the
    /// refusal stands either way.
    pub(super) async fn refuse_prompt(
        &self,
        session_id: AgentSessionId,
        action_id: AgentActionId,
        origin: Option<&AnnounceOrigin>,
        actor: Option<MacroUserIdStr<'static>>,
        reason: &str,
    ) -> Result<()> {
        let conversation_store = self.conversation_turns.as_ref().filter(|_| {
            origin.is_some_and(|origin| {
                origin.reply_placement == crate::model::ReplyPlacement::Timeline
            })
        });
        if let Some(store) = conversation_store {
            store.fail_queued(action_id).await?;
        }
        if let (Some(origin), Some(triggered_by)) = (origin, actor.clone())
            && !origin.reuse_origin_message
        {
            let session = self.sessions.get_session(session_id).await?;
            let presented = self
                .announcer
                .present(crate::model::ReplyPresentation {
                    session_id,
                    bot_id: session.bot_id,
                    triggered_by,
                    parent: origin.parent.clone(),
                    thread_id: origin.reply_placement.thread_id(origin.thread_id),
                    message_id: refusal_message_id(session_id, action_id),
                    turn: agent_fold_core::model::TurnId(0),
                    segments: Vec::new(),
                    link: false,
                    pending: false,
                    outcome: Some(ReplyOutcome::Refused(reason.to_owned())),
                    notify: true,
                })
                .await;
            if let Err(error) = presented {
                tracing::warn!(
                    ?error,
                    %session_id,
                    %action_id,
                    "could not say in the conversation why a prompt was refused"
                );
            }
        }
        if let Some(store) = conversation_store {
            store
                .finalize_reply(action_id, &ReplyOutcome::Failed)
                .await?;
        }
        self.publish_command_rejected(
            session_id,
            action_id,
            actor,
            None,
            CommandFailure {
                code: NO_RUNTIME_ACCESS_CODE.to_owned(),
                message: reason.to_owned(),
                retryable: false,
            },
        )
        .await;
        Ok(())
    }

    pub(super) async fn admit_session(&self, session: &AgentSession) -> Result<()> {
        let kind = AgentKind::for_session(session.bot_id, &session.harness)?;
        if !macro_funded(kind) {
            return Ok(());
        }
        // Never use the actor or a system fallback for a missing user owner.
        self.admit_agent_session(session.bot_id, session.owner_user()?)
            .await
    }

    /// Admit Macro-funded agent work for `owner`: through [`SessionFunding`],
    /// so an agent on its own usable key never spends the allowance.
    ///
    /// [`SessionFunding`]: agent_api_keys_core::SessionFunding
    async fn admit_agent_session(&self, bot: BotId, owner: &MacroUserIdStr<'_>) -> Result<()> {
        self.funding
            .admit(Some(bot.as_uuid()), owner, AiFeature::AgentSession)
            .await?;
        Ok(())
    }

    pub(super) async fn admit_session_id(&self, session_id: AgentSessionId) -> Result<()> {
        self.admit_session(&self.sessions.get_session(session_id).await?)
            .await
    }

    /// Check waiting work without consuming it. Unavailability leaves it for
    /// the next ordinary queue-driving event, not an immediate retry loop.
    pub(super) async fn revalidate_queue(&self, session_id: AgentSessionId) -> Result<()> {
        let session = self.sessions.get_session(session_id).await?;
        // Never funded: each waiting turn is refused at dispatch instead
        // (`runtime_refusal`), and dropped.
        if coder_refused(&session)? {
            return Ok(());
        }
        if let Err(error) = self.admit_session(&session).await {
            self.reject_waiting_on_denial(session_id, &error).await?;
            return Err(error);
        }
        Ok(())
    }

    pub(super) async fn reject_waiting_on_denial(
        &self,
        session_id: AgentSessionId,
        error: &HarnessError,
    ) -> Result<()> {
        // A steering follow-up may fail while the previous turn still runs.
        // Only release a provisional busy mark, never that running turn.
        if self.busy.turn(session_id).is_none() {
            self.busy.clear(session_id);
        }
        let HarnessError::Admission(failure @ AiAdmissionError::Denied(_)) = error else {
            return Ok(());
        };
        let waiting = self.queues.snapshot(session_id);
        if waiting.is_empty() {
            return Ok(());
        }
        self.queues.drop_session(session_id);
        if let Err(error) = self.persist_or_rollback(session_id).await {
            // Keep even newly announced entries if rollback itself cannot read
            // the store. The next event must revalidate, not forget this work.
            self.queues.replace(session_id, waiting);
            return Err(error);
        }
        self.publish_queue(session_id).await;
        // Persist first: never report a terminal rejection while the durable
        // queue still says that the command will run after a restart.
        for entry in waiting {
            let conversation_store = self.conversation_turns.as_ref().filter(|_| {
                entry.announce.as_ref().is_some_and(|origin| {
                    origin.reply_placement == crate::model::ReplyPlacement::Timeline
                })
            });
            if let Some(store) = conversation_store {
                store
                    .finish(
                        entry.action_id,
                        crate::conversation_turns::ConversationTurnState::Failed,
                        ReplyOutcome::Failed,
                    )
                    .await?;
            }
            let resolved = self
                .resolve_announced_reply(
                    session_id,
                    entry.announced,
                    entry.announce.as_ref(),
                    entry.actor.as_ref(),
                    ReplyOutcome::Failed,
                    // A refused entry never opened a turn: there is nothing
                    // it said or did to show, only that it was refused.
                    agent_fold_core::model::TurnId(0),
                    Vec::new(),
                )
                .await;
            if resolved && let Some(store) = conversation_store {
                store
                    .finalize_reply(entry.action_id, &ReplyOutcome::Failed)
                    .await?;
            }
            self.publish_command_rejected(
                session_id,
                entry.action_id,
                entry.actor,
                entry.announced,
                (*failure).into(),
            )
            .await;
        }
        Ok(())
    }

    pub(super) async fn publish_command_rejected(
        &self,
        session_id: AgentSessionId,
        action_id: AgentActionId,
        actor: Option<MacroUserIdStr<'static>>,
        announcement_message_id: Option<macro_uuid::Uuid>,
        failure: CommandFailure,
    ) {
        self.publish_lifecycle(session_id, |identity| {
            AgentSessionLifecycleEvent::CommandRejected(CommandRejectedMetadata {
                identity,
                action_id,
                actor,
                announcement_message_id,
                failure,
            })
        })
        .await;
    }

    /// Whether `owner` may open a session of `bot` served by `kind`, checked
    /// on every open path (mention, task assignment, create menu, API,
    /// routine, warm row) before an egress token is minted, a row is written
    /// or a container is asked for. `kind` is the runtime the open path will
    /// spawn, never one re-derived from the bot id, so the check and the
    /// container cannot disagree. The sandboxed coder is Macro staff's only,
    /// as its queue and delivery gates are: refused before quota, so a refusal
    /// spends nothing.
    pub(super) async fn admit_open(
        &self,
        kind: AgentKind,
        bot: BotId,
        owner: &MacroUserIdStr<'static>,
    ) -> Result<()> {
        hold_coder_to_staff(kind, bot, Some(owner))?;
        if !macro_funded(kind) {
            return Ok(());
        }
        self.admit_agent_session(bot, owner).await
    }
}

/// The sandboxed coder runs a sandbox Macro provisions, on Macro credits, for
/// Macro staff only. Asked wherever one of its sandboxes is created or brought
/// back (open, resume, resize) before any container call, so a session opened
/// outside staff before this gate existed keeps its row but never runs again.
/// A session with no user owner is refused too.
pub(super) fn hold_coder_to_staff(
    kind: AgentKind,
    bot: BotId,
    owner: Option<&MacroUserIdStr<'_>>,
) -> Result<()> {
    if kind == AgentKind::SandboxedCoder && !owner.is_some_and(is_macro_staff) {
        tracing::warn!(
            bot_id = %bot,
            "refusing a sandboxed coder session to an owner outside Macro staff"
        );
        return Err(AgentSessionError::Forbidden.into());
    }
    Ok(())
}

/// Whether [`hold_coder_to_staff`] refuses an open session to its owner: a
/// sandboxed coder session owned outside staff, which never runs again.
pub(super) fn coder_refused(session: &AgentSession) -> Result<bool> {
    let kind = AgentKind::for_session(session.bot_id, &session.harness)?;
    Ok(hold_coder_to_staff(kind, session.bot_id, session.owner_id.as_user()).is_err())
}

/// Why a prompt to a sandboxed coder session owned outside staff is refused.
const CODER_STAFF_ONLY: &str =
    "This coding agent runs only for Macro staff, so this session cannot run again.";

/// Seeds [`refusal_message_id`], so a redelivered refusal finds its message.
const REFUSAL_MESSAGE_NAMESPACE: macro_uuid::Uuid =
    macro_uuid::Uuid::from_u128(0x6c0f_3a5e_9d21_4b7e_8f30_2a41_c7d5_e913);

/// The message that tells a conversation why one prompt was refused.
fn refusal_message_id(session_id: AgentSessionId, action_id: AgentActionId) -> macro_uuid::Uuid {
    macro_uuid::Uuid::new_v5(
        &REFUSAL_MESSAGE_NAMESPACE,
        format!("{session_id}:{action_id}").as_bytes(),
    )
}

/// What the person prompting is told. A resident stops when its owner loses
/// access, whoever prompts it; otherwise the person prompting needs access
/// themselves, to a resident's runtime as to a coding agent's.
fn runtime_refusal_reason(facts: &RuntimeAccessFacts) -> String {
    if (facts.resident && !facts.agent_owner_may_use) || facts.actor_may_use.is_none() {
        format!(
            "This agent has stopped: its owner no longer has access to {}.",
            facts.runtime_name
        )
    } else {
        person_refusal_reason(&facts.runtime_name)
    }
}

/// What a person without access to the agent's runtime is told.
fn person_refusal_reason(runtime: &str) -> String {
    format!("You don't have access to {runtime}, where this agent runs. Ask its owner for access.")
}

/// What a caller acting for nobody is told.
fn personless_refusal_reason(runtime: &str) -> String {
    format!(
        "This agent runs on {runtime}, so this needs to come from a person with access to it. \
         Send it as that person (a token that acts for them), or ask the owner of {runtime} for access."
    )
}

/// What a person is told when the session is attached to a runtime its agent
/// has left.
const MOVED_OFF_RUNTIME: &str = "This agent no longer runs on the machine this session is \
     attached to. Start a new session with it.";

fn macro_funded(kind: AgentKind) -> bool {
    match kind {
        AgentKind::InMemory | AgentKind::SandboxedCoder => true,
        // Independently billed tools/helpers have their own admission; runtime
        // execution itself uses the owner's subscription or external provider.
        AgentKind::Cursor | AgentKind::CodexCloud | AgentKind::External => false,
    }
}
