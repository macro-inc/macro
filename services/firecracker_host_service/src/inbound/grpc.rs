//! The agent's API over gRPC (`firecracker_host_rpc`), on its mTLS
//! listener: [`GrpcHost`] implements its `HostControl` over
//! [`HostOperations`], [`GrpcMoves`] its `HostMoves` over
//! [`MoveOperations`]. They map [`HostError`] to the contract's
//! [`ErrorResponse`] and bridge exec to the guest's vsock stream;
//! conversions, status codes, health, reflection and the server's options
//! are the RPC crates'.

#[cfg(test)]
mod test;

use std::sync::Arc;

use firecracker_host_api::exec::{ExecRequest, Frame, MAX_FRAME_BYTES, read_frame, write_frame};
use firecracker_host_api::moves::{AdoptComputer, ExpectMove, MoveHolding, Replicate, Replication};
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, ErrorCode, ErrorResponse, GoldenImage, GoldenKey,
    GoldenUsage, HostInfo, HostLimits, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use firecracker_host_rpc::{
    ExecInput, ExecInputStream, ExecOutput, ExecOutputStream, HostControl, HostMoves,
};
use futures::StreamExt;
use tokio::time::Instant;

use crate::domain::moves::MoveOperations;
use crate::domain::ports::HostOperations;
use crate::domain::service::HostError;

/// The contract's answer for `error`; an internal one is logged with its
/// cause.
fn error_response(error: HostError) -> ErrorResponse {
    let code = error.code();
    if code == ErrorCode::Internal {
        tracing::error!(error = ?error, "request failed");
    }
    ErrorResponse {
        code,
        message: error.to_string(),
    }
}

/// `HostControl` over the agent's service.
pub struct GrpcHost<Operations> {
    service: Arc<Operations>,
}

impl<Operations> GrpcHost<Operations> {
    /// Over `service`.
    pub fn new(service: Arc<Operations>) -> Self {
        Self { service }
    }
}

impl<Operations: HostOperations> HostControl for GrpcHost<Operations> {
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all, err)]
    async fn host(&self) -> Result<HostInfo, ErrorResponse> {
        Ok(self.service.host())
    }

    #[tracing::instrument(skip_all, err)]
    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), ErrorResponse> {
        self.service
            .set_host_limits(limits)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, err)]
    async fn goldens(&self) -> Result<Vec<GoldenImage>, ErrorResponse> {
        Ok(self.service.goldens())
    }

    #[tracing::instrument(skip_all, fields(image = %key.image), err)]
    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, ErrorResponse> {
        self.service.build_golden(key).map_err(error_response)
    }

    #[tracing::instrument(skip_all, err)]
    async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, ErrorResponse> {
        self.service.golden_usage().await.map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(image = %key.image, vcpus = key.vcpus, memory_mib = key.memory_mib), err)]
    async fn delete_golden(&self, key: GoldenKey) -> Result<(), ErrorResponse> {
        self.service
            .delete_golden(key)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, err)]
    async fn images(&self) -> Result<Vec<StagedImage>, ErrorResponse> {
        Ok(self.service.images())
    }

    #[tracing::instrument(skip_all, fields(image = %request.image), err)]
    async fn stage_image(&self, request: StageImage) -> Result<StagedImage, ErrorResponse> {
        self.service.stage_image(request).map_err(error_response)
    }

    #[tracing::instrument(skip_all, err)]
    async fn computers(&self) -> Result<Vec<Computer>, ErrorResponse> {
        self.service.list().await.map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, ErrorResponse> {
        self.service.get(computer_id).await.map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<Computer, ErrorResponse> {
        self.service
            .create(computer_id, request)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn destroy(&self, computer_id: ComputerId) -> Result<(), ErrorResponse> {
        self.service
            .destroy(computer_id)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<Computer, ErrorResponse> {
        self.service
            .set_enrollment(computer_id, request)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn clear_enrollment(&self, computer_id: ComputerId) -> Result<(), ErrorResponse> {
        self.service
            .clear_enrollment(computer_id)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id, %action), err)]
    async fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> Result<Computer, ErrorResponse> {
        self.service
            .power(computer_id, action)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id, image = %request.image), err)]
    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> Result<Computer, ErrorResponse> {
        self.service
            .replace_system_disk(computer_id, request.image)
            .await
            .map_err(error_response)
    }

    /// Start the program, then relay: the guest's frames are the answer,
    /// and while it is read `input` goes to the guest. The answer ends at
    /// the program's last frame; the caller going away (or the deadline,
    /// which the RPC layer enforces) drops the guest stream, which kills
    /// the program.
    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn exec(
        &self,
        computer_id: ComputerId,
        mut request: ExecRequest,
        input: ExecInputStream,
        _deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<ErrorResponse>, ErrorResponse> {
        let guest = self
            .service
            .connect_guest(computer_id)
            .await
            .map_err(error_response)?;
        let (from_guest, mut to_guest) = tokio::io::split(guest);
        stamp_trace_id(&mut request, macro_tower_layers::current_trace_id());
        write_frame(&mut to_guest, &Frame::Start(request))
            .await
            .map_err(|error| ErrorResponse {
                code: ErrorCode::GuestUnreachable,
                message: format!("the guest did not take the exec: {error}"),
            })?;

        // Two streams polled together whenever the answer is: writing stdin
        // to the guest never waits on reading its output, nor the other way
        // round. (Both wait while the caller reads no output: the answer is
        // polled only as it is sent.) The input side yields nothing until
        // it ends at the caller's half-close, or yields the error a write to
        // the guest failed with, which ends the exec.
        let to_guest = futures::stream::unfold(Some((input, to_guest)), |state| async move {
            let (mut input, mut to_guest) = state?;
            let frame = match input.next().await? {
                ExecInput::Stdin(bytes) => Frame::Stdin(bytes),
                ExecInput::CloseStdin => Frame::CloseStdin,
            };
            match write_frame(&mut to_guest, &frame).await {
                Ok(()) => Some((None, Some((input, to_guest)))),
                Err(error) => {
                    let lost = ErrorResponse {
                        code: ErrorCode::GuestUnreachable,
                        message: format!("writing the program's stdin: {error}"),
                    };
                    Some((Some(Err::<ExecOutput, _>(lost)), None))
                }
            }
        });
        let from_guest = futures::stream::unfold(Some(from_guest), |from_guest| async move {
            let mut from_guest = from_guest?;
            let output = match read_frame(&mut from_guest).await {
                Ok(Some(Frame::Stdout(bytes))) => ExecOutput::Stdout(bytes),
                Ok(Some(Frame::Stderr(bytes))) => ExecOutput::Stderr(bytes),
                Ok(Some(Frame::Exited(code))) => ExecOutput::Exited(code),
                Ok(Some(Frame::Failed(message))) => ExecOutput::Failed(message),
                Ok(Some(Frame::Start(_) | Frame::Stdin(_) | Frame::CloseStdin)) => {
                    ExecOutput::Failed("the guest sent a caller's frame".to_owned())
                }
                Ok(None) => ExecOutput::Failed("the guest closed the exec".to_owned()),
                Err(error) => ExecOutput::Failed(format!("guest stream: {error}")),
            };
            let next = (!output.is_last()).then_some(from_guest);
            Some((Some(Ok(output)), next))
        });
        // `select` runs until both sides end; the RPC adapter ends the
        // answer at the program's last frame.
        let output = futures::stream::select(from_guest, to_guest).filter_map(std::future::ready);
        Ok(output.boxed())
    }
}

/// `HostMoves` over the agent's move service.
pub struct GrpcMoves<Moves> {
    moves: Arc<Moves>,
}

impl<Moves> GrpcMoves<Moves> {
    /// Over `moves`.
    pub fn new(moves: Arc<Moves>) -> Self {
        Self { moves }
    }
}

impl<Moves: MoveOperations> HostMoves for GrpcMoves<Moves> {
    type Error = ErrorResponse;

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn expect_move(
        &self,
        computer_id: ComputerId,
        request: ExpectMove,
    ) -> Result<MoveHolding, ErrorResponse> {
        self.moves
            .expect(computer_id, request)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn move_holding(&self, computer_id: ComputerId) -> Result<MoveHolding, ErrorResponse> {
        self.moves
            .move_holding(computer_id)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn drop_staged(&self, computer_id: ComputerId) -> Result<(), ErrorResponse> {
        self.moves
            .drop_staged(computer_id)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn replicate(
        &self,
        computer_id: ComputerId,
        request: Replicate,
    ) -> Result<Replication, ErrorResponse> {
        Arc::clone(&self.moves)
            .replicate(computer_id, request)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn replication(&self, computer_id: ComputerId) -> Result<Replication, ErrorResponse> {
        Ok(self.moves.replication(computer_id))
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn release(&self, computer_id: ComputerId) -> Result<MoveHolding, ErrorResponse> {
        self.moves
            .release(computer_id)
            .await
            .map_err(error_response)
    }

    #[tracing::instrument(skip_all, fields(%computer_id), err)]
    async fn adopt(
        &self,
        computer_id: ComputerId,
        request: AdoptComputer,
    ) -> Result<Computer, ErrorResponse> {
        self.moves
            .adopt(computer_id, request)
            .await
            .map_err(error_response)
    }
}

/// Put the agent's trace id on `request`, unless its start frame would then
/// exceed [`MAX_FRAME_BYTES`]: the exec runs untraced rather than not at all.
/// Without the id the start fits: `firecracker_host_rpc`'s conversion
/// refuses a larger start.
fn stamp_trace_id(request: &mut ExecRequest, trace_id: Option<String>) {
    request.trace_id = trace_id;
    let fits = Frame::Start(request.clone())
        .encode()
        .is_ok_and(|encoded| encoded.len() <= MAX_FRAME_BYTES as usize);
    if !fits {
        request.trace_id = None;
    }
}
