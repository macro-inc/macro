//! Routing between coexisting container providers.
//!
//! The sandbox provider (Daytona today) and the Cursor provider are not a
//! deployment choice between which the composition root picks one — they run
//! side by side, and which one serves a session is a per-session fact: the
//! session's bot. This manager is that fact turned into dispatch, so the
//! domain keeps talking to a single [`ContainerManager`].
//!
//! `spawn` routes on the bot the command names. `resume` and `teardown` get
//! only a session id, so they read the session's bot from the repo — the same
//! key, recovered from the same durable row that spawn wrote it to. External
//! sessions have no provider here: preflight succeeds, teardown is a no-op,
//! and operations requiring a managed runtime refuse.

use agent_session_core::model::AgentSessionId;
use agent_session_core::ports::AgentSessionRepo;
use {
    agent_runtime_protocol_core::ports::Transport,
    agent_runtime_protocol_core::ports::TransportError,
    agent_runtime_protocol_core::ports::TransportReceiver,
    agent_runtime_protocol_core::ports::TransportSender,
};
use {
    agent_runtime_protocol_core::schema::v0::ToRuntimeMessage,
    agent_runtime_protocol_core::schema::v0::ToServerMessage,
};

use agent_harness_core::error::{HarnessError, Result};
use agent_harness_core::model::{AgentKind, SessionBlocker, SpawnContainer};
use agent_harness_core::ports::ContainerManager;
use agent_harness_core::sandbox::SandboxResizeEffect;
use agent_session_core::model::SandboxSize;
use macro_user_id::user_id::MacroUserIdStr;

#[cfg(test)]
mod test;

/// Dispatches each session to the provider its bot is served by.
#[derive(Clone)]
pub struct RoutedContainerManager<Sandbox, Cursor, Codex, Sessions> {
    sandbox: Sandbox,
    cursor: Cursor,
    codex: Codex,
    sessions: Sessions,
}

impl<Sandbox, Cursor, Codex, Sessions> RoutedContainerManager<Sandbox, Cursor, Codex, Sessions> {
    /// Wire the router over its providers.
    pub fn new(sandbox: Sandbox, cursor: Cursor, codex: Codex, sessions: Sessions) -> Self {
        Self {
            sandbox,
            cursor,
            codex,
            sessions,
        }
    }
}

impl<Sandbox, Cursor, Codex, Sessions> ContainerManager
    for RoutedContainerManager<Sandbox, Cursor, Codex, Sessions>
where
    Sandbox: ContainerManager,
    Cursor: ContainerManager,
    Codex: ContainerManager,
    Sessions: AgentSessionRepo + Clone,
{
    type Transport = RoutedTransport<Sandbox::Transport, Cursor::Transport, Codex::Transport>;

    async fn preflight(
        &self,
        kind: AgentKind,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Option<SessionBlocker>> {
        match kind {
            AgentKind::CodexCloud => self.codex.preflight(kind, owner).await,
            AgentKind::Cursor => self.cursor.preflight(kind, owner).await,
            AgentKind::SandboxedCoder | AgentKind::InMemory => {
                self.sandbox.preflight(kind, owner).await
            }
            // A paired runtime needs no managed provider or account setup.
            AgentKind::External => Ok(None),
        }
    }

    async fn spawn(
        &self,
        command: SpawnContainer,
    ) -> Result<agent_session_core::connection::RuntimeAttachment<Self::Transport>> {
        match command.kind {
            AgentKind::CodexCloud => Ok(self
                .codex
                .spawn(command)
                .await?
                .map_transport(RoutedTransport::Codex)),
            AgentKind::Cursor => Ok(self
                .cursor
                .spawn(command)
                .await?
                .map_transport(RoutedTransport::Cursor)),
            AgentKind::SandboxedCoder | AgentKind::InMemory => Ok(self
                .sandbox
                .spawn(command)
                .await?
                .map_transport(RoutedTransport::Sandbox)),
            AgentKind::External => Err(external_is_unroutable()),
        }
    }

    async fn resume(
        &self,
        session: AgentSessionId,
    ) -> Result<agent_session_core::connection::RuntimeAttachment<Self::Transport>> {
        let row = self.sessions.get(session).await?;
        match AgentKind::for_session(row.bot_id, &row.harness)? {
            AgentKind::CodexCloud => Ok(self
                .codex
                .resume(session)
                .await?
                .map_transport(RoutedTransport::Codex)),
            AgentKind::Cursor => Ok(self
                .cursor
                .resume(session)
                .await?
                .map_transport(RoutedTransport::Cursor)),
            AgentKind::SandboxedCoder | AgentKind::InMemory => Ok(self
                .sandbox
                .resume(session)
                .await?
                .map_transport(RoutedTransport::Sandbox)),
            AgentKind::External => Err(external_is_unroutable()),
        }
    }

    async fn session_token(&self, session: AgentSessionId) -> Result<Option<String>> {
        let row = self.sessions.get(session).await?;
        match AgentKind::for_session(row.bot_id, &row.harness)? {
            AgentKind::CodexCloud => self.codex.session_token(session).await,
            AgentKind::Cursor => self.cursor.session_token(session).await,
            AgentKind::SandboxedCoder | AgentKind::InMemory => {
                self.sandbox.session_token(session).await
            }
            AgentKind::External => Err(external_is_unroutable()),
        }
    }

    async fn teardown(&self, session: AgentSessionId) -> Result<()> {
        let row = self.sessions.get(session).await?;
        match AgentKind::for_session(row.bot_id, &row.harness)? {
            AgentKind::CodexCloud => self.codex.teardown(session).await,
            AgentKind::Cursor => self.cursor.teardown(session).await,
            AgentKind::SandboxedCoder | AgentKind::InMemory => self.sandbox.teardown(session).await,
            // Its operator hosts the runtime, so no provider holds anything to
            // release; refusing here would leave the session undeletable.
            AgentKind::External => Ok(()),
        }
    }

    /// Only the in-process runtime holds memory an idle session can give
    /// back, and it sits behind the sandbox slot; sending every session there
    /// saves a row read per release.
    async fn release_idle(&self, session: AgentSessionId) -> Result<()> {
        self.sandbox.release_idle(session).await
    }

    async fn idle_release_is_lossless(&self, session: AgentSessionId) -> Result<bool> {
        self.sandbox.idle_release_is_lossless(session).await
    }

    // Sized sandboxes are a sandboxed-coder concept: the effect table is the
    // sandbox manager's, and a resize routed to a Cursor session is refused
    // rather than pretended at — its compute is Cursor's, not ours.
    fn resize_effect(&self, from: SandboxSize, to: SandboxSize) -> SandboxResizeEffect {
        self.sandbox.resize_effect(from, to)
    }

    async fn resize(&self, session: AgentSessionId, size: SandboxSize) -> Result<()> {
        let row = self.sessions.get(session).await?;
        match AgentKind::for_session(row.bot_id, &row.harness)? {
            AgentKind::SandboxedCoder => self.sandbox.resize(session, size).await,
            AgentKind::CodexCloud => Err(HarnessError::Container(
                "a codex session has no sandbox to resize".to_owned(),
            )),
            AgentKind::Cursor => Err(HarnessError::Container(
                "a cursor session has no sandbox to resize".to_owned(),
            )),
            AgentKind::InMemory => Err(HarnessError::Container(
                "an in-memory session has no sandbox to resize".to_owned(),
            )),
            AgentKind::External => Err(external_is_unroutable()),
        }
    }
}

/// The trigger gate never routes external bots here — their operators host
/// their runtimes — so an external kind reaching a provider decision other
/// than teardown means a corrupt session row or a broken gate, and refusing
/// loudly beats picking a provider that cannot serve it.
fn external_is_unroutable() -> HarnessError {
    HarnessError::Container(
        "this session requires a provider outside the sandbox/Cursor router".to_owned(),
    )
}

/// A transport that is one provider's or the other's, decided per session.
pub enum RoutedTransport<Sandbox, Cursor, Codex> {
    /// A sandbox-provider transport.
    Sandbox(Sandbox),
    /// A Cursor-provider transport.
    Cursor(Cursor),
    /// A Codex cloud provider transport half.
    Codex(Codex),
}

/// The sending half of a [`RoutedTransport`].
pub enum RoutedSender<Sandbox, Cursor, Codex> {
    /// A sandbox-provider sender.
    Sandbox(Sandbox),
    /// A Cursor-provider sender.
    Cursor(Cursor),
    /// A Codex cloud provider transport half.
    Codex(Codex),
}

/// The receiving half of a [`RoutedTransport`].
pub enum RoutedReceiver<Sandbox, Cursor, Codex> {
    /// A sandbox-provider receiver.
    Sandbox(Sandbox),
    /// A Cursor-provider receiver.
    Cursor(Cursor),
    /// A Codex cloud provider transport half.
    Codex(Codex),
}

impl<Sandbox, Cursor, Codex> Transport<ToRuntimeMessage, ToServerMessage>
    for RoutedTransport<Sandbox, Cursor, Codex>
where
    Sandbox: Transport<ToRuntimeMessage, ToServerMessage>,
    Cursor: Transport<ToRuntimeMessage, ToServerMessage>,
    Codex: Transport<ToRuntimeMessage, ToServerMessage>,
{
    type Sender = RoutedSender<Sandbox::Sender, Cursor::Sender, Codex::Sender>;
    type Receiver = RoutedReceiver<Sandbox::Receiver, Cursor::Receiver, Codex::Receiver>;

    fn split(self) -> (Self::Sender, Self::Receiver) {
        match self {
            Self::Sandbox(transport) => {
                let (sender, receiver) = transport.split();
                (
                    RoutedSender::Sandbox(sender),
                    RoutedReceiver::Sandbox(receiver),
                )
            }
            Self::Codex(transport) => {
                let (sender, receiver) = transport.split();
                (RoutedSender::Codex(sender), RoutedReceiver::Codex(receiver))
            }
            Self::Cursor(transport) => {
                let (sender, receiver) = transport.split();
                (
                    RoutedSender::Cursor(sender),
                    RoutedReceiver::Cursor(receiver),
                )
            }
        }
    }
}

impl<Sandbox, Cursor, Codex> TransportSender<ToRuntimeMessage>
    for RoutedSender<Sandbox, Cursor, Codex>
where
    Sandbox: TransportSender<ToRuntimeMessage>,
    Cursor: TransportSender<ToRuntimeMessage>,
    Codex: TransportSender<ToRuntimeMessage>,
{
    async fn send(&self, message: ToRuntimeMessage) -> std::result::Result<(), TransportError> {
        match self {
            Self::Sandbox(sender) => sender.send(message).await,
            Self::Cursor(sender) => sender.send(message).await,
            Self::Codex(sender) => sender.send(message).await,
        }
    }
}

impl<Sandbox, Cursor, Codex> TransportReceiver<ToServerMessage>
    for RoutedReceiver<Sandbox, Cursor, Codex>
where
    Sandbox: TransportReceiver<ToServerMessage>,
    Cursor: TransportReceiver<ToServerMessage>,
    Codex: TransportReceiver<ToServerMessage>,
{
    async fn recv(&mut self) -> std::result::Result<Option<ToServerMessage>, TransportError> {
        match self {
            Self::Sandbox(receiver) => receiver.recv().await,
            Self::Cursor(receiver) => receiver.recv().await,
            Self::Codex(receiver) => receiver.recv().await,
        }
    }
}
