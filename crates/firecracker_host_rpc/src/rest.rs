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
    ExecInput, ExecInputStream, ExecOutput, ExecOutputStream, HostControl, HostMoves,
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

    /// The WebSocket's two halves, driven by the output stream: while it is
    /// read, `input` is forwarded too. The end of `input` leaves the program
    /// running; dropping the output closes the WebSocket, which kills it.
    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<RestError>, RestError> {
        let (sink, output) = self.0.exec(computer_id, request).await?.split();
        let state = (Some(input), sink, output);
        let frames = futures::stream::unfold(
            state,
            |(mut input, mut sink, mut output)| async move {
                loop {
                    tokio::select! {
                        frame = output.next() => {
                            let frame = match frame {
                                Ok(Some(frame)) => frame,
                                Ok(None) => return None,
                                Err(error) => return Some((Err(RestError::from(error)), (None, sink, output))),
                            };
                            let frame = match frame {
                                Frame::Stdout(bytes) => Ok(ExecOutput::Stdout(bytes)),
                                Frame::Stderr(bytes) => Ok(ExecOutput::Stderr(bytes)),
                                Frame::Exited(code) => Ok(ExecOutput::Exited(code)),
                                Frame::Failed(message) => Ok(ExecOutput::Failed(message)),
                                Frame::Start(_) | Frame::Stdin(_) | Frame::CloseStdin => {
                                    Err(RestError::CallerFrame)
                                }
                            };
                            return Some((frame, (input, sink, output)));
                        }
                        next = next_input(&mut input), if input.is_some() => {
                            let sent = match next {
                                Some(ExecInput::Stdin(bytes)) => sink.write_stdin(bytes).await,
                                Some(ExecInput::CloseStdin) => sink.close_stdin().await,
                                None => {
                                    input = None;
                                    Ok(())
                                }
                            };
                            if let Err(error) = sent {
                                return Some((Err(RestError::from(error)), (None, sink, output)));
                            }
                        }
                    }
                }
            },
        );
        Ok(bounded(Box::pin(frames), deadline, || RestError::DeadlineExceeded).boxed())
    }
}

async fn next_input(input: &mut Option<ExecInputStream>) -> Option<ExecInput> {
    match input {
        Some(input) => input.next().await,
        None => std::future::pending().await,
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
