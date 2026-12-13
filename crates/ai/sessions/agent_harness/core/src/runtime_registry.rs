//! The live runtime connections, one per harness that has dialed in.
//!
//! Held apart from the session model because a connection is liveness: it
//! exists while a socket does, so it is never persisted and never survives a
//! restart. What is durable is each session's `acp_session_id`, which is how a
//! session re-establishes itself on whatever process dials in next.
//!
//! One entry per harness. A harness's runtime dials once and carries every
//! session of every agent bound to it, so this is what makes many ACP sessions
//! - across many bots - share one harness process.

use std::sync::Arc;
use std::time::Duration;

use agent_client_protocol::RawJsonRpcMessage;
use agent_client_protocol::schema::v1::{InitializeResponse, Response as AcpResponse, SessionId};
use agent_fold_core::model::Harness as FoldHarness;

use agent_runtime_protocol_core::credential::PresentedCredential;
use agent_runtime_protocol_core::ports::{Transport, TransportSender};
use agent_runtime_protocol_core::schema::v0::{AcpMessage, ToRuntimeMessage, ToServerMessage};
use agent_session_core::connection::{
    ListedSession, RuntimeAttachment, RuntimeConnection, SessionChannel,
};
use agent_session_core::model::AgentSessionId;
use agent_session_core::session::HandshakeStatus;
use bot_id::BotId;
use dashmap::DashMap;
use harness_id::HarnessId;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tracing::Instrument as _;

use crate::ports::{
    ConnectionRecorded, HarnessBindings, HarnessPresence, RuntimeAccepts, RuntimeConnectionId,
    RuntimeConnections,
};
use crate::telemetry::{
    ClientVersion, DisconnectReason, ErrorCategory, HarnessMetrics, HarnessVariant,
    RuntimeDialMetadata, RuntimeRpcOperation, RuntimeRpcOutcome, TransportKind, duration_ms_i64,
};

#[cfg(test)]
mod test;

/// How long a dialed-in runtime has to list the sessions it still serves.
const LIVE_SESSIONS_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a session's bind waits for its runtime to present the credential
/// its running agent holds, before provisioning a new one. The runtime asks
/// herdr about one agent; a bind holds the prompt that triggered it.
const SESSION_CREDENTIAL_TIMEOUT: Duration = Duration::from_secs(5);

/// ACP sessions a runtime that just dialed in for `harness` still serves.
#[derive(Debug, Clone)]
pub struct LiveRuntimeSessions {
    /// The harness the runtime dialed in for.
    pub harness: HarnessId,
    /// Its agents' live ACP sessions, with when each last saw activity.
    pub acp_sessions: Vec<ListedSession>,
    /// The span that asked, for reattaching to follow from.
    pub span: tracing::Span,
}

/// A connection and the identity its presence reports carry.
struct ListedConnection<Sender> {
    /// Always `connection.id()`.
    id: RuntimeConnectionId,
    connection: Arc<RuntimeConnection<Sender>>,
    metadata: RuntimeDialMetadata,
    connected_at: Instant,
}

// Manual Clone impl: the sender itself is behind the Arc.
impl<Sender> Clone for ListedConnection<Sender> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            connection: Arc::clone(&self.connection),
            metadata: self.metadata.clone(),
            connected_at: self.connected_at,
        }
    }
}

/// Every harness's live runtime connection.
pub struct RuntimeRegistry<Sender> {
    connections: DashMap<HarnessId, ListedConnection<Sender>>,
    /// O(1) index from live `RuntimeConnectionId` to the harness it serves
    /// and its `TransportKind`, so session hot paths resolve either without
    /// querying Postgres.
    connection_transports: DashMap<RuntimeConnectionId, (HarnessId, TransportKind)>,
    presence: Option<Arc<dyn HarnessPresence>>,
    live_sessions: Option<mpsc::UnboundedSender<LiveRuntimeSessions>>,
}

impl<Sender> Default for RuntimeRegistry<Sender> {
    fn default() -> Self {
        Self {
            connections: DashMap::new(),
            connection_transports: DashMap::new(),
            presence: None,
            live_sessions: None,
        }
    }
}

impl<Sender> RuntimeRegistry<Sender>
where
    Sender: TransportSender<ToRuntimeMessage>,
{
    /// An empty registry.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// An empty registry that reports attach/detach to `presence` and the
    /// sessions each dialed-in runtime still serves to `live_sessions`.
    #[must_use]
    pub fn with_presence(
        presence: Arc<dyn HarnessPresence>,
        live_sessions: mpsc::UnboundedSender<LiveRuntimeSessions>,
    ) -> Arc<Self> {
        Arc::new(Self {
            connections: DashMap::new(),
            connection_transports: DashMap::new(),
            presence: Some(presence),
            live_sessions: Some(live_sessions),
        })
    }

    /// An empty registry that reports the sessions each dialed-in runtime
    /// still serves to `live_sessions`.
    #[must_use]
    pub fn reporting_live_sessions(
        live_sessions: mpsc::UnboundedSender<LiveRuntimeSessions>,
    ) -> Arc<Self> {
        Arc::new(Self {
            live_sessions: Some(live_sessions),
            ..Self::default()
        })
    }

    /// Whether a harness currently has a runtime connected.
    #[must_use]
    pub fn is_connected(&self, harness: HarnessId) -> bool {
        self.connections.contains_key(&harness)
    }

    /// The dial a harness's runtime is connected on here, if any.
    #[must_use]
    pub fn connection_of(&self, harness: HarnessId) -> Option<RuntimeConnectionId> {
        self.connections.get(&harness).map(|listed| listed.id)
    }

    /// The transport carrying `harness`'s live runtime connection, if any.
    #[must_use]
    pub fn transport_of(&self, harness: HarnessId) -> Option<TransportKind> {
        self.connections
            .get(&harness)
            .map(|listed| listed.metadata.transport)
    }

    /// The transport carrying a specific live `connection`, in O(1) memory.
    #[must_use]
    pub fn transport_of_connection(
        &self,
        connection: RuntimeConnectionId,
    ) -> Option<TransportKind> {
        self.connection_transports
            .get(&connection)
            .map(|entry| entry.value().1)
    }

    /// The harness a specific live `connection` serves, in O(1) memory. A
    /// redial's displaced connection keeps its harness until it closes.
    #[must_use]
    pub fn harness_of_connection(&self, connection: RuntimeConnectionId) -> Option<HarnessId> {
        self.connection_transports
            .get(&connection)
            .map(|entry| entry.value().0)
    }

    /// The dial metadata recorded for `harness`'s live runtime connection, if any.
    #[must_use]
    pub fn metadata_of(&self, harness: HarnessId) -> Option<RuntimeDialMetadata> {
        self.connections
            .get(&harness)
            .map(|listed| listed.metadata.clone())
    }

    /// Ask a harness's live runtime to probe a fresh ACP process.
    ///
    /// Returns `None` when no live connection exists. The caller owns the
    /// request deadline because timeout is use-case policy.
    pub async fn probe_models(
        &self,
        harness: HarnessId,
    ) -> Option<
        Result<
            Vec<agent_client_protocol::schema::v1::SessionConfigOption>,
            agent_session_core::connection::ModelProbeError,
        >,
    > {
        let (connection, transport) = self
            .connections
            .get(&harness)
            .map(|entry| (Arc::clone(&entry.connection), entry.metadata.transport))?;
        let span = tracing::info_span!(
            "agent.runtime.probe_models",
            %harness,
            agent.runtime.transport = transport.as_str(),
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
        );
        let started = Instant::now();
        let result = connection.probe_models().instrument(span.clone()).await;
        let elapsed = started.elapsed();
        let (outcome, error_category) = match &result {
            Ok(_) => (RuntimeRpcOutcome::Ok, ErrorCategory::None),
            Err(error) => {
                let category = ErrorCategory::from_model_probe_error(error);
                (RuntimeRpcOutcome::from_error_category(category), category)
            }
        };
        span.record("agent.runtime.rpc_outcome", outcome.as_str());
        span.record("agent.runtime.error_category", error_category.as_str());
        span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
        HarnessMetrics::global().record_runtime_rpc(
            RuntimeRpcOperation::ProbeModels,
            transport,
            outcome,
            error_category,
            elapsed,
        );
        Some(result)
    }

    /// Ask a harness's live runtime to probe a fresh ACP process under a single
    /// bounded deadline, emitting one `agent.runtime.probe_models` span and one
    /// metric sample only when this replica holds `harness`.
    ///
    /// Returns `None` when this replica holds no live connection for `harness`.
    pub async fn probe_models_with_timeout(
        &self,
        harness: HarnessId,
        timeout: Duration,
    ) -> Option<
        Result<
            Result<
                Vec<agent_client_protocol::schema::v1::SessionConfigOption>,
                agent_session_core::connection::ModelProbeError,
            >,
            tokio::time::error::Elapsed,
        >,
    > {
        let (connection, transport) = self
            .connections
            .get(&harness)
            .map(|entry| (Arc::clone(&entry.connection), entry.metadata.transport))?;
        let span = tracing::info_span!(
            "agent.runtime.probe_models",
            %harness,
            agent.runtime.transport = transport.as_str(),
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
        );
        let started = Instant::now();
        let result = tokio::time::timeout(timeout, connection.probe_models())
            .instrument(span.clone())
            .await;
        let elapsed = started.elapsed();
        let (outcome, error_category) = match &result {
            Ok(Ok(_)) => (RuntimeRpcOutcome::Ok, ErrorCategory::None),
            Ok(Err(error)) => {
                let category = ErrorCategory::from_model_probe_error(error);
                (RuntimeRpcOutcome::from_error_category(category), category)
            }
            Err(_) => (RuntimeRpcOutcome::Timeout, ErrorCategory::Timeout),
        };
        span.record("agent.runtime.rpc_outcome", outcome.as_str());
        span.record("agent.runtime.error_category", error_category.as_str());
        span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
        HarnessMetrics::global().record_runtime_rpc(
            RuntimeRpcOperation::ProbeModels,
            transport,
            outcome,
            error_category,
            elapsed,
        );
        Some(result)
    }
}

impl<Sender> RuntimeRegistry<Sender>
where
    Sender: TransportSender<ToRuntimeMessage>,
{
    /// Take over as `harness`'s connection, displacing whatever it had.
    ///
    /// Last dial wins: a runtime that redials has necessarily lost its old
    /// socket. Sessions whose agents outlived it are reported to
    /// `live_sessions` to be loaded again; the rest rebind as they are next
    /// used.
    pub fn attach<Carrier>(self: &Arc<Self>, harness: HarnessId, carrier: Carrier)
    where
        Carrier: Transport<ToRuntimeMessage, ToServerMessage, Sender = Sender>,
    {
        self.attach_accepting(harness, carrier, RuntimeAccepts::default());
    }

    /// [`Self::attach`] a runtime that accepts the optional messages in
    /// `accepts`.
    pub fn attach_accepting<Carrier>(
        self: &Arc<Self>,
        harness: HarnessId,
        carrier: Carrier,
        accepts: RuntimeAccepts,
    ) where
        Carrier: Transport<ToRuntimeMessage, ToServerMessage, Sender = Sender>,
    {
        self.attach_with_metadata(
            harness,
            carrier,
            RuntimeDialMetadata {
                transport: TransportKind::Ws,
                client_version: ClientVersion::unknown(),
                accepts,
            },
        );
    }

    /// [`Self::attach`] a runtime along with its dial-time transport and
    /// sanitized client version metadata.
    pub fn attach_with_metadata<Carrier>(
        self: &Arc<Self>,
        harness: HarnessId,
        carrier: Carrier,
        metadata: RuntimeDialMetadata,
    ) where
        Carrier: Transport<ToRuntimeMessage, ToServerMessage, Sender = Sender>,
    {
        let connection = RuntimeConnection::connect(carrier);
        let transport = metadata.transport;
        let listed = ListedConnection {
            id: connection.id(),
            connection,
            metadata,
            connected_at: Instant::now(),
        };

        // Listed before it is watched: a socket that dies immediately would
        // otherwise have its eviction run before the entry it is meant to
        // remove exists, leaving the dead connection listed for good.
        self.connection_transports
            .insert(listed.id, (harness, transport));
        if let Some(displaced) = self.connections.insert(harness, listed.clone()) {
            displaced.connection.evict();
            tracing::info!(
                %harness,
                connection = %listed.id,
                displaced_connection = %displaced.id,
                transport = %listed.metadata.transport,
                client_version = %listed.metadata.client_version,
                disconnect_reason = %DisconnectReason::Displaced,
                "a redialed runtime replaced this harness's connection"
            );
        }
        let connected_write = self.presence.as_ref().map(|presence| {
            tokio::spawn(record_connected(
                Arc::clone(presence),
                harness,
                listed.clone(),
            ))
        });
        if let Some(live_sessions) = &self.live_sessions {
            tokio::spawn(report_live_sessions(
                harness,
                transport,
                Arc::clone(&listed.connection),
                live_sessions.clone(),
            ));
        }
        self.watch_for_close(harness, listed, connected_write);
    }

    /// Tell presence which connections this process still holds.
    ///
    /// A connection can close between the snapshot and the renewal's write,
    /// which then restores the row its close deleted. A close leaves the
    /// registry before it deletes its row, so a restored connection the
    /// registry no longer holds closed in between, and is closed again. Off
    /// the renewal's path: a close can wait on locks, and a late renewal lets
    /// every lease here lapse. Each undo runs inside this renewal's span, so
    /// the restore and its second close read as one trace; a replica holding
    /// nothing renews nothing and opens no span.
    pub async fn renew_presence(&self) {
        let Some(presence) = &self.presence else {
            return;
        };

        let live: Vec<_> = self
            .connections
            .iter()
            .map(|entry| (*entry.key(), entry.id))
            .collect();
        if live.is_empty() {
            return;
        }
        let span = tracing::info_span!(
            "harness.registry.renew",
            connections = live.len(),
            restored = tracing::field::Empty,
            undone = tracing::field::Empty,
        );
        let restored = Arc::clone(presence)
            .renew(live)
            .instrument(span.clone())
            .await;
        let _entered = span.enter();
        span.record("restored", restored.len());
        let mut undone = 0usize;
        for (harness, connection) in restored {
            if self.connection_of(harness) == Some(connection) {
                continue;
            }
            undone += 1;
            tracing::warn!(
                telemetry_event = "harness_runtime_lease_restore_undone",
                %harness,
                %connection,
                "a renewal restored a connection that closed while it ran; closing it again"
            );
            tokio::spawn(
                Arc::clone(presence)
                    .disconnected(harness, connection)
                    .instrument(span.clone()),
            );
        }
        span.record("undone", undone);
    }

    /// Drop `connection` from the registry once its transport ends.
    ///
    /// Without this, a harness whose runtime went away keeps an entry that
    /// [`RuntimeConnections::bind`] will hand out: sessions attach to a closed
    /// socket, their handshake writes succeed into nothing, and every prompt
    /// fails until some later dial happens to displace it. A registry of live
    /// connections has to stop listing the dead ones.
    fn watch_for_close(
        self: &Arc<Self>,
        harness: HarnessId,
        listed: ListedConnection<Sender>,
        connected_write: Option<JoinHandle<()>>,
    ) {
        tokio::spawn(Arc::clone(self).drop_when_closed(harness, listed, connected_write));
    }

    /// The body of that watch: wait for the end, then unlist it.
    ///
    /// Separate from the spawn so a test can await the whole thing rather than
    /// race a task it has no handle on.
    async fn drop_when_closed(
        self: Arc<Self>,
        harness: HarnessId,
        listed: ListedConnection<Sender>,
        connected_write: Option<JoinHandle<()>>,
    ) {
        listed.connection.closed().await;
        // Only if it is still this connection: a redial that already replaced
        // it owns the entry now, and evicting that would take the live socket
        // down along with the dead one.
        self.connection_transports.remove(&listed.id);
        let removed = self
            .connections
            .remove_if(&harness, |_, current| current.id == listed.id)
            .is_some();
        let reason = if removed {
            DisconnectReason::TransportClosed
        } else {
            DisconnectReason::Displaced
        };
        let duration = listed.connected_at.elapsed();
        let harness_variant = announced_harness_variant(&listed.connection);
        HarnessMetrics::global().record_runtime_disconnect(
            listed.metadata.transport,
            reason,
            harness_variant,
            duration,
        );
        if let Some(presence) = &self.presence {
            // A socket that dies immediately must not have its close recorded
            // before its attach, which would leave the attach standing.
            if let Some(connected_write) = connected_write {
                let _ = connected_write.await;
            }
            Arc::clone(presence).disconnected(harness, listed.id).await;
        }
        if removed {
            tracing::info!(
                %harness,
                connection = %listed.id,
                transport = %listed.metadata.transport,
                client_version = %listed.metadata.client_version,
                disconnect_reason = %reason,
                harness_variant = %harness_variant,
                duration_ms = duration_ms_i64(duration),
                "dropped this harness's closed runtime connection"
            );
        }
    }
}

/// Extract the bounded [`HarnessVariant`] from a connection's completed ACP
/// `initialize` handshake, when one has finished.
fn announced_harness_variant<Sender>(connection: &RuntimeConnection<Sender>) -> HarnessVariant
where
    Sender: TransportSender<ToRuntimeMessage>,
{
    let handshake = connection.handshake();
    let status = handshake.borrow();
    let HandshakeStatus::ReadyWithContext { context, .. } = &*status else {
        return HarnessVariant::Unknown;
    };
    let ToServerMessage::Acp(AcpMessage(RawJsonRpcMessage::Response(AcpResponse::Result {
        result,
        ..
    }))) = &context.response
    else {
        return HarnessVariant::Unknown;
    };
    serde_json::from_value::<InitializeResponse>(result.clone())
        .ok()
        .and_then(|response| response.agent_info)
        .map(|info| HarnessVariant::from_fold_harness(FoldHarness::from_agent_info(&info.name)))
        .unwrap_or(HarnessVariant::Unknown)
}

/// Record a dial with presence, and when that bound an agent, tell the
/// runtime to re-read its agents.
///
/// A Macro computer gets its first agent on its first connect. Told now
/// rather than at its next poll, the runtime covers that agent at once, so a
/// session requested the moment the computer is ready reaches it. Only a
/// runtime that said it accepts the message gets it: an older one would log
/// every one it is sent as malformed.
async fn record_connected<Sender>(
    presence: Arc<dyn HarnessPresence>,
    harness: HarnessId,
    listed: ListedConnection<Sender>,
) where
    Sender: TransportSender<ToRuntimeMessage>,
{
    let recorded = presence
        .connected(harness, listed.id, listed.metadata.accepts)
        .await;
    if recorded != ConnectionRecorded::AgentBound || !listed.metadata.accepts.agents_changed {
        return;
    }
    if let Err(error) = listed.connection.agents_changed().await {
        tracing::debug!(%harness, error = %error, "could not tell the runtime its agents changed");
    }
}

/// Initialize a new connection and ask which sessions its runtime serves.
///
/// An agent that does not advertise `session/list` lists none; an error
/// listing is not worth more than a debug line either.
#[tracing::instrument(
    name = "agent.runtime.live_sessions",
    skip_all,
    fields(
        %harness,
        agent.runtime.transport = transport.as_str(),
        agent.runtime.live_sessions = tracing::field::Empty,
        agent.runtime.rpc_outcome = tracing::field::Empty,
        agent.runtime.error_category = tracing::field::Empty,
        agent.runtime.duration_ms = tracing::field::Empty,
    )
)]
async fn report_live_sessions<Sender>(
    harness: HarnessId,
    transport: TransportKind,
    connection: Arc<RuntimeConnection<Sender>>,
    live_sessions: mpsc::UnboundedSender<LiveRuntimeSessions>,
) where
    Sender: TransportSender<ToRuntimeMessage>,
{
    let span = tracing::Span::current();
    let started = Instant::now();
    let listed = match tokio::time::timeout(LIVE_SESSIONS_TIMEOUT, connection.list_sessions()).await
    {
        Ok(Ok(listed)) => {
            let elapsed = started.elapsed();
            span.record("agent.runtime.rpc_outcome", RuntimeRpcOutcome::Ok.as_str());
            span.record("agent.runtime.error_category", ErrorCategory::None.as_str());
            span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
            HarnessMetrics::global().record_runtime_rpc(
                RuntimeRpcOperation::ListSessions,
                transport,
                RuntimeRpcOutcome::Ok,
                ErrorCategory::None,
                elapsed,
            );
            listed
        }
        Ok(Err(error)) => {
            let elapsed = started.elapsed();
            let category = ErrorCategory::from_list_sessions_error(&error);
            span.record(
                "agent.runtime.rpc_outcome",
                RuntimeRpcOutcome::Error.as_str(),
            );
            span.record("agent.runtime.error_category", category.as_str());
            span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
            HarnessMetrics::global().record_runtime_rpc(
                RuntimeRpcOperation::ListSessions,
                transport,
                RuntimeRpcOutcome::Error,
                category,
                elapsed,
            );
            tracing::debug!(error_category = %category, "the runtime listed no live sessions");
            return;
        }
        Err(_) => {
            let elapsed = started.elapsed();
            span.record(
                "agent.runtime.rpc_outcome",
                RuntimeRpcOutcome::Timeout.as_str(),
            );
            span.record(
                "agent.runtime.error_category",
                ErrorCategory::Timeout.as_str(),
            );
            span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
            HarnessMetrics::global().record_runtime_rpc(
                RuntimeRpcOperation::ListSessions,
                transport,
                RuntimeRpcOutcome::Timeout,
                ErrorCategory::Timeout,
                elapsed,
            );
            tracing::warn!(
                %harness,
                %transport,
                error_category = %ErrorCategory::Timeout,
                "the runtime did not list its live sessions in time"
            );
            return;
        }
    };
    span.record(
        "agent.runtime.live_sessions",
        i64::try_from(listed.len()).unwrap_or(i64::MAX),
    );
    if listed.is_empty() {
        return;
    }
    let _ = live_sessions.send(LiveRuntimeSessions {
        harness,
        acp_sessions: listed,
        span,
    });
}

/// [`RuntimeConnections`] over the harness-keyed registry.
///
/// The domain binds sessions by bot; this resolves the bot's *current*
/// harness binding on every bind, so rebinding an agent to another harness
/// re-routes its existing sessions without restamping anything.
pub struct HarnessKeyedConnections<Bindings, Sender> {
    bindings: Bindings,
    registry: Arc<RuntimeRegistry<Sender>>,
}

impl<Bindings, Sender> HarnessKeyedConnections<Bindings, Sender> {
    /// Wrap the registry with a bot-to-harness resolver.
    pub fn new(bindings: Bindings, registry: Arc<RuntimeRegistry<Sender>>) -> Self {
        Self { bindings, registry }
    }
}

impl<Bindings, Sender> RuntimeConnections for HarnessKeyedConnections<Bindings, Sender>
where
    Bindings: HarnessBindings,
    Sender: TransportSender<ToRuntimeMessage>,
{
    type Connector = SessionChannel<Sender>;

    async fn bind(
        &self,
        bot: BotId,
        session: AgentSessionId,
    ) -> Option<RuntimeAttachment<SessionChannel<Sender>>> {
        let harness = match self.bindings.harness_for(bot).await {
            Ok(Some(harness)) => harness,
            Ok(None) => return None,
            Err(error) => {
                tracing::error!(error = ?error, %bot, "bot-to-harness resolution failed");
                return None;
            }
        };
        let connection = self
            .registry
            .connections
            .get(&harness)
            .map(|entry| Arc::clone(&entry.connection))?;
        Some(connection.bind(session).await)
    }

    async fn session_credential(
        &self,
        bot: BotId,
        session: &SessionId,
    ) -> Option<PresentedCredential> {
        let harness = match self.bindings.harness_for(bot).await {
            Ok(harness) => harness?,
            Err(error) => {
                tracing::warn!(error = ?error, %bot, "bot-to-harness resolution failed");
                return None;
            }
        };
        let (connection, transport) = self
            .registry
            .connections
            .get(&harness)
            .map(|entry| (Arc::clone(&entry.connection), entry.metadata.transport))?;
        let span = tracing::Span::current();
        span.record("agent.runtime.transport", transport.as_str());
        let started = Instant::now();
        match tokio::time::timeout(
            SESSION_CREDENTIAL_TIMEOUT,
            connection.session_credential(session),
        )
        .await
        {
            Ok(Ok(credential)) => {
                let elapsed = started.elapsed();
                span.record("agent.runtime.rpc_outcome", RuntimeRpcOutcome::Ok.as_str());
                span.record("agent.runtime.error_category", ErrorCategory::None.as_str());
                span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
                HarnessMetrics::global().record_runtime_rpc(
                    RuntimeRpcOperation::SessionCredential,
                    transport,
                    RuntimeRpcOutcome::Ok,
                    ErrorCategory::None,
                    elapsed,
                );
                credential
            }
            Ok(Err(error)) => {
                let elapsed = started.elapsed();
                let category = ErrorCategory::from_list_sessions_error(&error);
                span.record(
                    "agent.runtime.rpc_outcome",
                    RuntimeRpcOutcome::Error.as_str(),
                );
                span.record("agent.runtime.error_category", category.as_str());
                span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
                HarnessMetrics::global().record_runtime_rpc(
                    RuntimeRpcOperation::SessionCredential,
                    transport,
                    RuntimeRpcOutcome::Error,
                    category,
                    elapsed,
                );
                tracing::warn!(
                    error_category = %category,
                    %transport,
                    "the runtime could not present its agent's credential"
                );
                None
            }
            Err(_) => {
                let elapsed = started.elapsed();
                span.record(
                    "agent.runtime.rpc_outcome",
                    RuntimeRpcOutcome::Timeout.as_str(),
                );
                span.record(
                    "agent.runtime.error_category",
                    ErrorCategory::Timeout.as_str(),
                );
                span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
                HarnessMetrics::global().record_runtime_rpc(
                    RuntimeRpcOperation::SessionCredential,
                    transport,
                    RuntimeRpcOutcome::Timeout,
                    ErrorCategory::Timeout,
                    elapsed,
                );
                tracing::warn!(
                    error_category = %ErrorCategory::Timeout,
                    %transport,
                    "the runtime did not present its agent's credential in time"
                );
                None
            }
        }
    }

    async fn bound_harness(&self, bot: BotId) -> anyhow::Result<Option<HarnessId>> {
        self.bindings.harness_for(bot).await
    }

    fn is_connected(&self, harness: HarnessId) -> bool {
        self.registry.is_connected(harness)
    }

    fn connection_of(&self, harness: HarnessId) -> Option<RuntimeConnectionId> {
        self.registry.connection_of(harness)
    }

    fn transport_of(&self, harness: HarnessId) -> Option<TransportKind> {
        self.registry.transport_of(harness)
    }

    fn transport_of_connection(&self, connection: RuntimeConnectionId) -> Option<TransportKind> {
        self.registry.transport_of_connection(connection)
    }

    fn harness_of_connection(&self, connection: RuntimeConnectionId) -> Option<HarnessId> {
        self.registry.harness_of_connection(connection)
    }

    async fn access_facts(
        &self,
        bot: BotId,
        actor: Option<&macro_user_id::user_id::MacroUserIdStr<'static>>,
    ) -> anyhow::Result<Option<crate::model::RuntimeAccessFacts>> {
        self.bindings.access_facts(bot, actor).await
    }

    async fn sessions_on_harness(
        &self,
        harness: HarnessId,
        acp_sessions: &[SessionId],
    ) -> anyhow::Result<crate::model::ListedSessions> {
        self.bindings
            .sessions_on_harness(harness, acp_sessions)
            .await
    }
}
