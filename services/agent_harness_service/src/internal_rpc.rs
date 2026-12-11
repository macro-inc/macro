//! Replica-to-replica mTLS gRPC command-forwarding server and bounded shutdown.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use agent_harness_core::error::HarnessError;
use agent_harness_core::service::ForwardedCommands;
use agent_harness_core::telemetry::{
    ErrorCategory, HarnessMetrics, RuntimeRpcOperation, RuntimeRpcOutcome, TransportKind,
    duration_ms_i64,
};
use agent_harness_outbound::forward::{decode_command, error_to_rpc, outcome_to_rpc};
use agent_harness_rpc::{
    CommandForwarding, CommandOutcome, ErrorCode, ErrorResponse, ForwardCommandRequest,
    ForwardTarget,
};
use agent_session_core::model::{ReplicaId, SessionManagement};
use agent_session_core::service::AgentSessionService;
use anyhow::Context as _;
use harness_id::HarnessId;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use macro_rpc::tls::InternalRpcCredentials;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

#[cfg(test)]
mod test;

/// Periodically rotate long-lived peer HTTP/2 connections so re-issued leaves
/// take effect without restarting.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// Grace window after GOAWAY before dropping connections, kept strictly below
/// [`INTERNAL_RPC_DRAIN_TIMEOUT`].
pub(crate) const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(20);
/// Hard cap on waiting for in-flight forwarded RPCs during shutdown, fitting
/// well within ECS's 120 s `stopTimeout` alongside sandbox/event drains.
pub(crate) const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(25);
/// ECS container `stopTimeout` configured in `infra/stacks/agent-harness-service`.
const ECS_STOP_TIMEOUT_SECS: u64 = 120;

const _: () = assert!(
    INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE.as_secs() < INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
    "RPC connection age grace must finish before the shutdown drain timeout"
);
const _: () = assert!(
    INTERNAL_RPC_DRAIN_TIMEOUT.as_secs() < ECS_STOP_TIMEOUT_SECS,
    "RPC shutdown drain timeout must fit within ECS stopTimeout"
);

/// Server-side handler for forwarded commands arriving from peer replicas.
///
/// Verifies replica/harness ownership before invoking
/// [`ForwardedCommands::execute_forwarded`] and never re-forwards (single-hop
/// invariant).
pub(crate) struct CommandForwardingServer<Sessions, Harness> {
    own_replica: ReplicaId,
    sessions: Sessions,
    connected: Arc<dyn Fn(HarnessId) -> bool + Send + Sync>,
    harness: Arc<Harness>,
    draining: CancellationToken,
}

impl<Sessions, Harness> CommandForwardingServer<Sessions, Harness> {
    pub(crate) fn new(
        own_replica: ReplicaId,
        sessions: Sessions,
        connected: Arc<dyn Fn(HarnessId) -> bool + Send + Sync>,
        harness: Arc<Harness>,
        draining: CancellationToken,
    ) -> Self {
        Self {
            own_replica,
            sessions,
            connected,
            harness,
            draining,
        }
    }
}

impl<Sessions, Harness> CommandForwarding for CommandForwardingServer<Sessions, Harness>
where
    Sessions: AgentSessionService,
    Harness: ForwardedCommands,
{
    type Error = ErrorResponse;

    #[tracing::instrument(
        name = "harness.rpc.forward_command",
        skip(self, request),
        fields(
            agent.session.id = %request.session_id,
            agent.command.forwarded = tracing::field::Empty,
            agent.command.kind = %request.command.kind,
            agent.runtime.transport = TransportKind::Grpc.as_str(),
            agent.runtime.rpc_outcome = tracing::field::Empty,
            agent.runtime.error_category = tracing::field::Empty,
            agent.runtime.duration_ms = tracing::field::Empty,
            rpc.request_id = %request.request_id,
        )
    )]
    async fn forward_command(
        &self,
        request: ForwardCommandRequest,
    ) -> Result<CommandOutcome, ErrorResponse> {
        let span = tracing::Span::current();
        let started = tokio::time::Instant::now();
        let record_server_rpc = |category: ErrorCategory| {
            let elapsed = started.elapsed();
            let outcome = RuntimeRpcOutcome::from_error_category(category);
            span.record("agent.runtime.rpc_outcome", outcome.as_str());
            span.record("agent.runtime.error_category", category.as_str());
            span.record("agent.runtime.duration_ms", duration_ms_i64(elapsed));
            HarnessMetrics::global().record_runtime_rpc(
                RuntimeRpcOperation::ForwardCommandServer,
                TransportKind::Grpc,
                outcome,
                category,
                elapsed,
            );
            elapsed
        };
        span.record("agent.command.forwarded", true);
        if self.draining.is_cancelled() {
            record_server_rpc(ErrorCategory::Draining);
            return Err(ErrorResponse::new(
                ErrorCode::Draining,
                "target replica is draining",
            ));
        }

        let command = match decode_command(&request.command) {
            Ok(command) => command,
            Err(response) => {
                record_server_rpc(ErrorCategory::Runtime);
                return Err(response);
            }
        };

        match request.target {
            ForwardTarget::Replica(target_replica) => {
                if target_replica != self.own_replica {
                    record_server_rpc(ErrorCategory::NotOwner);
                    return Err(ErrorResponse::new(
                        ErrorCode::NotOwner,
                        "target replica does not match this replica",
                    ));
                }
                match self.sessions.management(request.session_id).await {
                    Ok(SessionManagement::Ours) => {}
                    Ok(SessionManagement::Draining) => {
                        record_server_rpc(ErrorCategory::Draining);
                        return Err(ErrorResponse::new(
                            ErrorCode::Draining,
                            "target replica is draining",
                        ));
                    }
                    Ok(SessionManagement::Peer(_) | SessionManagement::Unmanaged) => {
                        record_server_rpc(ErrorCategory::NotOwner);
                        return Err(ErrorResponse::new(
                            ErrorCode::NotOwner,
                            "this replica does not own the session",
                        ));
                    }
                    Err(error) => {
                        let harness_error: HarnessError = error.into();
                        let category = ErrorCategory::from_harness_error(&harness_error);
                        record_server_rpc(category);
                        tracing::error!(
                            error = ?harness_error,
                            error_category = %category,
                            session_id = %request.session_id,
                            "failed to verify session ownership for forwarded command"
                        );
                        return Err(error_to_rpc(&harness_error));
                    }
                }
            }
            ForwardTarget::Harness(harness_id) => {
                if !(self.connected)(harness_id) {
                    record_server_rpc(ErrorCategory::NotOwner);
                    return Err(ErrorResponse::new(
                        ErrorCode::NotOwner,
                        "this replica does not hold the target harness socket",
                    ));
                }
            }
        }

        match self
            .harness
            .execute_forwarded(request.session_id, command)
            .await
        {
            Ok(outcome) => {
                let elapsed = record_server_rpc(ErrorCategory::None);
                tracing::info!(
                    session_id = %request.session_id,
                    ?outcome,
                    duration_ms = duration_ms_i64(elapsed),
                    "executed forwarded command via internal rpc"
                );
                Ok(outcome_to_rpc(outcome))
            }
            Err(error) => {
                let category = ErrorCategory::from_harness_error(&error);
                let response = error_to_rpc(&error);
                let elapsed = record_server_rpc(category);
                if matches!(
                    response.code,
                    ErrorCode::Failed | ErrorCode::AdmissionUnavailable | ErrorCode::Disconnected
                ) {
                    tracing::error!(
                        error = ?error,
                        code = %response.code,
                        error_category = %category,
                        session_id = %request.session_id,
                        duration_ms = duration_ms_i64(elapsed),
                        "forwarded command failed on target replica"
                    );
                } else {
                    tracing::warn!(
                        error = ?error,
                        code = %response.code,
                        error_category = %category,
                        session_id = %request.session_id,
                        duration_ms = duration_ms_i64(elapsed),
                        "forwarded command rejected on target replica"
                    );
                }
                Err(response)
            }
        }
    }
}

/// Running replica-to-replica mTLS gRPC server handle.
pub(crate) struct InternalRpcServer {
    tasks: TaskTracker,
    draining: CancellationToken,
    stop: CancellationToken,
}

impl InternalRpcServer {
    /// Bind the internal mTLS gRPC TCP listener on `0.0.0.0:<port>`.
    pub(crate) async fn bind(port: u16) -> anyhow::Result<(TcpListener, SocketAddr)> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))
            .await
            .with_context(|| format!("failed to bind internal RPC port {port}"))?;
        let local_addr = listener
            .local_addr()
            .context("failed to read bound internal RPC address")?;
        Ok((listener, local_addr))
    }

    /// Start accepting mTLS connections on `listener` before the replica
    /// publishes its heartbeat address or accepts traffic.
    pub(crate) async fn start(
        listener: TcpListener,
        credentials: &InternalRpcCredentials,
        handler: Arc<impl CommandForwarding<Error = ErrorResponse>>,
        draining: CancellationToken,
    ) -> anyhow::Result<Self> {
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;

        let settings = ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let server = agent_harness_rpc::server::add_service(ServerBuilder::new(settings), handler)
            .build()
            .await
            .context("failed to build agent harness internal gRPC server")?;

        let port = listener
            .local_addr()
            .context("failed to read internal RPC listener address")?
            .port();
        tracing::info!(port, "agent harness internal mTLS gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            draining,
            stop,
        })
    }

    /// Mark the handler draining so newly arriving RPCs fail fast with
    /// [`ErrorCode::Draining`] while in-flight RPCs continue to completion.
    pub(crate) fn begin_draining(&self) {
        self.draining.cancel();
    }

    /// Stop accepting new connections, send GOAWAY, and wait (bounded) for
    /// in-flight RPCs to drain cleanly.
    pub(crate) async fn stop(self) {
        self.draining.cancel();
        self.stop.cancel();
        if tokio::time::timeout(INTERNAL_RPC_DRAIN_TIMEOUT, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for agent harness internal gRPC calls to drain"
            );
        }
    }
}
