//! Deno in this process as an [`ExecutionEnvironment`]
//! (`code_execution_outbound`'s runtime on its direct launcher): no sandbox
//! beyond Deno's permission flags, so local stacks and tests only.

use std::path::PathBuf;
use std::sync::Arc;

use code_execution_environment_core::ExecutionEnvironment;
use code_execution_outbound::deno::{DenoEnvironment, DirectLauncher};

/// How to run Deno in this process.
#[derive(Debug, Clone)]
pub struct InProcessSettings {
    /// The pinned Deno executable (its version is checked).
    pub deno: PathBuf,
    /// Where runs' files go; it must outlive the environment.
    pub scratch: PathBuf,
    /// Each run's V8 heap.
    pub heap_mb: u32,
}

/// Deno in this process. `shutdown` waits for its runs' forwarders.
pub type InProcessEnvironment = DenoEnvironment<DirectLauncher>;

/// Deno at `settings.deno`, each program in a fresh process.
pub async fn start(settings: InProcessSettings) -> Result<InProcessEnvironment, rootcause::Report> {
    let launcher = DirectLauncher::new(settings.deno, settings.scratch, settings.heap_mb).await?;
    DenoEnvironment::new(launcher, settings.heap_mb)
}

/// [`start`], as the port.
pub(crate) async fn connect(
    settings: InProcessSettings,
) -> Result<Arc<dyn ExecutionEnvironment>, rootcause::Report> {
    Ok(Arc::new(start(settings).await?))
}
