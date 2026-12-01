//! One of two implementations of the host API, chosen at run time: a
//! caller that reaches some hosts one way and others another (REST or
//! gRPC, while hosts move to gRPC) holds an [`Either`] and calls the traits.

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{AdoptComputer, ExpectMove, MoveHolding, Replicate, Replication};
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, ErrorCode, GoldenImage, GoldenKey, HostInfo,
    HostLimits, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use futures::StreamExt;
use tokio::time::Instant;

use crate::errors::CallError;
use crate::service::{ExecInputStream, ExecOutputStream, HostControl, HostMoves};

/// [`Either::Left`] or [`Either::Right`].
#[derive(Debug, Clone)]
pub enum Either<Left, Right> {
    /// The first implementation.
    Left(Left),
    /// The second.
    Right(Right),
}

/// The error of whichever implementation answered.
#[derive(Debug, thiserror::Error)]
pub enum EitherError<Left, Right> {
    /// The first implementation's.
    #[error(transparent)]
    Left(Left),
    /// The second's.
    #[error(transparent)]
    Right(Right),
}

impl<Left: CallError, Right: CallError> CallError for EitherError<Left, Right> {
    fn code(&self) -> Option<ErrorCode> {
        match self {
            Self::Left(error) => error.code(),
            Self::Right(error) => error.code(),
        }
    }
}

/// Calls `$call` on whichever implementation `$either` holds, its error
/// wrapped in the matching [`EitherError`] variant.
macro_rules! dispatch {
    ($either:expr, $implementation:ident => $call:expr) => {
        match $either {
            Either::Left($implementation) => $call.await.map_err(EitherError::Left),
            Either::Right($implementation) => $call.await.map_err(EitherError::Right),
        }
    };
}

impl<Left: HostControl, Right: HostControl> HostControl for Either<Left, Right> {
    type Error = EitherError<Left::Error, Right::Error>;

    async fn host(&self) -> Result<HostInfo, Self::Error> {
        dispatch!(self, host => host.host())
    }

    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), Self::Error> {
        dispatch!(self, host => host.set_host_limits(limits))
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, Self::Error> {
        dispatch!(self, host => host.goldens())
    }

    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, Self::Error> {
        dispatch!(self, host => host.build_golden(key))
    }

    async fn images(&self) -> Result<Vec<StagedImage>, Self::Error> {
        dispatch!(self, host => host.images())
    }

    async fn stage_image(&self, request: StageImage) -> Result<StagedImage, Self::Error> {
        dispatch!(self, host => host.stage_image(request))
    }

    async fn computers(&self) -> Result<Vec<Computer>, Self::Error> {
        dispatch!(self, host => host.computers())
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.computer(computer_id))
    }

    async fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.create(computer_id, request))
    }

    async fn destroy(&self, computer_id: ComputerId) -> Result<(), Self::Error> {
        dispatch!(self, host => host.destroy(computer_id))
    }

    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.set_enrollment(computer_id, request))
    }

    async fn clear_enrollment(&self, computer_id: ComputerId) -> Result<(), Self::Error> {
        dispatch!(self, host => host.clear_enrollment(computer_id))
    }

    async fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.power(computer_id, action))
    }

    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.replace_system_disk(computer_id, request))
    }

    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<Self::Error>, Self::Error> {
        match self {
            Self::Left(host) => {
                let output = host
                    .exec(computer_id, request, input, deadline)
                    .await
                    .map_err(EitherError::Left)?;
                Ok(output.map(|frame| frame.map_err(EitherError::Left)).boxed())
            }
            Self::Right(host) => {
                let output = host
                    .exec(computer_id, request, input, deadline)
                    .await
                    .map_err(EitherError::Right)?;
                Ok(output
                    .map(|frame| frame.map_err(EitherError::Right))
                    .boxed())
            }
        }
    }
}

impl<Left: HostMoves, Right: HostMoves> HostMoves for Either<Left, Right> {
    type Error = EitherError<Left::Error, Right::Error>;

    async fn expect_move(
        &self,
        computer_id: ComputerId,
        request: ExpectMove,
    ) -> Result<MoveHolding, Self::Error> {
        dispatch!(self, host => host.expect_move(computer_id, request))
    }

    async fn move_holding(&self, computer_id: ComputerId) -> Result<MoveHolding, Self::Error> {
        dispatch!(self, host => host.move_holding(computer_id))
    }

    async fn drop_staged(&self, computer_id: ComputerId) -> Result<(), Self::Error> {
        dispatch!(self, host => host.drop_staged(computer_id))
    }

    async fn replicate(
        &self,
        computer_id: ComputerId,
        request: Replicate,
    ) -> Result<Replication, Self::Error> {
        dispatch!(self, host => host.replicate(computer_id, request))
    }

    async fn replication(&self, computer_id: ComputerId) -> Result<Replication, Self::Error> {
        dispatch!(self, host => host.replication(computer_id))
    }

    async fn release(&self, computer_id: ComputerId) -> Result<MoveHolding, Self::Error> {
        dispatch!(self, host => host.release(computer_id))
    }

    async fn adopt(
        &self,
        computer_id: ComputerId,
        request: AdoptComputer,
    ) -> Result<Computer, Self::Error> {
        dispatch!(self, host => host.adopt(computer_id, request))
    }
}
