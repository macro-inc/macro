//! The server side: [`add_service`] puts the search processing service's
//! [`Backfill`] implementation on a `macro_rpc` server.
//!
//! Only a certificate of the internal CA gets a connection; the generated
//! [`AuthorizedBackfill`] wrapper enforces [`crate::caller::policy`] before
//! any handler runs and answers a bare `PERMISSION_DENIED` (no domain
//! `ErrorInfo`) otherwise.

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::ServerBuilder;
use tonic::{Request, Response, Status};

use crate::caller;
use crate::generated as proto;
use crate::generated::AuthorizedBackfill;
use crate::{Backfill, BackfillError, BackfillErrors, MAX_MESSAGE_BYTES};

/// Register the backfill API and its reflection descriptors.
pub fn add_service(
    builder: ServerBuilder,
    inner: Arc<impl Backfill<Error = BackfillError>>,
) -> ServerBuilder {
    builder
        .add_service(
            AuthorizedBackfill::new(Adapter { inner }, caller::policy())
                .into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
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
impl<T: Backfill<Error = BackfillError>> proto::backfill_server::Backfill for Adapter<T> {
    async fn start_channel_backfill(
        &self,
        request: Request<proto::StartChannelBackfillRequest>,
    ) -> Result<Response<proto::StartChannelBackfillResponse>, Status> {
        let request = request.into_inner().try_into().map_err(malformed)?;
        let job = self
            .inner
            .start_channel_backfill(request)
            .await
            .map_err(status)?;
        Ok(Response::new(job.into()))
    }

    async fn get_backfill_job(
        &self,
        request: Request<proto::GetBackfillJobRequest>,
    ) -> Result<Response<proto::GetBackfillJobResponse>, Status> {
        let job = request.into_inner().try_into().map_err(malformed)?;
        let status = self.inner.get_backfill_job(job).await.map_err(status)?;
        Ok(Response::new((job, status).into()))
    }
}
