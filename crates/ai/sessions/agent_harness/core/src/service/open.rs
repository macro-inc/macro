//! Opening sessions: from a channel mention, from the create menu, and for an
//! external runtime that dials in. Each creates the row, provisions egress
//! where there is a sandbox to give it to, and attaches the runtime.

use crate::model::{ReplyPlacement, is_coding_agent, with_coding_preferences};
use crate::telemetry::{
    ErrorCategory, HarnessMetrics, HarnessVariant, RuntimeRpcOutcome, SessionBridgeKind,
    SessionEventKind, TransportKind,
};
use agent_session_core::model::session_owner_user;
use agent_session_core::repository_branch::RepositoryBranch;
use model_owner::Owner;

use super::*;

/// External sessions create the row and announce - the magic-chip message
/// the session's bot posts into the mention's thread, which is where the
/// app renders the session's replies. No sandbox (the runtime dials in) and
/// no first prompt (the runtime sends it through the control endpoint).
/// The announcement is best-effort: a session a runtime is about to serve
/// must not die because the courtesy post failed, most plainly when the bot
/// cannot post in the claimed channel.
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
> agent_session_core::ports::SessionOpener
    for AgentHarnessService<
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
    #[tracing::instrument(
        name = "agent.session.open_external",
        skip_all,
        fields(
            agent.session.id = tracing::field::Empty,
            agent.harness.variant = tracing::field::Empty,
            agent.session.bridge_kind = tracing::field::Empty,
            agent.runtime.transport = tracing::field::Empty,
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
        )
    )]
    async fn open_external_session(
        &self,
        request: agent_session_core::ports::OpenExternalAgentSession,
    ) -> agent_session_core::error::Result<AgentSession> {
        let span = tracing::Span::current();
        let defaults = self.inner.defaults.for_bot(request.bot_id);
        let initial_harness = request
            .profile
            .as_ref()
            .map_or(defaults.harness.as_str(), |profile| {
                profile.harness.as_str()
            });
        let kind =
            AgentKind::for_session(request.bot_id, initial_harness).unwrap_or(AgentKind::External);
        let harness_variant = HarnessVariant::from_agent_kind(kind, initial_harness);
        let bridge_kind = if kind != AgentKind::External {
            SessionBridgeKind::Managed
        } else if request.acp_session_id.is_some() {
            SessionBridgeKind::Adopted
        } else {
            SessionBridgeKind::Primary
        };
        // External sessions are not bound to a runtime connection at open time
        // unless adoption attaches them locally below; do not query Postgres
        // (`bound_harness`) solely for telemetry.
        let transport = match kind {
            AgentKind::InMemory => TransportKind::InProcess,
            AgentKind::SandboxedCoder | AgentKind::Cursor | AgentKind::CodexCloud => {
                TransportKind::Container
            }
            AgentKind::External => TransportKind::Unknown,
        };
        span.record("agent.harness.variant", harness_variant.as_str());
        span.record("agent.session.bridge_kind", bridge_kind.as_str());

        let result: agent_session_core::error::Result<AgentSession> = async {
        let owner_user = session_owner_user(&request.owner)?;
        let initial_name = request
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(agent_session_core::model::validate_agent_session_name)
            .transpose()?
            .map(str::to_owned);
        // The thread linkage is the caller's claim: it is honoured only when
        // the owner can write to that parent and the message sits in it.
        if let Some(thread) = &request.thread {
            self.inner
                .prompt_context
                .authorize_origin(
                    &owner_user,
                    &AnnounceOrigin {
                        reply_placement: Default::default(),
                        reuse_origin_message: thread.reuse_origin_message,
                        parent: thread.parent.clone(),
                        thread_id: thread.thread_id,
                        message_id: thread.message_id,
                    },
                )
                .await
                .map_err(|error| {
                    tracing::warn!(
                        error = ?error,
                        bot_id = %request.bot_id,
                        owner.kind = ?request.owner.owner_type(),
                        "rejecting an external session whose claimed thread its owner may not post in"
                    );
                    AgentSessionError::Forbidden
                })?;
        }
        let (model, harness, profile_instructions, mcp_servers) = match request.profile {
            Some(profile) => (
                profile.model,
                profile.harness,
                Some(profile.instructions).filter(|value| !value.trim().is_empty()),
                profile.mcp_servers,
            ),
            None => (
                defaults.model.clone(),
                defaults.harness.clone(),
                None,
                AgentMcpServers::OwnerConnections,
            ),
        };
        let instructions = self
            .inner
            .with_owner_coding_preferences(
                &owner_user,
                request.bot_id,
                AgentKind::for_session(request.bot_id, &harness).map_err(anyhow::Error::from)?,
                request.instructions.or(profile_instructions),
            )
            .await?;
        let created = self
            .inner
            .sessions
            .create_session(CreateAgentSessionParams {
                billing: Default::default(),
                purpose: agent_session_core::model::SessionPurpose::Standalone,
                repo_branch: None,
                id: request.id.unwrap_or_else(AgentSessionId::new),
                owner_id: request.owner,
                bot_id: request.bot_id,
                thread_id: request.thread.as_ref().map(|thread| thread.thread_id),
                originating_message_id: request.thread.as_ref().map(|thread| thread.message_id),
                model,
                harness,
                repo_url: request.repo_url,
                workspace: request.workspace,
                sandbox_size: SandboxSize::Default,
                instructions,
                mcp_servers,
                // Mint the session MCP credential when an authenticated
                // runtime binds, and rotate it on each subsequent binding.
                egress_token_hash: None,
                origin: request.origin,
                // The thread linkage is the caller's claim, not an observed
                // mention; it must not grant the channel anything.
            })
            .await;
        let (mut session, existing) = match created {
            Ok(session) => (session, false),
            Err(AgentSessionError::SessionIdTaken(id))
                if self.inner.external_replies.is_some() && request.thread.is_some() =>
            {
                let session = self.inner.sessions.get_session(id).await?;
                if session.bot_id != request.bot_id
                    || session.thread_id != request.thread.as_ref().map(|thread| thread.thread_id)
                    || session.owner_user()? != &owner_user
                {
                    return Err(AgentSessionError::SessionIdTaken(id));
                }
                (session, true)
            }
            Err(AgentSessionError::ThreadSessionExists)
                if self.inner.external_replies.is_some() =>
            {
                let thread = request
                    .thread
                    .as_ref()
                    .ok_or(AgentSessionError::ThreadSessionExists)?;
                match self
                    .inner
                    .sessions
                    .find_for_thread(Some(thread.thread_id), Some(request.bot_id))
                    .await?
                {
                    agent_session_core::model::ThreadSession::CreatedFromThread(session) => {
                        (session, true)
                    }
                    agent_session_core::model::ThreadSession::None => {
                        return Err(AgentSessionError::ThreadSessionExists);
                    }
                }
            }
            Err(error) => return Err(error),
        };
        if !existing {
            if let Some(acp_session_id) = request.acp_session_id.as_ref() {
                if let Err(error) = self
                    .inner
                    .sessions
                    .set_acp_session_id(session.id, acp_session_id.clone())
                    .await
                {
                    let _ = self.inner.sessions.delete_session(session.id).await;
                    return Err(error);
                }
                session.acp_session_id = Some(acp_session_id.clone());
            }
            if let Some(name) = initial_name.as_deref() {
                if let Err(error) = self.inner.sessions.set_initial_name(session.id, name).await {
                    let _ = self.inner.sessions.delete_session(session.id).await;
                    return Err(error);
                }
                session.name = name.to_owned();
            }
            if request.acp_session_id.is_some() {
                if let Err(error) = self
                    .execute(session.id, HarnessCommand::AttachAdopted)
                    .await
                {
                    let _ = self.inner.sessions.close_session(session.id).await;
                    let _ = self.inner.sessions.delete_session(session.id).await;
                    return Err(match error {
                        HarnessError::Disconnected(_)
                        | HarnessError::Session(AgentSessionError::Disconnected(_)) => {
                            AgentSessionError::RuntimeUnavailable(
                                "the agent's runtime is not connected",
                            )
                        }
                        other => into_session_error(other),
                    });
                }
                session = self.inner.sessions.get_session(session.id).await?;
            }
            self.inner.publish_opened(&session).await;
        }

        if let Some(thread) = request.thread {
            let persona = self
                .inner
                .reply_persona(&session)
                .await
                .map_err(into_session_error)?;
            if !persona.is_coding
                && !thread.reuse_origin_message
                && self.inner.external_replies.is_some()
            {
                self.inner
                    .announce_external_reply(
                        session.id,
                        AnnounceOrigin {
                            reply_placement: Default::default(),
                            reuse_origin_message: false,
                            parent: thread.parent,
                            thread_id: thread.thread_id,
                            message_id: thread.message_id,
                        },
                        owner_user,
                    )
                    .await
                    .map_err(into_session_error)?;
                return if existing {
                    Err(AgentSessionError::ThreadSessionExists)
                } else {
                    Ok(session)
                };
            }
            if existing {
                return Err(AgentSessionError::ThreadSessionExists);
            }
            let announce = async {
                let announcement = SessionAnnouncement {
                    reply_message_id: None,
                    reply_placement: Default::default(),
                    reuse_origin_message: thread.reuse_origin_message,
                    session_id: session.id,
                    bot_id: request.bot_id,
                    is_coding: persona.is_coding,
                    origin_parent: thread.parent,
                    origin_thread_id: thread.thread_id,
                    origin_message_id: thread.message_id,
                    prompted_message_id: MessageId::first(AuthorKind::User),
                    prompted_content: thread.content,
                    triggered_by: owner_user,
                };
                self.inner.announcer.announce(announcement).await.map(drop)
            };
            if let Err(error) = announce.await {
                tracing::warn!(
                    error = ?error,
                    session = %session.id,
                    "external session announcement failed; the session runs unannounced"
                );
            }
        }

        if existing {
            return Err(AgentSessionError::ThreadSessionExists);
        }
        Ok(session)
        }
        .await;
        match &result {
            Ok(session) => {
                let final_transport = self.inner.live_session_transport(kind, session.id);
                span.record("agent.session.id", tracing::field::display(session.id));
                span.record("agent.runtime.transport", final_transport.as_str());
                span.record("agent.runtime.rpc_outcome", RuntimeRpcOutcome::Ok.as_str());
                span.record("agent.runtime.error_category", ErrorCategory::None.as_str());
                HarnessMetrics::global().record_session_event(
                    SessionEventKind::Opened,
                    harness_variant,
                    final_transport,
                    bridge_kind,
                    RuntimeRpcOutcome::Ok,
                    ErrorCategory::None,
                );
            }
            Err(error) => {
                let category = ErrorCategory::from_agent_session_error(error);
                let outcome = RuntimeRpcOutcome::from_error_category(category);
                span.record("agent.runtime.transport", transport.as_str());
                span.record("agent.runtime.rpc_outcome", outcome.as_str());
                span.record("agent.runtime.error_category", category.as_str());
                HarnessMetrics::global().record_session_event(
                    SessionEventKind::Opened,
                    harness_variant,
                    transport,
                    bridge_kind,
                    outcome,
                    category,
                );
            }
        }
        result
    }

    /// Provision the selected managed persona's runtime, open a session on it,
    /// and deliver the first prompt if one came with the request. An omitted
    /// profile uses the deployment's default coding persona.
    ///
    /// Nothing is announced: a managed session opened this way has no
    /// originating mention and no thread to answer back into. The runtime is
    /// spawned before the session is attached because there is nothing to
    /// attach to until it exists.
    async fn open_managed_session(
        &self,
        request: agent_session_core::ports::OpenManagedSession,
    ) -> agent_session_core::error::Result<AgentSession> {
        self.open_managed_session_inner(request, false).await
    }

    async fn warm_session(
        &self,
        owner: Owner,
        id: AgentSessionId,
    ) -> agent_session_core::error::Result<Option<AgentSession>> {
        self.prepare_warm(owner, id).await
    }

    async fn find_thread_session(
        &self,
        thread_id: macro_uuid::Uuid,
        bot_id: BotId,
    ) -> agent_session_core::error::Result<Option<AgentSessionId>> {
        match self
            .inner
            .sessions
            .find_for_thread(Some(thread_id), Some(bot_id))
            .await?
        {
            agent_session_core::model::ThreadSession::CreatedFromThread(session) => {
                Ok(Some(session.id))
            }
            agent_session_core::model::ThreadSession::None => Ok(None),
        }
    }
}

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
    /// A new session's instructions, ending with the workflows its owner's
    /// coding preferences add when the session is a coding agent's.
    ///
    /// Warm sessions are only ever the in-memory chat agent's, which never
    /// gets the workflows, so the warm claim's instructions match still holds.
    pub(super) async fn with_owner_coding_preferences(
        &self,
        owner: &MacroUserIdStr<'static>,
        bot_id: BotId,
        kind: AgentKind,
        instructions: Option<String>,
    ) -> agent_session_core::error::Result<Option<String>> {
        let choice = self
            .coding_agents
            .coding_agent_choice(bot_id)
            .await
            .map_err(AgentSessionError::Unknown)?;
        if !is_coding_agent(choice, kind) {
            return Ok(instructions);
        }
        let preferences = self.sessions.user_coding_preferences(owner).await?;
        Ok(with_coding_preferences(instructions, preferences))
    }

    #[tracing::instrument(err, skip(self, command), fields(
        %session_id,
        bot_id = %command.bot_id,
        message_id = tracing::field::Empty,
        parent = tracing::field::Empty,
        thread_id = tracing::field::Empty,
        agent.trigger.kind = command.origin.kind(),
        agent.session.id = tracing::field::Empty,
    ))]
    pub(super) async fn open(
        &self,
        session_id: AgentSessionId,
        command: OpenSession,
    ) -> Result<()> {
        let OpenSession {
            bot_id,
            runtime,
            origin,
        } = command;
        let actor = origin.actor().clone();
        let announcement = origin.announcement();
        let span = tracing::Span::current();
        span.record("agent.session.id", tracing::field::display(session_id));
        span.record(
            "message_id",
            tracing::field::display(announcement.message_id),
        );
        span.record("parent", tracing::field::debug(&announcement.parent));
        span.record("thread_id", tracing::field::display(announcement.thread_id));
        // Recheck access after the triggering event: a user removed from the
        // parent since mentioning or assigning the agent opens nothing.
        self.prompt_context
            .authorize_origin(&actor, &announcement)
            .await?;

        let runtime = if announcement.reply_placement == crate::model::ReplyPlacement::Timeline
            && let Some(store) = &self.conversation_turns
        {
            if let Some(settings) = store.settings(session_id).await? {
                settings.runtime
            } else {
                let permissions = self
                    .permission_policies
                    .permission_policy(bot_id)
                    .await
                    .map_err(AgentSessionError::from)?;
                store
                    .pin_settings(
                        session_id,
                        crate::conversation_turns::ConversationSettings {
                            runtime,
                            permissions,
                        },
                    )
                    .await?
                    .runtime
            }
        } else {
            runtime
        };

        // Gate on the runtime this open spawns below, not on the bot id: a
        // deployment's configured coder bot is a sandboxed coder whatever its
        // id, and must not open one without the staff and quota checks.
        self.admit_open(runtime.kind, bot_id, &actor).await?;

        // Asked before anything exists for the session: a row whose spawn is
        // bound to fail would be marked disconnected and leave the thread
        // with a chip that never answers. Declining is the bot's reply
        // instead - what the mentioner has to connect, where to do it.
        if let Some(blocker) = self.containers.preflight(runtime.kind, &actor).await? {
            tracing::info!(
                bot_id = %bot_id,
                ?blocker,
                "declining a session its owner is not set up for"
            );
            if announcement.reply_placement == crate::model::ReplyPlacement::Timeline
                && let Some(store) = &self.conversation_turns
                && let Some(record) = store.get(announcement.message_id, bot_id).await?
            {
                let flight = InFlightTurn {
                    action_id: record.action_id,
                    turn: agent_fold_core::model::TurnId(0),
                    actor: Some(actor.clone()),
                    announce: None,
                    announcement_message_id: None,
                    dispatched_at: chrono::Utc::now(),
                    bot_id: Some(bot_id),
                    speaks_as_chip: false,
                    presented: Vec::new(),
                    held_tool_calls: Vec::new(),
                };
                if !store.claim(record.action_id, &flight).await? {
                    return Ok(());
                }
                store
                    .finish(
                        record.action_id,
                        crate::conversation_turns::ConversationTurnState::Failed,
                        ReplyOutcome::Failed,
                    )
                    .await?;
                store
                    .finalize_reply(record.action_id, &ReplyOutcome::Failed)
                    .await?;
            }
            self.announcer
                .decline(DeclinedMention {
                    bot_id,
                    origin: announcement,
                    triggered_by: actor,
                    blocker,
                })
                .await?;
            return Ok(());
        }

        let defaults = self.defaults.for_bot(bot_id);
        let sandbox_size = self.sessions.user_sandbox_size(&actor).await?;
        // Assignments retain the original task and update policy alongside the
        // profile instructions, including across later turns and reattachments.
        let instructions = self
            .with_owner_coding_preferences(
                &actor,
                bot_id,
                runtime.kind,
                origin.session_instructions(&runtime.instructions),
            )
            .await?;

        // Provisioned before the session exists, because the row is what makes
        // the token mean anything: it carries the hash the proxy recognises.
        // Minted here, where the session's owner is in hand, and only here -
        // the token is scoped to this session and spends this person's
        // credentials, so there is nowhere else it could correctly come from.
        let egress = self
            .egress
            .provision(session_id, &actor, &runtime.mcp_servers)
            .await?;

        let session = self
            .sessions
            .create_session(CreateAgentSessionParams {
                billing: Default::default(),
                purpose: if announcement.reply_placement == ReplyPlacement::Timeline {
                    agent_session_core::model::SessionPurpose::AgentDm
                } else {
                    agent_session_core::model::SessionPurpose::Standalone
                },
                repo_branch: None,
                id: session_id,
                owner_id: Owner::User(actor.clone()),
                bot_id,
                thread_id: announcement
                    .reply_placement
                    .thread_id(announcement.thread_id),
                originating_message_id: Some(announcement.message_id),
                model: runtime.model.clone(),
                harness: runtime
                    .kind
                    .harness_slug()
                    .unwrap_or(&runtime.harness)
                    .to_owned(),
                repo_url: defaults
                    .repo_url
                    .as_ref()
                    .map(|repo| repo.as_str().to_owned()),
                // Managed sandboxes run in the path baked into their image.
                workspace: agent_session_core::MANAGED_CONTAINER_WORKSPACE.to_owned(),
                sandbox_size,
                instructions,
                // Snapshotted so the proxy enforces exactly what this attach
                // advertised, for as long as the session lives.
                mcp_servers: runtime.mcp_servers.clone(),
                egress_token_hash: Some(egress.session_token_hash),
                origin: origin.trigger_origin().clone(),
                // This open came from an observed trigger event.
            })
            .await?;
        self.publish_opened(&session).await;

        // External runtimes bind on first delivery. Their operator owns the
        // process; opening a conversation must never provision a managed sandbox for it.
        if runtime.kind.is_managed() {
            let mcp_servers = if runtime.kind.takes_egress_mcp_servers() {
                egress.sandbox.acp_servers()
            } else {
                Vec::new()
            };
            let container = match self
                .containers
                .spawn(SpawnContainer {
                    session_id,
                    kind: runtime.kind,
                    size: sandbox_size,
                    egress: egress.sandbox,
                    reasoning_effort: None,
                })
                .await
            {
                Ok(container) => container,
                Err(error) => {
                    let _ = self
                        .sessions
                        .mark_disconnected(session_id)
                        .await
                        .inspect_err(|status_error| {
                            tracing::error!(
                                error = ?status_error,
                                %session_id,
                                "failed to mark an unprovisioned session disconnected"
                            );
                        });
                    return Err(error);
                }
            };
            let permission_policy = self
                .permission_policy_for_session(session_id, bot_id)
                .await?;
            self.sessions
                .attach_session(
                    session_id,
                    container
                        .mcp_servers(mcp_servers)
                        .permission_policy(permission_policy),
                )
                .await?;
        }
        // The first prompt goes through the same door as every later one:
        // queued raw, then dispatched - which is where it is composed with
        // channel context and announced as the chip the replies render into.
        // One door is what holds the one-turn-in-flight invariant from the
        // session's very first action.
        let conversation_action =
            if announcement.reply_placement == crate::model::ReplyPlacement::Timeline {
                match &self.conversation_turns {
                    Some(store) => store
                        .get(announcement.message_id, bot_id)
                        .await?
                        .map(|turn| turn.action_id),
                    None => None,
                }
            } else {
                None
            };
        self.enqueue_then_dispatch(
            session_id,
            DeliverAction {
                id: if announcement.reply_placement == crate::model::ReplyPlacement::Timeline {
                    conversation_action
                        .unwrap_or_else(|| AgentActionId::from_uuid(announcement.message_id))
                } else {
                    AgentActionId::mint()
                },
                context: origin.context().cloned(),
                action: origin.into_action(),
                actor: Some(actor),
                announce: Some(announcement),
                client: None,
                prompter: agent_session_core::model::PrompterKind::User,
            },
        )
        .await?;
        Ok(())
    }
}

/// The branch a session starts on when its caller selected a repository but
/// no branch: the repository's own default branch, or `main` for an empty
/// repository. GitHub reports the default branch's name as git holds it, so
/// one that fails to parse belongs to a repository nothing could check out
/// anyway - `main` is as good a guess as any there.
pub(super) fn starting_branch(default_branch: Option<&str>) -> RepositoryBranch {
    default_branch
        .and_then(|branch| RepositoryBranch::parse(branch.to_owned()).ok())
        .unwrap_or_else(|| {
            RepositoryBranch::parse("main".to_owned()).expect("main is a valid branch")
        })
}
