#![deny(missing_docs)]
//! Where code-mode programs run: the whole contract between "run this program
//! with this context and these limits, stream back frames" and the place that
//! runs it (a remote sandbox service, an in-process Deno, later a microVM).
//!
//! No admission policy, SDK types or host types live here; callers decide
//! whether to run, environments decide how. A few inputs name SDK concepts
//! (approved method keys, dry runs, the SDK hosts' URLs), but only as opaque
//! values the program runtime interprets.

use async_trait::async_trait;
use futures::Stream;
use std::pin::Pin;
use tokio_util::sync::CancellationToken;

mod check;
mod outcome;
mod run;
#[cfg(feature = "test-support")]
pub mod testing;

pub use check::*;
pub use outcome::*;
pub use run::*;

/// Where programs run: the whole contract between "run this program with this
/// context and these limits, stream back frames" and the place that runs it.
///
/// `#[async_trait]` because callers hold it as `Arc<dyn ExecutionEnvironment>`.
#[async_trait]
pub trait ExecutionEnvironment: Send + Sync + 'static {
    /// Start one run. `Ok` streams frames ending in exactly one `Frame::Finished`,
    /// sent after every process of the run is killed and reaped. Cancelling
    /// `cancel` ends the run promptly with `Outcome::Cancelled`. Dropping the
    /// stream also kills and reaps (no `Finished`). The run enforces
    /// `limits.deadline` itself (`Outcome::TimedOut`).
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError>;

    /// Type-check `files` against the runtime's declarations, without running them.
    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError>;
}

/// A run's frames, ending in exactly one [`Frame::Finished`].
pub type Frames = Pin<Box<dyn Stream<Item = Frame> + Send + 'static>>;

#[cfg(test)]
mod test;
