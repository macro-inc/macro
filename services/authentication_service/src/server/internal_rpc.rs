//! Transport setup and bounded drain for the internal gRPC listener.

use anyhow::Context;
use std::{sync::Arc, time::Duration};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

use super::{AUTH_LISTENER_DRAIN_TIMEOUT, drain_auth_tasks};

/// How long a caller's connection lives before the server asks it to
/// reconnect. Callers reach this service through a layer-4 NLB, which
/// balances connections, not calls: a caller multiplexes every call on one
/// long-lived HTTP/2 connection, so without an age it stays pinned to one
/// task through scale-outs and deploys. Half an hour re-spreads callers
/// across tasks and makes them present re-issued certificates, at the cost
/// of one reconnect per caller per half hour.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);

/// Grace period after GOAWAY before a draining connection is closed.
/// Shorter than [`AUTH_LISTENER_DRAIN_TIMEOUT`] (20s) so slow connections
/// close cleanly inside the listener drain window rather than timing out.
const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = Duration::from_secs(15);

const _: () = assert!(
    INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE.as_secs() < AUTH_LISTENER_DRAIN_TIMEOUT.as_secs()
);

/// The internal gRPC API, served on its own port until [`Self::stop`].
pub(super) struct InternalRpcServer {
    tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Serve `rpc` and `team_agents` on `port` with mTLS under the internal
    /// CA. A certificate, key or CA bundle that does not parse, or a port
    /// already taken, fails startup.
    pub(super) async fn start<Github, Billing, Payments, TeamAgents>(
        credentials: &macro_rpc::tls::InternalRpcCredentials,
        rpc: Arc<crate::rpc::AuthRpc<Github, Billing, Payments>>,
        team_agents: Arc<crate::rpc::team_agents::TeamAgentRpc<TeamAgents>>,
        port: u16,
    ) -> anyhow::Result<Self>
    where
        Github: crate::rpc::GithubAccounts,
        Billing: crate::rpc::Settlement,
        Payments: crate::rpc::SubscriptionPeriods,
        TeamAgents: team_agents_core::ports::TeamAgentService,
    {
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;
        let settings = macro_rpc::server::ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let server = authentication_service_rpc::server::add_services(
            macro_rpc::server::ServerBuilder::new(settings),
            rpc.clone(),
            rpc.clone(),
            rpc,
            team_agents,
        )
        .build()
        .await
        .context("failed to build the internal gRPC server")?;
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        tracing::info!(port, "internal gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting, and wait (bounded) for the calls in flight.
    pub(super) async fn stop(self) {
        self.stop.cancel();
        drain_auth_tasks(
            "internal gRPC listener",
            &self.tasks,
            AUTH_LISTENER_DRAIN_TIMEOUT,
        )
        .await;
    }
}
