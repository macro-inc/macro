use super::{ContextShape, ExecuteRequest, MethodAudit, Outcome, RunEnvironment};
use async_trait::async_trait;
use tokio_util::sync::CancellationToken;

/// Executes a TypeScript module with run-scoped credentials and cancellation.
#[async_trait]
pub trait ProgramExecutor: Send + Sync + 'static {
    /// Type-check an attended program for a run of `shape` before its host
    /// does anything for it (approval, credentials). `Err` is the outcome to
    /// report instead of running it. A pass is good for the next run of the
    /// same source and shape, which isn't checked again.
    async fn check_program(
        &self,
        request: &ExecuteRequest,
        shape: ContextShape,
        cancellation: CancellationToken,
    ) -> Result<(), Outcome>;
    /// Observe advisory progress separately from the final model result.
    async fn execute_program_with_progress(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
        cancellation: CancellationToken,
        _progress: tokio::sync::mpsc::Sender<serde_json::Value>,
    ) -> Outcome {
        self.execute_program(request, environment, cancellation)
            .await
    }
    /// Run as [`Self::execute_program_with_progress`] (without progress when
    /// `progress` is `None`), and also return a permission-gated run's
    /// [`MethodAudit`]. Executors without a backstop return `None`.
    async fn execute_program_audited(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
        cancellation: CancellationToken,
        progress: Option<tokio::sync::mpsc::Sender<serde_json::Value>>,
    ) -> (Outcome, Option<MethodAudit>) {
        let outcome = match progress {
            Some(progress) => {
                self.execute_program_with_progress(request, environment, cancellation, progress)
                    .await
            }
            None => {
                self.execute_program(request, environment, cancellation)
                    .await
            }
        };
        (outcome, None)
    }
    /// Await final JSON after the child has been reaped.
    async fn execute_program(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
        cancellation: CancellationToken,
    ) -> Outcome;
}
