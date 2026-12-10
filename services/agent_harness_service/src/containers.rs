//! Routes container provisioning between the runtimes this deployment hosts.
//!
//! One deployment can manage two bots: a sandboxed bot, whose sessions come
//! from whichever provider [`HarnessContainers`] holds (Daytona, or local
//! Docker when a developer opts in), and the in-memory agent bot, whose
//! sessions run in-process. The session row's `bot_id` - written before any
//! container is asked for - decides which runtime a session's transport comes
//! from.

use std::sync::Arc;

use agent_egress_core::model::SessionToken;
use agent_harness_core::ports::ContainerManager;
use agent_harness_core::sandbox::SandboxResizeEffect;
use agent_harness_outbound::sidecar::SidecarSender;
use agent_runtime_protocol_core::connection::ServerChannel;
use agent_session_core::error::AgentSessionError;
use agent_session_core::service::AgentSessionService;
use {agent_harness_core::error::HarnessError, agent_harness_core::error::Result};
use {agent_harness_core::model::AgentKind, agent_harness_core::model::SpawnContainer};
use {
    agent_harness_outbound::containers::HarnessContainer,
    agent_harness_outbound::containers::HarnessContainers,
};
use {agent_inmem_core::engine::AgentIdentity, agent_inmem_core::engine::ReplyDelivery};
use {
    agent_inmem_outbound::manager::InMemAgentManager, agent_inmem_outbound::manager::SessionFacts,
};
use {
    agent_runtime_protocol_core::ports::Transport,
    agent_runtime_protocol_core::ports::TransportError,
    agent_runtime_protocol_core::ports::TransportSender,
};
use {
    agent_runtime_protocol_core::schema::v0::ToRuntimeMessage,
    agent_runtime_protocol_core::schema::v0::ToServerMessage,
};
use {
    agent_session_core::model::AgentSession, agent_session_core::model::AgentSessionId,
    agent_session_core::model::SandboxSize, agent_session_core::model::SessionManagement,
};

#[cfg(test)]
mod test;

/// A session transport from whichever runtime the session's bot uses.
pub enum RoutedTransport {
    /// A sandboxed session's sidecar-backed transport.
    Sandbox(HarnessContainer),
    /// An in-process session's channel.
    InMem(ServerChannel),
}

/// The sending half of a [`RoutedTransport`].
pub enum RoutedSender {
    /// Sends into the sandbox sidecar socket.
    Sandbox(SidecarSender),
    /// Sends into the in-process agent.
    InMem(tokio::sync::mpsc::UnboundedSender<ToRuntimeMessage>),
}

impl Transport<ToRuntimeMessage, ToServerMessage> for RoutedTransport {
    type Sender = RoutedSender;
    type Receiver = tokio::sync::mpsc::UnboundedReceiver<ToServerMessage>;

    fn split(self) -> (Self::Sender, Self::Receiver) {
        match self {
            Self::Sandbox(transport) => {
                let (sender, receiver) = transport.split();
                (RoutedSender::Sandbox(sender), receiver)
            }
            Self::InMem(channel) => {
                let (sender, receiver) = channel.split();
                (RoutedSender::InMem(sender), receiver)
            }
        }
    }
}

impl TransportSender<ToRuntimeMessage> for RoutedSender {
    async fn send(&self, message: ToRuntimeMessage) -> std::result::Result<(), TransportError> {
        match self {
            Self::Sandbox(sender) => sender.send(message).await,
            Self::InMem(sender) => TransportSender::send(sender, message).await,
        }
    }
}

/// The shared in-memory runtime used by every in-memory agent session.
pub struct InMemRuntime {
    /// In-memory session provisioner, shared with the runtime gauges.
    pub manager: Arc<InMemAgentManager>,
}

/// The deployment's [`ContainerManager`]: the sandbox provider for the
/// sandboxed bot, in-process for the in-memory bot when one is configured.
pub struct RoutedContainers<Sessions> {
    sandbox: HarnessContainers,
    inmem: Option<InMemRuntime>,
    sessions: Sessions,
}

/// How an in-process session's replies reach whoever reads them. Nobody
/// reads a background session whose opener gave it instructions of its own (a
/// routine draft); an accepted suggestion's run is a background session too,
/// opened without any, and people open it to read the result. A thread's
/// reply is one message, rewritten only as each passage finishes; an opening
/// line lands with what follows it.
fn reply_delivery(row: &AgentSession) -> ReplyDelivery {
    // A subagent run's reply is read once whole, by the agent that delegated
    // it: no opening line, and the full toolset rather than an unseen turn's.
    if row.is_subagent() {
        ReplyDelivery::Whole
    } else if row.is_background() && row.instructions.is_some() {
        ReplyDelivery::Unseen
    } else if row.thread_id.is_some() {
        ReplyDelivery::Whole
    } else {
        ReplyDelivery::Streamed
    }
}

#[derive(Debug)]
enum Route {
    Sandbox,
    /// Boxed: the facts dwarf the dataless `Sandbox` variant, and a route is
    /// resolved once per container operation, not on a hot path.
    InMem(Box<SessionFacts>),
}

impl<Sessions> RoutedContainers<Sessions>
where
    Sessions: AgentSessionService,
{
    /// Route by bot: `sessions` is where a session's bot is looked up.
    pub fn new(
        sandbox: HarnessContainers,
        inmem: Option<InMemRuntime>,
        sessions: Sessions,
    ) -> Self {
        Self {
            sandbox,
            inmem,
            sessions,
        }
    }

    /// Which runtime serves `session`. The row exists before any container
    /// operation - `open` creates it first - so the lookup is authoritative.
    ///
    /// Deliberately has no "when in doubt, use the sandbox" branch. The
    /// in-process bot must never be handed a sandbox: it has no repository to
    /// clone and no reason to cost a Daytona container, so a deployment that
    /// cannot serve it refuses the session instead of silently provisioning
    /// the wrong runtime for it.
    async fn route(&self, session: AgentSessionId) -> Result<Route> {
        let row = self
            .sessions
            .get_session(session)
            .await
            .map_err(HarnessError::Session)?;
        let in_memory = AgentKind::for_session(row.bot_id, &row.harness)? == AgentKind::InMemory;
        if self.inmem.is_some() && in_memory {
            let bot = self
                .sessions
                .session_bot(row.bot_id)
                .await
                .map_err(HarnessError::Session)?;
            let billing = self
                .sessions
                .session_billing(session)
                .await
                .map_err(HarnessError::Session)?;
            let delivery = reply_delivery(&row);
            let agent_permissions = agent_code_mode_core::permissions_apply(&row);
            return Ok(Route::InMem(Box::new(SessionFacts {
                id: session,
                owner: row.owner_id,
                billing,
                delivery,
                agent_permissions,
                model: row.model,
                identity: Some(AgentIdentity {
                    bot: row.bot_id,
                    handle: bot_id::mention_handle(row.bot_id, &bot.handle).to_owned(),
                    name: bot.name,
                }),
                instructions: row.instructions,
                parent_session_id: row.parent_session_id,
                acp_session_id: row.acp_session_id,
                initial_reasoning_effort: None,
            })));
        }
        if in_memory {
            return Err(HarnessError::Container(format!(
                "session {session} belongs to the in-process bot, which this deployment does not serve"
            )));
        }
        Ok(Route::Sandbox)
    }

    fn inmem(&self) -> &InMemRuntime {
        self.inmem
            .as_ref()
            .expect("an in-memory route exists only when the runtime is configured")
    }
}

impl<Sessions> ContainerManager for RoutedContainers<Sessions>
where
    Sessions: AgentSessionService,
{
    type Transport = RoutedTransport;

    async fn spawn(
        &self,
        command: SpawnContainer,
    ) -> Result<agent_session_core::connection::RuntimeAttachment<Self::Transport>> {
        match self.route(command.session_id).await? {
            Route::InMem(mut facts) => {
                facts.initial_reasoning_effort = command.reasoning_effort;
                Ok(agent_session_core::connection::RuntimeAttachment::solo(
                    RoutedTransport::InMem(
                        self.inmem()
                            .manager
                            .attach(*facts, Some(command.egress.session_token))
                            .await?,
                    ),
                ))
            }
            Route::Sandbox => self
                .sandbox
                .spawn(command)
                .await
                .map(|attachment| attachment.map_transport(RoutedTransport::Sandbox)),
        }
    }

    /// Delegated to the sandbox provider: the signature carries no session,
    /// so there is no bot to route on. An in-process session has no sandbox,
    /// so the worst this costs is a needless close-and-resume before a
    /// [`Self::resize`] that does nothing.
    fn resize_effect(&self, from: SandboxSize, to: SandboxSize) -> SandboxResizeEffect {
        self.sandbox.resize_effect(from, to)
    }

    /// A no-op for in-process sessions - there is no container whose compute
    /// could change - and the provider's business for everyone else.
    async fn resize(&self, session: AgentSessionId, size: SandboxSize) -> Result<()> {
        match self.route(session).await? {
            Route::InMem(_) => Ok(()),
            Route::Sandbox => self.sandbox.resize(session, size).await,
        }
    }

    /// An in-process session's raw token lives only in the process that was
    /// handed it, and the row keeps only its hash. Another replica may have
    /// resumed the session since, rotating the hash past any token this
    /// process still holds, so every resume rotates the credential. A session
    /// another live replica manages is refused before rotating: its claim
    /// would refuse this attach anyway, and the rotation would revoke the
    /// credential its live agent holds.
    async fn resume(
        &self,
        session: AgentSessionId,
    ) -> Result<agent_session_core::connection::RuntimeAttachment<Self::Transport>> {
        match self.route(session).await? {
            Route::InMem(facts) => {
                let management = self
                    .sessions
                    .management(session)
                    .await
                    .map_err(HarnessError::Session)?;
                if let SessionManagement::Peer(manager) = management {
                    tracing::info!(
                        %session,
                        peer = %manager.replica,
                        "not rotating the credential of a session another replica manages"
                    );
                    return Err(HarnessError::Session(AgentSessionError::ManagedElsewhere(
                        session,
                    )));
                }
                let token = SessionToken::mint();
                self.sessions
                    .set_egress_token_hash(session, &token.hash())
                    .await
                    .map_err(HarnessError::Session)?;
                Ok(agent_session_core::connection::RuntimeAttachment::solo(
                    RoutedTransport::InMem(
                        self.inmem()
                            .manager
                            .attach(*facts, Some(token.as_str().to_owned()))
                            .await?,
                    ),
                ))
            }
            Route::Sandbox => self
                .sandbox
                .resume(session)
                .await
                .map(|attachment| attachment.map_transport(RoutedTransport::Sandbox)),
        }
    }

    /// An in-process session has no container environment to read a token
    /// back from, so the manager remembers the one spawn or [`Self::resume`]
    /// handed it. Sandboxes delegate to their provider.
    async fn session_token(&self, session: AgentSessionId) -> Result<Option<String>> {
        match self.route(session).await? {
            Route::InMem(_) => Ok(self.inmem().manager.session_token(session)),
            Route::Sandbox => self.sandbox.session_token(session).await,
        }
    }

    async fn teardown(&self, session: AgentSessionId) -> Result<()> {
        match self.route(session).await? {
            Route::InMem(_) => {
                self.inmem().manager.teardown(session);
                Ok(())
            }
            Route::Sandbox => self.sandbox.teardown(session).await,
        }
    }

    /// Drops this process's in-process conversation, agent task and egress
    /// token for `session`, if it holds any. Map removals only, so no route
    /// lookup: a session of any other runtime has nothing here to drop.
    async fn release_idle(&self, session: AgentSessionId) -> Result<()> {
        if let Some(inmem) = &self.inmem {
            inmem.manager.teardown(session);
        }
        Ok(())
    }

    /// Asks the in-process manager, which compares the session's live state
    /// with what a cold attach would rebuild. The route is looked up only
    /// when this process holds the session's conversation. A session whose
    /// row is gone has no log to come back from, so dropping what is held
    /// for it loses nothing.
    async fn idle_release_is_lossless(&self, session: AgentSessionId) -> Result<bool> {
        let Some(inmem) = &self.inmem else {
            return Ok(true);
        };
        if !inmem.manager.holds(session) {
            return Ok(true);
        }
        match self.route(session).await {
            Ok(Route::InMem(facts)) => Ok(inmem.manager.rebuilds_identically(&facts).await?),
            Ok(Route::Sandbox) => Ok(true),
            Err(HarnessError::Session(AgentSessionError::NotFound(_))) => Ok(true),
            Err(error) => Err(error),
        }
    }
}
