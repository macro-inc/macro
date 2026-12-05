//! The runtime commands' transaction: [`RuntimeTransaction`], which the
//! daemon's commands drive, and the phase spans it opens. The daemon's own
//! implementation is [`super::transaction::RustTransaction`].

use teammate_guest_protocol::command::RuntimeOutcome;
use teammate_guest_protocol::runtime::{RuntimeBundle, RuntimePhase, RuntimeUpdateProgress};
use tokio::sync::mpsc::UnboundedSender;

/// How the runtime is selected and replaced on this computer.
pub(crate) trait RuntimeTransaction: Send + Sync + 'static {
    /// The selected runtime's bundle version, or `None` while the image's
    /// own runtime is selected.
    fn selected(&self) -> Option<String>;

    /// Run an update to `bundle` (already [`RuntimeBundle::well_formed`]) to
    /// its end, sending each step to `progress`. It runs in the command's
    /// span, which declares `from_version`, `reason` and `interrupted`.
    fn update(
        &self,
        bundle: &RuntimeBundle,
        progress: UnboundedSender<RuntimeUpdateProgress>,
    ) -> impl Future<Output = RuntimeOutcome> + Send;

    /// Install `bundle` (already well formed) as a computer's first runtime,
    /// before its agent first starts. It runs in the command's span, which
    /// declares `reason`.
    fn install(&self, bundle: &RuntimeBundle) -> impl Future<Output = RuntimeOutcome> + Send;
}

/// A phase's span, a child of the current one. Its `completed` is recorded
/// once the phase ends.
pub(crate) fn phase_span(phase: RuntimePhase) -> tracing::Span {
    macro_rules! phase_span {
        ($name:literal) => {
            tracing::info_span!($name, completed = tracing::field::Empty)
        };
    }
    match phase {
        RuntimePhase::Download => phase_span!("teammates.guest.runtime.download"),
        RuntimePhase::Digest => phase_span!("teammates.guest.runtime.digest"),
        RuntimePhase::Extract => phase_span!("teammates.guest.runtime.extract"),
        RuntimePhase::DrainWait => phase_span!("teammates.guest.runtime.drain_wait"),
        RuntimePhase::Switch => phase_span!("teammates.guest.runtime.switch"),
        RuntimePhase::RestartReady => phase_span!("teammates.guest.runtime.restart_ready"),
        RuntimePhase::Rollback => phase_span!("teammates.guest.runtime.rollback"),
    }
}
