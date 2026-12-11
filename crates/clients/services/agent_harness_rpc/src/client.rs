//! The gRPC client: [`AgentHarnessRpcClient`] implements [`CommandForwarding`]
//! over a peer `agent-harness-service` replica's internal mTLS gRPC listener.

use std::time::Duration;

use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use tonic::transport::Channel;

use crate::errors::{AgentHarnessErrors, AgentHarnessRpcError};
use crate::generated::CommandForwardingRpcClient;
use crate::{CommandForwarding, CommandOutcome, ForwardCommandRequest, MAX_MESSAGE_BYTES};

/// Default per-call deadline for a forwarded command.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Deadline for TCP connect and mTLS handshake to a peer replica.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub use macro_rpc::tls::InternalRpcCredentials;

/// A replica-to-replica command forwarding client authenticated with the
/// calling replica's `agent-harness-service` mTLS leaf certificate.
#[derive(Clone)]
pub struct AgentHarnessRpcClient {
    inner: CommandForwardingRpcClient,
    timeout: Duration,
}

impl std::fmt::Debug for AgentHarnessRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AgentHarnessRpcClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl AgentHarnessRpcClient {
    /// Set up a lazy mTLS connection to `url` (a validated private peer IP URL
    /// such as `https://10.0.1.7:8449`), verifying `server_identity`, presenting
    /// `credentials`. Makes no network request until the first call.
    pub fn connect(
        url: impl Into<String>,
        server_identity: impl Into<String>,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.into(),
            credentials: Credentials::CaSigned {
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                server_identity: server_identity.into(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`. Connects lazily on first call and reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already-built `channel` (tests use an in-memory duplex).
    pub fn over_channel(channel: Channel) -> Self {
        Self {
            inner: CommandForwardingRpcClient::new(traced(channel), MAX_MESSAGE_BYTES),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Return a clone with a custom per-call deadline.
    pub fn with_timeout(&self, timeout: Duration) -> Self {
        Self {
            timeout,
            ..self.clone()
        }
    }
}

impl CommandForwarding for AgentHarnessRpcClient {
    type Error = AgentHarnessRpcError;

    async fn forward_command(
        &self,
        request: ForwardCommandRequest,
    ) -> Result<CommandOutcome, Self::Error> {
        let reply = self
            .inner
            .forward_command::<AgentHarnessErrors>(Idempotency::Once, self.timeout, request.into())
            .await?;
        Ok(reply.try_into()?)
    }
}
