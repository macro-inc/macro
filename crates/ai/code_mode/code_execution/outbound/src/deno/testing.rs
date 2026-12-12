//! Test support for callers: a real type checker whose runs all succeed, so
//! a caller's tests check real programs without running them.

use super::{DenoEnvironment, DirectLauncher};
use async_trait::async_trait;
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, ExecutionEnvironment, Finished, Frame, Frames, Outcome,
    RunRequest, StartError,
};
use futures::StreamExt as _;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

/// Type-checks in the pinned Deno at `deno`; every run succeeds with
/// `null` without starting a process.
pub struct ChecksOnly(DenoEnvironment<DirectLauncher>);

impl ChecksOnly {
    /// Check with the Deno at `deno`, its scratch under `scratch`.
    pub async fn new(deno: PathBuf, scratch: PathBuf) -> Result<Self, rootcause::Report> {
        let launcher = DirectLauncher::new(deno, scratch, 128).await?;
        Ok(Self(DenoEnvironment::new(launcher, 128)?))
    }
}

#[async_trait]
impl ExecutionEnvironment for ChecksOnly {
    async fn run(
        &self,
        _request: RunRequest,
        _cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        Ok(futures::stream::iter([Frame::Finished(Finished {
            outcome: Outcome::Succeeded {
                value: serde_json::Value::Null,
            },
            audit: None,
            usage: None,
            result_summarized_from_bytes: None,
        })])
        .boxed())
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        self.0.check(request).await
    }
}
