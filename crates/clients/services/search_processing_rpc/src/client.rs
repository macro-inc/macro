//! A typed client for the search processing RPC listener.

use std::time::Duration;

use macro_rpc::client::{
    ConnectError, Credentials, Endpoint, Idempotency, Method, TracedChannel, traced, unary,
};
use macro_rpc::convert::invalid;
use macro_rpc::error::RpcError;
use macro_rpc::tls::InternalRpcCredentials;
use service_urls::{SearchProcessingRpcIdentity, SearchProcessingRpcUrl};
use tonic::transport::Channel;

use crate::{
    BackfillErrors, BackfillStatus, Backfills, ChannelBackfill, JobId, MAX_MESSAGE_BYTES,
    generated as proto,
};

const SERVICE: &str = proto::backfills_server::SERVICE_NAME;
const DEADLINE: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// An error from the search processing API or its transport.
pub type BackfillRpcError = RpcError<BackfillErrors>;

/// A search processing client authenticated with the caller's service leaf.
#[derive(Clone)]
pub struct SearchProcessingRpcClient {
    inner: proto::backfills_client::BackfillsClient<TracedChannel>,
}

impl SearchProcessingRpcClient {
    /// Set up a lazy mTLS connection using the service's certificate identity.
    pub fn connect(
        url: &SearchProcessingRpcUrl,
        identity: &SearchProcessingRpcIdentity,
        credentials: &InternalRpcCredentials,
    ) -> Result<Self, ConnectError> {
        let channel = macro_rpc::client::channel(&Endpoint {
            url: url.to_string(),
            credentials: Credentials::CaSigned {
                certificate_pem: credentials.certificate_pem.clone(),
                key_pem: credentials.private_key_pem.clone(),
                ca_bundle_pem: credentials.ca_bundle_pem.clone(),
                server_identity: identity.to_string(),
            },
            connect_timeout: CONNECT_TIMEOUT,
        })?;
        Ok(Self::over_channel(channel))
    }

    pub(crate) fn over_channel(channel: Channel) -> Self {
        let mut inner = proto::backfills_client::BackfillsClient::new(traced(channel))
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            inner = inner.accept_compressed(encoding);
        }
        Self { inner }
    }
}

impl Backfills for SearchProcessingRpcClient {
    type Error = BackfillRpcError;

    async fn start_channel_backfill(&self, request: ChannelBackfill) -> Result<JobId, Self::Error> {
        let reply = unary(
            Method {
                service: SERVICE,
                method: "StartChannelBackfill",
            },
            Idempotency::NonIdempotent,
            DEADLINE,
            request.into(),
            |request| {
                let mut client = self.inner.clone();
                async move { client.start_channel_backfill(request).await }
            },
        )
        .await?;
        Ok(reply.try_into()?)
    }

    async fn get_backfill_status(&self, job: JobId) -> Result<BackfillStatus, Self::Error> {
        let reply = unary(
            Method {
                service: SERVICE,
                method: "GetBackfillStatus",
            },
            Idempotency::Idempotent,
            DEADLINE,
            job.into(),
            |request| {
                let mut client = self.inner.clone();
                async move { client.get_backfill_status(request).await }
            },
        )
        .await?;
        let (received, status) = reply.try_into()?;
        if received != job {
            return Err(invalid("job_id", "does not match requested job").into());
        }
        Ok(status)
    }
}
