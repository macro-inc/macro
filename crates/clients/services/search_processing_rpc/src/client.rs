//! The gRPC client: [`SearchProcessingRpcClient`] implements [`Backfill`] over
//! the search processing service's internal gRPC listener.
//!
//! The channel's mTLS certificate is the caller's identity. Every call carries
//! a deadline, zstd compression, the caller's trace context, and an
//! `rpc.client` span via the `macro_rpc_build`-generated [`BackfillRpcClient`].

use std::time::Duration;

use macro_rpc::client::{ConnectError, Credentials, Endpoint, Idempotency, traced};
use macro_rpc::convert::invalid;
use macro_rpc::error::RpcError;
use service_urls::{SearchProcessingServiceRpcIdentity, SearchProcessingServiceRpcUrl};
use tonic::transport::Channel;

use crate::generated::BackfillRpcClient;
use crate::{Backfill, BackfillErrors, BackfillStatus, ChannelBackfill, JobId, MAX_MESSAGE_BYTES};

/// Default per-call deadline.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a connect and TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub use macro_rpc::tls::InternalRpcCredentials;

/// An error from the search processing API or its transport.
pub type BackfillRpcError = RpcError<BackfillErrors>;

/// A search processing backfill client authenticated with the caller's service leaf.
#[derive(Clone)]
pub struct SearchProcessingRpcClient {
    inner: BackfillRpcClient,
    timeout: Duration,
}

impl std::fmt::Debug for SearchProcessingRpcClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SearchProcessingRpcClient")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl SearchProcessingRpcClient {
    /// Set up a lazy mTLS connection to `url`, verifying `server_identity`,
    /// presenting `credentials`. Makes no request until the first call.
    pub fn connect(
        url: &SearchProcessingServiceRpcUrl,
        server_identity: &SearchProcessingServiceRpcIdentity,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        Self::new(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                server_identity: server_identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })
    }

    /// A client for `endpoint`. Makes no request: it connects on the first
    /// call and reconnects as needed.
    pub fn new(endpoint: &Endpoint) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(macro_rpc::client::channel(endpoint)?))
    }

    /// A client over an already built `channel` (tests use an in-memory one).
    pub fn over_channel(channel: Channel) -> Self {
        Self {
            inner: BackfillRpcClient::new(traced(channel), MAX_MESSAGE_BYTES),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// The same client with another per-call deadline.
    pub fn with_timeout(&self, timeout: Duration) -> Self {
        Self {
            timeout,
            ..self.clone()
        }
    }
}

impl Backfill for SearchProcessingRpcClient {
    type Error = BackfillRpcError;

    async fn start_channel_backfill(&self, request: ChannelBackfill) -> Result<JobId, Self::Error> {
        let reply = self
            .inner
            .start_channel_backfill::<BackfillErrors>(
                Idempotency::Once,
                self.timeout,
                request.into(),
            )
            .await?;
        Ok(reply.try_into()?)
    }

    async fn get_backfill_job(&self, job: JobId) -> Result<BackfillStatus, Self::Error> {
        let reply = self
            .inner
            .get_backfill_job::<BackfillErrors>(Idempotency::Idempotent, self.timeout, job.into())
            .await?;
        let (received, status) = reply.try_into()?;
        if received != job {
            return Err(invalid("job_id", "does not match requested job").into());
        }
        Ok(status)
    }
}
