//! The server side: [`add_control`] and [`add_moves`] put a
//! [`HostControl`] and a [`HostMoves`] implementation on a `macro_rpc`
//! server. Their adapters from the generated tonic services convert every
//! message (malformed input answers `INVALID_ARGUMENT` with
//! [`ErrorCode::InvalidRequest`](firecracker_host_api::ErrorCode)) and turn
//! every [`ErrorResponse`] into a status carrying its code.

use std::sync::Arc;

use firecracker_host_api::{ErrorCode, ErrorResponse};
use futures::StreamExt;
use futures::stream::BoxStream;
use macro_rpc::convert::ConversionError;
use macro_rpc::convert::invalid;
use macro_rpc::deadline::{bounded, caller_deadline};
use macro_rpc::error::{error_status, invalid_argument};
use macro_rpc::server::{Draining, RpcServer, ServerBuilder, end_on_drain};
use tonic::{Request, Response, Status, Streaming};

use crate::convert::{self, ExecMessage};
use crate::errors::HostErrors;
use crate::generated as proto;
use crate::generated::host_control_server::HostControlServer;
use crate::generated::host_moves_server::HostMovesServer;
use crate::service::{HostControl, HostMoves, until_last};

/// Largest message either side encodes or decodes. An exec frame is at
/// most `firecracker_host_api::exec::MAX_FRAME_BYTES` (1 MiB); a host with
/// many computers lists them in one message.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// `$service`, a generated server, with the message limits and the
/// compression both sides use. (The generated servers share no trait to
/// write this as a function over.)
macro_rules! configured {
    ($service:expr) => {{
        let mut service = $service
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES);
        for encoding in macro_rpc::COMPRESSION {
            service = service
                .accept_compressed(encoding)
                .send_compressed(encoding);
        }
        service
    }};
}

/// Serve `control` on `server` (with the proto's descriptors, for
/// reflection).
pub fn add_control<Control>(server: ServerBuilder, control: Arc<Control>) -> ServerBuilder
where
    Control: HostControl<Error = ErrorResponse>,
{
    server
        .add_service(configured!(HostControlServer::new(ControlAdapter {
            control
        })))
        .descriptor_set(crate::generated::FILE_DESCRIPTOR_SET)
}

/// Report on `server`'s `grpc.health.v1` whether the host can take
/// computers now: `HostControl` is serving while `ready`.
pub async fn report_ready(server: &RpcServer, ready: bool) {
    server
        .set_serving(crate::generated::host_control_server::SERVICE_NAME, ready)
        .await;
}

/// Serve `moves` on `server`, beside [`add_control`]'s service.
pub fn add_moves<Moves>(server: ServerBuilder, moves: Arc<Moves>) -> ServerBuilder
where
    Moves: HostMoves<Error = ErrorResponse>,
{
    server.add_service(configured!(HostMovesServer::new(MovesAdapter { moves })))
}

fn status(error: ErrorResponse) -> Status {
    error_status::<HostErrors>(error.code, error.message)
}

fn malformed(error: ConversionError) -> Status {
    invalid_argument::<HostErrors>(&error)
}

struct ControlAdapter<Control> {
    control: Arc<Control>,
}

#[tonic::async_trait]
impl<Control> proto::host_control_server::HostControl for ControlAdapter<Control>
where
    Control: HostControl<Error = ErrorResponse>,
{
    async fn get_host(
        &self,
        _request: Request<proto::GetHostRequest>,
    ) -> Result<Response<proto::GetHostResponse>, Status> {
        let host = self.control.host().await.map_err(status)?;
        Ok(Response::new(proto::GetHostResponse {
            host: Some(host.into()),
        }))
    }

    async fn set_host_limits(
        &self,
        request: Request<proto::SetHostLimitsRequest>,
    ) -> Result<Response<proto::SetHostLimitsResponse>, Status> {
        let limits = macro_rpc::convert::required(request.into_inner().limits, "limits")
            .and_then(TryInto::try_into)
            .map_err(malformed)?;
        self.control.set_host_limits(limits).await.map_err(status)?;
        Ok(Response::new(proto::SetHostLimitsResponse {}))
    }

    async fn list_goldens(
        &self,
        _request: Request<proto::ListGoldensRequest>,
    ) -> Result<Response<proto::ListGoldensResponse>, Status> {
        let goldens = self.control.goldens().await.map_err(status)?;
        Ok(Response::new(proto::ListGoldensResponse {
            goldens: goldens.into_iter().map(Into::into).collect(),
        }))
    }

    async fn build_golden(
        &self,
        request: Request<proto::BuildGoldenRequest>,
    ) -> Result<Response<proto::BuildGoldenResponse>, Status> {
        let key = macro_rpc::convert::required(request.into_inner().key, "key")
            .and_then(TryInto::try_into)
            .map_err(malformed)?;
        let golden = self.control.build_golden(key).await.map_err(status)?;
        Ok(Response::new(proto::BuildGoldenResponse {
            golden: Some(golden.into()),
        }))
    }

    async fn list_golden_usage(
        &self,
        _request: Request<proto::ListGoldenUsageRequest>,
    ) -> Result<Response<proto::ListGoldenUsageResponse>, Status> {
        let goldens = self.control.golden_usage().await.map_err(status)?;
        Ok(Response::new(proto::ListGoldenUsageResponse {
            goldens: goldens.into_iter().map(Into::into).collect(),
        }))
    }

    async fn delete_golden(
        &self,
        request: Request<proto::DeleteGoldenRequest>,
    ) -> Result<Response<proto::DeleteGoldenResponse>, Status> {
        let key = macro_rpc::convert::required(request.into_inner().key, "key")
            .and_then(TryInto::try_into)
            .map_err(malformed)?;
        self.control.delete_golden(key).await.map_err(status)?;
        Ok(Response::new(proto::DeleteGoldenResponse {}))
    }

    async fn list_images(
        &self,
        _request: Request<proto::ListImagesRequest>,
    ) -> Result<Response<proto::ListImagesResponse>, Status> {
        let images = self.control.images().await.map_err(status)?;
        Ok(Response::new(proto::ListImagesResponse {
            images: images.into_iter().map(Into::into).collect(),
        }))
    }

    async fn stage_image(
        &self,
        request: Request<proto::StageImageRequest>,
    ) -> Result<Response<proto::StageImageResponse>, Status> {
        let request = request.into_inner().try_into().map_err(malformed)?;
        let image = self.control.stage_image(request).await.map_err(status)?;
        Ok(Response::new(proto::StageImageResponse {
            image: Some(image.into()),
        }))
    }

    async fn list_computers(
        &self,
        _request: Request<proto::ListComputersRequest>,
    ) -> Result<Response<proto::ListComputersResponse>, Status> {
        let computers = self.control.computers().await.map_err(status)?;
        Ok(Response::new(proto::ListComputersResponse {
            computers: computers.into_iter().map(Into::into).collect(),
        }))
    }

    async fn get_computer(
        &self,
        request: Request<proto::GetComputerRequest>,
    ) -> Result<Response<proto::GetComputerResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        let computer = self.control.computer(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::GetComputerResponse {
            computer: Some(computer.into()),
        }))
    }

    async fn create_computer(
        &self,
        request: Request<proto::CreateComputerRequest>,
    ) -> Result<Response<proto::CreateComputerResponse>, Status> {
        let (computer_id, create) = request.into_inner().try_into().map_err(malformed)?;
        let computer = self
            .control
            .create(computer_id, create)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::CreateComputerResponse {
            computer: Some(computer.into()),
        }))
    }

    async fn destroy_computer(
        &self,
        request: Request<proto::DestroyComputerRequest>,
    ) -> Result<Response<proto::DestroyComputerResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        self.control.destroy(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::DestroyComputerResponse {}))
    }

    async fn set_enrollment(
        &self,
        request: Request<proto::SetEnrollmentRequest>,
    ) -> Result<Response<proto::SetEnrollmentResponse>, Status> {
        let (computer_id, set) = request.into_inner().try_into().map_err(malformed)?;
        let computer = self
            .control
            .set_enrollment(computer_id, set)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::SetEnrollmentResponse {
            computer: Some(computer.into()),
        }))
    }

    async fn clear_enrollment(
        &self,
        request: Request<proto::ClearEnrollmentRequest>,
    ) -> Result<Response<proto::ClearEnrollmentResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        self.control
            .clear_enrollment(computer_id)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ClearEnrollmentResponse {}))
    }

    async fn power(
        &self,
        request: Request<proto::PowerRequest>,
    ) -> Result<Response<proto::PowerResponse>, Status> {
        let request = request.into_inner();
        let computer_id = convert::computer_id(&request.computer_id).map_err(malformed)?;
        let action = convert::action(request.action).map_err(malformed)?;
        let computer = self
            .control
            .power(computer_id, action)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::PowerResponse {
            computer: Some(computer.into()),
        }))
    }

    async fn replace_system_disk(
        &self,
        request: Request<proto::ReplaceSystemDiskRequest>,
    ) -> Result<Response<proto::ReplaceSystemDiskResponse>, Status> {
        let (computer_id, replace) = request.into_inner().try_into().map_err(malformed)?;
        let computer = self
            .control
            .replace_system_disk(computer_id, replace)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ReplaceSystemDiskResponse {
            computer: Some(computer.into()),
        }))
    }

    type ExecStream = BoxStream<'static, Result<proto::ExecResponse, Status>>;

    async fn exec(
        &self,
        request: Request<Streaming<proto::ExecRequest>>,
    ) -> Result<Response<Self::ExecStream>, Status> {
        let deadline = caller_deadline(&request);
        let draining = Draining::of(&request);
        let mut incoming = request.into_inner();
        let first = incoming.message().await?.ok_or_else(|| {
            malformed(ConversionError::Missing {
                field: "frame.start",
            })
        })?;
        let ExecMessage::Start {
            computer_id,
            request,
        } = ExecMessage::try_from(first).map_err(malformed)?
        else {
            return Err(malformed(invalid(
                "frame",
                "the first exec message must be start",
            )));
        };

        // Input passes through until the caller's half-close or a
        // transport error. A message out of protocol (malformed, a second
        // start, stdin over one frame) refuses the whole call: the refusal
        // joins the answer.
        let (refuse, refused) = tokio::sync::oneshot::channel::<ErrorResponse>();
        let input = futures::stream::unfold(
            (incoming, Some(refuse)),
            |(mut incoming, mut refuse)| async move {
                let message = incoming.message().await.ok()??;
                let error = match ExecMessage::try_from(message) {
                    Ok(ExecMessage::Input(input)) => return Some((input, (incoming, refuse))),
                    Ok(ExecMessage::Start { .. }) => invalid("frame", "a second start"),
                    Err(error) => error,
                };
                if let Some(refuse) = refuse.take() {
                    let _ = refuse.send(ErrorResponse {
                        code: ErrorCode::InvalidRequest,
                        message: error.to_string(),
                    });
                }
                None
            },
        )
        .boxed();
        let output = self
            .control
            .exec(computer_id, request, input, deadline)
            .await
            .map_err(status)?;
        let refusal = futures::stream::once(refused)
            .filter_map(|refusal| std::future::ready(refusal.ok().map(Err)));

        // The answer ends at the program's last frame or the first error
        // (whatever the implementation's stream does after it), at the
        // caller's deadline, and when the server drains: an exec lasts as
        // long as its caller wants, so a stop signal must not wait on it.
        // Each end drops the implementation's stream, killing the program.
        let output = until_last(futures::stream::select(output, refusal))
            .map(|frame| frame.map(proto::ExecResponse::from).map_err(status));
        let output = bounded(Box::pin(output), deadline, || {
            Status::deadline_exceeded("the exec's deadline passed")
        });
        let output = end_on_drain(Box::pin(output), draining, || {
            Status::unavailable("the host agent is stopping")
        });
        Ok(Response::new(output.boxed()))
    }
}

struct MovesAdapter<Moves> {
    moves: Arc<Moves>,
}

#[tonic::async_trait]
impl<Moves> proto::host_moves_server::HostMoves for MovesAdapter<Moves>
where
    Moves: HostMoves<Error = ErrorResponse>,
{
    async fn expect_move(
        &self,
        request: Request<proto::ExpectMoveRequest>,
    ) -> Result<Response<proto::ExpectMoveResponse>, Status> {
        let (computer_id, expect) = request.into_inner().try_into().map_err(malformed)?;
        let holding = self
            .moves
            .expect_move(computer_id, expect)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ExpectMoveResponse {
            holding: Some(holding.into()),
        }))
    }

    async fn get_move_holding(
        &self,
        request: Request<proto::GetMoveHoldingRequest>,
    ) -> Result<Response<proto::GetMoveHoldingResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        let holding = self.moves.move_holding(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::GetMoveHoldingResponse {
            holding: Some(holding.into()),
        }))
    }

    async fn drop_staged(
        &self,
        request: Request<proto::DropStagedRequest>,
    ) -> Result<Response<proto::DropStagedResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        self.moves.drop_staged(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::DropStagedResponse {}))
    }

    async fn replicate(
        &self,
        request: Request<proto::ReplicateRequest>,
    ) -> Result<Response<proto::ReplicateResponse>, Status> {
        let (computer_id, replicate) = request.into_inner().try_into().map_err(malformed)?;
        let replication = self
            .moves
            .replicate(computer_id, replicate)
            .await
            .map_err(status)?;
        Ok(Response::new(proto::ReplicateResponse {
            replication: Some(replication.into()),
        }))
    }

    async fn get_replication(
        &self,
        request: Request<proto::GetReplicationRequest>,
    ) -> Result<Response<proto::GetReplicationResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        let replication = self.moves.replication(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::GetReplicationResponse {
            replication: Some(replication.into()),
        }))
    }

    async fn release(
        &self,
        request: Request<proto::ReleaseRequest>,
    ) -> Result<Response<proto::ReleaseResponse>, Status> {
        let computer_id =
            convert::computer_id(&request.into_inner().computer_id).map_err(malformed)?;
        let holding = self.moves.release(computer_id).await.map_err(status)?;
        Ok(Response::new(proto::ReleaseResponse {
            holding: Some(holding.into()),
        }))
    }

    async fn adopt(
        &self,
        request: Request<proto::AdoptRequest>,
    ) -> Result<Response<proto::AdoptResponse>, Status> {
        let (computer_id, adopt) = request.into_inner().try_into().map_err(malformed)?;
        let computer = self.moves.adopt(computer_id, adopt).await.map_err(status)?;
        Ok(Response::new(proto::AdoptResponse {
            computer: Some(computer.into()),
        }))
    }
}
