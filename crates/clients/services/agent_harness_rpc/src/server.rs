//! The server side: [`add_service`] mounts a [`CommandForwarding`]
//! implementation on a `macro_rpc` server with [`crate::caller::policy`].

use std::sync::Arc;

use macro_rpc::convert::ConversionError;
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::ServerBuilder;
use tonic::{Request, Response, Status};

use crate::caller;
use crate::errors::{AgentHarnessErrors, ErrorResponse};
use crate::generated as proto;
use crate::generated::AuthorizedCommandForwarding;
use crate::{CommandForwarding, MAX_MESSAGE_BYTES};

/// Register the `CommandForwarding` gRPC service and its reflection descriptors.
pub fn add_service(
    builder: ServerBuilder,
    inner: Arc<impl CommandForwarding<Error = ErrorResponse>>,
) -> ServerBuilder {
    builder
        .add_service(
            AuthorizedCommandForwarding::new(Adapter { inner }, caller::policy())
                .into_server(MAX_MESSAGE_BYTES),
        )
        .descriptor_set(proto::FILE_DESCRIPTOR_SET)
}

struct Adapter<T> {
    inner: Arc<T>,
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<AgentHarnessErrors>(&error)
}

fn status(error: ErrorResponse) -> Status {
    error_status::<AgentHarnessErrors>(error.code, error.message)
}

#[tonic::async_trait]
impl<T: CommandForwarding<Error = ErrorResponse>>
    proto::command_forwarding_server::CommandForwarding for Adapter<T>
{
    async fn forward_command(
        &self,
        request: Request<proto::ForwardCommandRequest>,
    ) -> Result<Response<proto::ForwardCommandResponse>, Status> {
        let request = request.into_inner().try_into().map_err(malformed)?;
        let outcome = self.inner.forward_command(request).await.map_err(status)?;
        Ok(Response::new(outcome.into()))
    }
}
