#![deny(missing_docs)]
//! Where code-mode programs run, chosen once by a composition root.
//!
//! Callers hold only `code_execution_environment_core`'s
//! [`ExecutionEnvironment`]; this crate builds the one a host was configured
//! with:
//!
//! - [`Placement::Remote`]: the code execution service, which runs each
//!   program in a single-use bubblewrap sandbox, over mTLS gRPC
//!   ([`remote`]). The default everywhere. It never falls back to running a
//!   program here: an unreachable service fails runs.
//! - [`Placement::InProcess`]: Deno in this process, confined only by its
//!   permission flags ([`in_process`]). Local stacks and tests only; the
//!   host's configuration refuses it elsewhere.
//!
//! The sandbox, its launcher, the wire and its credentials stay behind
//! these two constructors.

use std::sync::Arc;

use code_execution_environment_core::ExecutionEnvironment;

pub mod in_process;
pub mod remote;
#[cfg(feature = "test-support")]
pub mod testing;

pub use in_process::InProcessSettings;
pub use remote::RemoteSettings;

/// Where a host's programs run.
#[derive(Debug)]
pub enum Placement {
    /// The code execution service.
    Remote(RemoteSettings),
    /// Deno in this process (local stacks only).
    InProcess(InProcessSettings),
}

/// The environment `placement` names. Makes no request: a remote service
/// is first reached by the first run or check.
pub async fn connect(
    placement: Placement,
) -> Result<Arc<dyn ExecutionEnvironment>, rootcause::Report> {
    match placement {
        Placement::Remote(settings) => remote::connect(settings),
        Placement::InProcess(settings) => in_process::connect(settings).await,
    }
}

#[cfg(test)]
mod test;
