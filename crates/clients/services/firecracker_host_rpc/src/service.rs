//! The host API as Rust traits, in `firecracker_host_api` types: what the
//! agent implements (served by [`crate::server`]) and what every client
//! implements ([`crate::client::HostRpcClient`]). Each method is one
//! request of the contract; see its type's documentation in
//! `firecracker_host_api`.

use std::future::Future;

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{AdoptComputer, ExpectMove, MoveHolding, Replicate, Replication};
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, GoldenImage, GoldenKey, GoldenUsage, HostInfo,
    HostLimits, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use futures::stream::BoxStream;
use tokio::time::Instant;

use crate::errors::CallError;

/// What a caller sends a running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecInput {
    /// Bytes for its stdin.
    Stdin(Vec<u8>),
    /// Its stdin is at its end.
    CloseStdin,
}

/// What a running program sends back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecOutput {
    /// Bytes it wrote to stdout.
    Stdout(Vec<u8>),
    /// Bytes it wrote to stderr.
    Stderr(Vec<u8>),
    /// Its exit code (128 + signal when killed). Last.
    Exited(i32),
    /// It could not run, or was lost. Last.
    Failed(String),
}

impl ExecOutput {
    /// Whether nothing follows it.
    pub fn is_last(&self) -> bool {
        matches!(self, Self::Exited(_) | Self::Failed(_))
    }
}

/// `output` until its last frame ([`ExecOutput::is_last`]) or its first
/// error, whatever the stream would do after it.
pub fn until_last<Error, Output>(output: Output) -> ExecOutputStream<Error>
where
    Error: Send + 'static,
    Output: futures::Stream<Item = Result<ExecOutput, Error>> + Send + 'static,
{
    use futures::StreamExt;
    futures::stream::unfold(Some(Box::pin(output)), |output| async move {
        let mut output = output?;
        let frame = output.next().await?;
        let last = frame.as_ref().map_or(true, ExecOutput::is_last);
        Some((frame, (!last).then_some(output)))
    })
    .boxed()
}

/// The input of an exec. Its end is a half-close: the program runs on.
pub type ExecInputStream = BoxStream<'static, ExecInput>;

/// The output of an exec. Nothing after its last frame or first error
/// counts: an implementation's stream may run on, and readers stop there
/// ([`until_last`]; the server adapter applies it). Dropping it kills the
/// program.
pub type ExecOutputStream<Error> = BoxStream<'static, Result<ExecOutput, Error>>;

/// The host, its goldens and images, and its computers.
pub trait HostControl: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// The host: capacity, measured memory, goldens.
    fn host(&self) -> impl Future<Output = Result<HostInfo, Self::Error>> + Send;

    /// Set the host's memory limits, kept across restarts.
    fn set_host_limits(
        &self,
        limits: HostLimits,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Every golden.
    fn goldens(&self) -> impl Future<Output = Result<Vec<GoldenImage>, Self::Error>> + Send;

    /// Build a golden unless it is ready or building.
    fn build_golden(
        &self,
        key: GoldenKey,
    ) -> impl Future<Output = Result<GoldenImage, Self::Error>> + Send;

    /// Every golden and what depends on it.
    fn golden_usage(&self) -> impl Future<Output = Result<Vec<GoldenUsage>, Self::Error>> + Send;

    /// Delete a golden; absent is fine. Refused with
    /// [`ErrorCode::GoldenInUse`](firecracker_host_api::ErrorCode::GoldenInUse)
    /// while anything depends on it.
    fn delete_golden(&self, key: GoldenKey)
    -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Every image and where its staging stands.
    fn images(&self) -> impl Future<Output = Result<Vec<StagedImage>, Self::Error>> + Send;

    /// Stage an image unless it is in place with these contents.
    fn stage_image(
        &self,
        request: StageImage,
    ) -> impl Future<Output = Result<StagedImage, Self::Error>> + Send;

    /// Every computer, oldest first.
    fn computers(&self) -> impl Future<Output = Result<Vec<Computer>, Self::Error>> + Send;

    /// One computer.
    fn computer(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;

    /// Create the computer unless it exists.
    fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;

    /// Destroy the computer and its disks; absent is fine.
    fn destroy(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Replace the enrollment.
    fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;

    /// Remove the enrollment; absent is fine.
    fn clear_enrollment(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Run a power action.
    fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;

    /// Boot the computer from a system disk of another image, or back to
    /// its previous one.
    fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;

    /// Start `request` in the computer's guest, fed by `input`. Resolves
    /// once the program started. `deadline`, when given, bounds the whole
    /// program: past it the output ends with an error and the program is
    /// killed.
    fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        deadline: Option<Instant>,
    ) -> impl Future<Output = Result<ExecOutputStream<Self::Error>, Self::Error>> + Send;
}

/// Moving a computer between hosts.
pub trait HostMoves: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// On the target: accept the computer from a source holding the ticket.
    fn expect_move(
        &self,
        computer_id: ComputerId,
        request: ExpectMove,
    ) -> impl Future<Output = Result<MoveHolding, Self::Error>> + Send;

    /// What the host holds of a moving computer.
    fn move_holding(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<MoveHolding, Self::Error>> + Send;

    /// Drop the staged copy, never the live computer.
    fn drop_staged(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// On the source: start (or join) a replication round to the target.
    fn replicate(
        &self,
        computer_id: ComputerId,
        request: Replicate,
    ) -> impl Future<Output = Result<Replication, Self::Error>> + Send;

    /// On the source: the last replication round.
    fn replication(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<Replication, Self::Error>> + Send;

    /// On the source: shut the guest down and stage it.
    fn release(
        &self,
        computer_id: ComputerId,
    ) -> impl Future<Output = Result<MoveHolding, Self::Error>> + Send;

    /// On the target: serve the staged computer, stopped.
    fn adopt(
        &self,
        computer_id: ComputerId,
        request: AdoptComputer,
    ) -> impl Future<Output = Result<Computer, Self::Error>> + Send;
}
