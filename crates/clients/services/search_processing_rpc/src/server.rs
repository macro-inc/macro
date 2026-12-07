//! Generated gRPC adapter, with an exhaustive per-RPC caller policy.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{PeerIdentity, ServerBuilder};
use tonic::{Request, Response, Status};

use crate::{BackfillError, BackfillErrors, Backfills, MAX_MESSAGE_BYTES, generated as proto};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CallerService {
    SlackImportWorker,
}

impl CallerService {
    fn from_identity(identity: &str) -> Option<Self> {
        // TLS verifies the environment's CA. Match the entire URI path.
        let (environment, service) = identity
            .strip_prefix("spiffe://macro.com/")?
            .split_once('/')?;
        match (environment, service) {
            ("local" | "dev" | "prd", "slack-import-worker") => Some(Self::SlackImportWorker),
            _ => None,
        }
    }
}

#[derive(Debug)]
enum Rpc {
    StartChannelBackfill,
    GetBackfillStatus,
}

impl Rpc {
    fn allows(&self, caller: CallerService) -> bool {
        match self {
            Self::StartChannelBackfill | Self::GetBackfillStatus => {
                caller == CallerService::SlackImportWorker
            }
        }
    }

    fn authorize(&self, request: &Request<impl Sized>) -> Result<(), Status> {
        let peer = PeerIdentity::of(request).map(PeerIdentity::as_str);
        if peer
            .and_then(CallerService::from_identity)
            .is_some_and(|caller| self.allows(caller))
        {
            return Ok(());
        }
        tracing::warn!(rpc = ?self, identity = peer, "backfill RPC caller denied");
        Err(Status::permission_denied(
            "caller cannot access backfill RPC",
        ))
    }
}

/// Register the backfill API and its reflection descriptors.
pub fn add_service(
    builder: ServerBuilder,
    inner: Arc<impl Backfills<Error = BackfillError>>,
) -> ServerBuilder {
    let mut server = proto::backfills_server::BackfillsServer::new(Adapter { inner })
        .max_decoding_message_size(MAX_MESSAGE_BYTES)
        .max_encoding_message_size(MAX_MESSAGE_BYTES)
        .send_compressed(macro_rpc::COMPRESSION[0]);
    for encoding in macro_rpc::COMPRESSION {
        server = server.accept_compressed(encoding);
    }
    builder
        .add_service(server)
        .descriptor_set(proto::DESCRIPTORS)
}

struct Adapter<T> {
    inner: Arc<T>,
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<BackfillErrors>(&error)
}

fn status(error: BackfillError) -> Status {
    error_status::<BackfillErrors>(error, error.to_string())
}

#[tonic::async_trait]
impl<T: Backfills<Error = BackfillError>> proto::backfills_server::Backfills for Adapter<T> {
    async fn start_channel_backfill(
        &self,
        request: Request<proto::StartChannelBackfillRequest>,
    ) -> Result<Response<proto::StartChannelBackfillResponse>, Status> {
        Rpc::StartChannelBackfill.authorize(&request)?;
        let request = request.into_inner().try_into().map_err(malformed)?;
        let job = self
            .inner
            .start_channel_backfill(request)
            .await
            .map_err(status)?;
        Ok(Response::new(job.into()))
    }

    async fn get_backfill_status(
        &self,
        request: Request<proto::GetBackfillStatusRequest>,
    ) -> Result<Response<proto::GetBackfillStatusResponse>, Status> {
        Rpc::GetBackfillStatus.authorize(&request)?;
        let job = request.into_inner().try_into().map_err(malformed)?;
        let status = self.inner.get_backfill_status(job).await.map_err(status)?;
        Ok(Response::new((job, status).into()))
    }
}
