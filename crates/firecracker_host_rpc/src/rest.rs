//! [`HostControl`] and [`HostMoves`] over the REST client
//! (`firecracker_host_api::client::HostClient`), for hosts that serve no
//! gRPC yet. It goes away with the REST API, once every host serves gRPC.

use firecracker_host_api::client::{ClientError, HostClient};
use firecracker_host_api::exec::{ExecRequest, Frame};
use firecracker_host_api::moves::{AdoptComputer, ExpectMove, MoveHolding, Replicate, Replication};
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, ErrorCode, GoldenImage, GoldenKey, HostInfo,
    HostLimits, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use futures::StreamExt;
use macro_rpc::deadline::bounded;
use tokio::time::Instant;

use crate::errors::CallError;
use crate::service::{
    ExecInput, ExecInputStream, ExecOutput, ExecOutputStream, HostControl, HostMoves, until_last,
};

/// A REST call that failed.
#[derive(Debug, thiserror::Error)]
pub enum RestError {
    /// The client failed: the agent's answer, the transport, the exec
    /// WebSocket.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// An exec's deadline passed.
    #[error("deadline exceeded")]
    DeadlineExceeded,
    /// The agent sent an exec frame only a caller sends.
    #[error("the host sent a caller's exec frame")]
    CallerFrame,
}

impl CallError for RestError {
    fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Client(error) => error.code(),
            Self::DeadlineExceeded | Self::CallerFrame => None,
        }
    }
}

/// The host API over REST.
#[derive(Debug, Clone)]
pub struct RestHost(pub HostClient);

impl HostControl for RestHost {
    type Error = RestError;

    async fn host(&self) -> Result<HostInfo, RestError> {
        Ok(self.0.host().await?)
    }

    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), RestError> {
        Ok(self.0.set_host_limits(&limits).await?)
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, RestError> {
        Ok(self.0.goldens().await?)
    }

    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, RestError> {
        Ok(self.0.build_golden(&key).await?)
    }

    async fn images(&self) -> Result<Vec<StagedImage>, RestError> {
        Ok(self.0.images().await?)
    }

    async fn stage_image(&self, request: StageImage) -> Result<StagedImage, RestError> {
        Ok(self.0.stage_image(&request).await?)
    }

    async fn computers(&self) -> Result<Vec<Computer>, RestError> {
        Ok(self.0.computers().await?)
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, RestError> {
        Ok(self.0.computer(computer_id).await?)
    }

    async fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<Computer, RestError> {
        Ok(self.0.create(computer_id, &request).await?)
    }

    async fn destroy(&self, computer_id: ComputerId) -> Result<(), RestError> {
        Ok(self.0.destroy(computer_id).await?)
    }

    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<Computer, RestError> {
        Ok(self.0.set_enrollment(computer_id, &request).await?)
    }

    async fn clear_enrollment(&self, computer_id: ComputerId) -> Result<(), RestError> {
        Ok(self.0.clear_enrollment(computer_id).await?)
    }

    async fn power(&self, computer_id: ComputerId, action: Action) -> Result<Computer, RestError> {
        Ok(self.0.power(computer_id, action).await?)
    }

    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> Result<Computer, RestError> {
        Ok(self.0.replace_system_disk(computer_id, &request).await?)
    }

    /// The WebSocket's two halves, polled together while the output is
    /// read: stdin is written without waiting for the output to be read, and
    /// the other way round. The end of `input` leaves the program running;
    /// dropping the output closes the WebSocket, which kills it.
    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<RestError>, RestError> {
        let (sink, output) = self.0.exec(computer_id, request).await?.split();
        // Yields only a failed write; ends with `input`.
        let to_agent = futures::stream::unfold(Some((input, sink)), |state| async move {
            let (mut input, mut sink) = state?;
            let sent = match input.next().await? {
                ExecInput::Stdin(bytes) => sink.write_stdin(bytes).await,
                ExecInput::CloseStdin => sink.close_stdin().await,
            };
            match sent {
                Ok(()) => Some((None, Some((input, sink)))),
                Err(error) => Some((Some(Err(RestError::from(error))), None)),
            }
        });
        let from_agent = futures::stream::unfold(Some(output), |output| async move {
            let mut output = output?;
            let frame = match output.next().await {
                Ok(Some(Frame::Stdout(bytes))) => Ok(ExecOutput::Stdout(bytes)),
                Ok(Some(Frame::Stderr(bytes))) => Ok(ExecOutput::Stderr(bytes)),
                Ok(Some(Frame::Exited(code))) => Ok(ExecOutput::Exited(code)),
                Ok(Some(Frame::Failed(message))) => Ok(ExecOutput::Failed(message)),
                Ok(Some(Frame::Start(_) | Frame::Stdin(_) | Frame::CloseStdin)) => {
                    Err(RestError::CallerFrame)
                }
                Ok(None) => Ok(ExecOutput::Failed("the host closed the exec".to_owned())),
                Err(error) => Err(RestError::from(error)),
            };
            Some((Some(frame), Some(output)))
        });
        let frames = futures::stream::select(from_agent, to_agent).filter_map(std::future::ready);
        Ok(bounded(until_last(frames), deadline, || RestError::DeadlineExceeded).boxed())
    }
}

impl HostMoves for RestHost {
    type Error = RestError;

    async fn expect_move(
        &self,
        computer_id: ComputerId,
        request: ExpectMove,
    ) -> Result<MoveHolding, RestError> {
        Ok(self.0.expect_move(computer_id, &request).await?)
    }

    async fn move_holding(&self, computer_id: ComputerId) -> Result<MoveHolding, RestError> {
        Ok(self.0.move_holding(computer_id).await?)
    }

    async fn drop_staged(&self, computer_id: ComputerId) -> Result<(), RestError> {
        Ok(self.0.drop_staged(computer_id).await?)
    }

    async fn replicate(
        &self,
        computer_id: ComputerId,
        request: Replicate,
    ) -> Result<Replication, RestError> {
        Ok(self.0.replicate(computer_id, &request).await?)
    }

    async fn replication(&self, computer_id: ComputerId) -> Result<Replication, RestError> {
        Ok(self.0.replication(computer_id).await?)
    }

    async fn release(&self, computer_id: ComputerId) -> Result<MoveHolding, RestError> {
        Ok(self.0.release(computer_id).await?)
    }

    async fn adopt(
        &self,
        computer_id: ComputerId,
        request: AdoptComputer,
    ) -> Result<Computer, RestError> {
        Ok(self.0.adopt(computer_id, &request).await?)
    }
}
